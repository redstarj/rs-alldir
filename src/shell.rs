//! Windows 셸에 맡기는 일: 탐색기 우클릭 메뉴, 속성 창, 연결 프로그램, 바로가기, 터미널.
//!
//! 셸 메뉴와 속성 창은 자기 메시지 루프를 돌리므로, 화면 스레드가 아닌 전용 스레드에서 연다.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

/// 셸에 시킬 일.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// 탐색기의 우클릭 메뉴를 마우스 자리에 띄운다. `background`면 폴더 빈 곳의 메뉴.
    Menu { paths: Vec<PathBuf>, background: bool },
    Properties(Vec<PathBuf>),
    OpenWith(PathBuf),
    Reveal(PathBuf),
    Shortcut { target: PathBuf, link: PathBuf },
    Terminal(PathBuf),
    /// 시험 기록용.
    #[cfg(test)]
    DragOut(Vec<PathBuf>),
}

/// 셸에서 돌아온 결과.
#[derive(Debug)]
pub enum Event {
    /// 셸 메뉴에서 "이름 바꾸기"를 골랐다. 이름 바꾸기는 앱이 한다.
    Rename(PathBuf),
    /// 파일이 바뀌었을 수 있다.
    Changed,
    /// 통합 메뉴 위쪽의 자체 기능 (zip 압축/풀기).
    OwnZip(Vec<PathBuf>),
    OwnUnzip(PathBuf),
    Failed(String),
}

/// 창 밖으로 끌기가 끝난 모양.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEnd {
    /// 다시 우리 창 위로 왔다. 앱 안의 끌기를 이어 간다.
    Returned,
    /// 다른 곳에 놓았거나 취소했다.
    Finished,
}

#[cfg(windows)]
#[cfg_attr(test, allow(unused_imports))]
pub use sys::{cursor_over_window, drag_out};

#[cfg(not(windows))]
pub fn cursor_over_window(_: isize) -> bool {
    true
}
#[cfg(not(windows))]
pub fn drag_out(_: isize, _: &[PathBuf]) -> DragEnd {
    DragEnd::Returned
}

pub struct Shell {
    requests: Sender<Request>,
    pub events: Receiver<Event>,
    window: isize,
}

impl Shell {
    /// 전용 스레드를 띄운다. `wake`는 결과가 생겼을 때 화면을 다시 그리게 한다.
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Shell> {
        let (requests, inbox) = channel();
        let (outbox, events) = channel();
        let (ready, window) = channel();
        std::thread::Builder::new().name("shell".into()).spawn(move || sys::run(inbox, outbox, ready, wake)).ok()?;
        let window = window.recv().ok().flatten()?;
        Some(Shell { requests, events, window })
    }

    pub fn send(&self, request: Request) {
        if self.requests.send(request).is_ok() {
            sys::poke(self.window);
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::{DragEnd, Event, Request};
    use std::cell::RefCell;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, Sender};
    use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, LPARAM, LRESULT, POINT, S_OK, WPARAM};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::Shell::SHDoDragDrop;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT, WM_LBUTTONUP};
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Ole::OleInitialize;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        IContextMenu, IContextMenu2, IContextMenu3, IShellFolder, IShellLinkW, SHBindToParent, SHGetDesktopFolder, SHParseDisplayName, ShellLink, CMF_CANRENAME, CMF_NORMAL,
        CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, CMIC_MASK_PTINVOKE, GCS_VERBW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, InsertMenuW, MF_BYPOSITION, MF_SEPARATOR, MF_STRING, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW, RegisterClassExW, SetForegroundWindow, TrackPopupMenuEx,
        TranslateMessage, MSG, SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL, WNDCLASSEXW, WS_POPUP,
    };
    use windows_core::{w, Interface, BOOL, HRESULT, PCSTR, PCWSTR, PSTR};

    thread_local! {
        /// 떠 있는 셸 메뉴. 하위 메뉴(보내기, 연결 프로그램)를 그리려면 메시지를 넘겨줘야 한다.
        static OPEN_MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
            let menu = OPEN_MENU.with(|m| m.borrow().clone());
            if let Some(menu) = menu {
                if let Ok(menu3) = menu.cast::<IContextMenu3>() {
                    let mut result = LRESULT(0);
                    // SAFETY: 창 프로시저가 받은 값을 그대로 넘긴다.
                    if unsafe { menu3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result)) }.is_ok() {
                        return result;
                    }
                } else if let Ok(menu2) = menu.cast::<IContextMenu2>() {
                    // SAFETY: 위와 같다.
                    if unsafe { menu2.HandleMenuMsg(msg, wparam, lparam) }.is_ok() {
                        return LRESULT(0);
                    }
                }
            }
        }
        // SAFETY: 기본 처리.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn poke(window: isize) {
        // SAFETY: 셸 스레드의 창에 빈 알림을 보낸다.
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_APP, WPARAM(0), LPARAM(0)) };
    }

    fn create_window() -> windows_core::Result<HWND> {
        // SAFETY: 이 스레드에 보이지 않는 창 하나를 만든다.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: w!("rs-alldir-shell"),
                ..Default::default()
            };
            RegisterClassExW(&class);
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("rs-alldir-shell"), w!("R.S AllDir"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
        }
    }

    pub fn run(inbox: Receiver<Request>, outbox: Sender<Event>, ready: Sender<Option<isize>>, wake: impl Fn()) {
        // SAFETY: 셸 메뉴의 복사·붙여넣기는 OLE가 필요하다.
        let _ = unsafe { OleInitialize(None) };
        let Ok(hwnd) = create_window() else {
            let _ = ready.send(None);
            return;
        };
        let _ = ready.send(Some(hwnd.0 as isize));
        let mut msg = MSG::default();
        // 속성 창 같은 것이 계속 살아 있도록 메시지 루프를 끝까지 돌린다.
        // SAFETY: 표준 메시지 루프.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            // SAFETY: 위에서 받은 메시지를 넘긴다.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            while let Ok(request) = inbox.try_recv() {
                let event = match handle(hwnd, &request) {
                    Ok(event) => event,
                    Err(e) => Some(Event::Failed(e.message())),
                };
                if let Some(event) = event {
                    let _ = outbox.send(event);
                    wake();
                }
            }
        }
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    /// 셸이 쓰는 항목 식별자. 다 쓰면 풀어 준다.
    struct Pidl(*mut ITEMIDLIST);

    impl Pidl {
        fn of(path: &Path) -> windows_core::Result<Pidl> {
            let name = wide(path);
            let mut pidl = std::ptr::null_mut();
            // SAFETY: `name`은 0으로 끝나고 호출 동안 살아 있다.
            unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None)? };
            Ok(Pidl(pidl))
        }
    }

    impl Drop for Pidl {
        fn drop(&mut self) {
            // SAFETY: SHParseDisplayName이 할당한 메모리.
            unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
        }
    }

    /// 같은 폴더에 있는 항목들의 셸 객체 (우클릭 메뉴, 끌기 데이터).
    fn ui_object<T: Interface>(hwnd: HWND, paths: &[PathBuf]) -> windows_core::Result<T> {
        let pidls = paths.iter().map(|p| Pidl::of(p)).collect::<windows_core::Result<Vec<_>>>()?;
        let mut folder: Option<IShellFolder> = None;
        let mut children: Vec<*const ITEMIDLIST> = Vec::new();
        for pidl in &pidls {
            let mut child = std::ptr::null_mut();
            // SAFETY: `child`는 `pidl` 안을 가리키며 `pidls`가 살아 있는 동안만 쓴다.
            let parent: IShellFolder = unsafe { SHBindToParent(pidl.0, Some(&mut child))? };
            folder.get_or_insert(parent);
            children.push(child);
        }
        let folder = folder.ok_or_else(windows_core::Error::empty)?;
        // SAFETY: 모두 같은 폴더의 항목이다.
        unsafe { folder.GetUIObjectOf(hwnd, &children, None) }
    }

    fn items_menu(hwnd: HWND, paths: &[PathBuf]) -> windows_core::Result<IContextMenu> {
        ui_object(hwnd, paths)
    }

    fn window_under_cursor_is(hwnd: HWND) -> bool {
        let mut at = POINT::default();
        // SAFETY: 조회만 한다.
        unsafe { GetCursorPos(&mut at).is_ok() && GetAncestor(WindowFromPoint(at), GA_ROOT) == hwnd }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub fn cursor_over_window(main: isize) -> bool {
        window_under_cursor_is(HWND(main as *mut _))
    }

    #[windows_core::implement(IDropSource)]
    struct DragSource {
        home: HWND,
        end: std::rc::Rc<std::cell::Cell<DragEnd>>,
    }

    impl IDropSource_Impl for DragSource_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if escape.as_bool() {
                return DRAGDROP_S_CANCEL;
            }
            // 우리 창으로 돌아오면 Windows 끌기를 그만두고 앱 끌기로 되돌린다.
            // (우리 창에 놓으면 같은 폴더에 사본이 생기는 것을 막는다.)
            if window_under_cursor_is(self.home) {
                self.end.set(DragEnd::Returned);
                return DRAGDROP_S_CANCEL;
            }
            if keys.0 & MK_LBUTTON.0 == 0 {
                return DRAGDROP_S_DROP;
            }
            S_OK
        }

        fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// 끌기 데이터. 탐색기가 쓰는 것과 같은 것이라 파일을 받는 프로그램은 모두 알아본다.
    fn drag_data(hwnd: HWND, paths: &[PathBuf]) -> windows_core::Result<IDataObject> {
        ui_object(hwnd, paths)
    }

    /// 시험용: 끌기 데이터에 담긴 파일.
    #[cfg(test)]
    pub fn dragged_files(paths: &[PathBuf]) -> windows_core::Result<Vec<PathBuf>> {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::System::Ole::{ReleaseStgMedium, CF_HDROP};
        // SAFETY: 이 시험 스레드에서 만든 객체에서 읽고 바로 풀어 준다.
        unsafe {
            let _ = OleInitialize(None);
            let data = drag_data(create_window()?, paths)?;
            let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let mut medium = data.GetData(&format)?;
            let files = crate::clipboard::paths_in_hdrop(medium.u.hGlobal.0);
            ReleaseStgMedium(&mut medium);
            Ok(files)
        }
    }

    /// 마우스를 누른 채 창 밖으로 나갔을 때 Windows의 끌어 놓기를 한다. 화면 스레드에서 부른다.
    /// 놓거나 돌아올 때까지 돌아오지 않는다.
    pub fn drag_out(main: isize, paths: &[PathBuf]) -> DragEnd {
        let hwnd = HWND(main as *mut _);
        let end = std::rc::Rc::new(std::cell::Cell::new(DragEnd::Finished));
        let run = || -> windows_core::Result<()> {
            let data = drag_data(hwnd, paths)?;
            let source: IDropSource = DragSource { home: hwnd, end: end.clone() }.into();
            // SAFETY: 두 객체는 호출 동안 살아 있다.
            unsafe { SHDoDragDrop(Some(hwnd), &data, &source, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)? };
            Ok(())
        };
        if run().is_err() {
            end.set(DragEnd::Returned);
        }
        // 마우스 버튼을 뗀 알림은 Windows 끌기가 가져갔다. 창에 알려야 눌린 채로 남지 않는다.
        // 창 위에서 뗐으면 그 자리에서 뗀 것으로 해 앱 끌기가 마무리한다.
        // SAFETY: 조회와 알림만 한다.
        unsafe {
            let released = GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0;
            if released || end.get() == DragEnd::Finished {
                let mut at = POINT::default();
                let _ = GetCursorPos(&mut at);
                let _ = ScreenToClient(hwnd, &mut at);
                let lparam = ((at.y as u16 as u32) << 16 | at.x as u16 as u32) as isize;
                let _ = PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lparam));
            }
        }
        end.get()
    }

    fn background_menu(hwnd: HWND, dir: &Path) -> windows_core::Result<IContextMenu> {
        let pidl = Pidl::of(dir)?;
        // SAFETY: 바탕 화면 폴더에서 `dir` 폴더 객체를 얻는다.
        unsafe {
            let folder: IShellFolder = SHGetDesktopFolder()?.BindToObject(pidl.0, None)?;
            folder.CreateViewObject(hwnd)
        }
    }

    fn invoke(menu: &IContextMenu, hwnd: HWND, verb: PCSTR, verb_w: PCWSTR, at: POINT) -> windows_core::Result<()> {
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            // CMIC_MASK_UNICODE (0x4000): 한글 경로를 그대로 넘긴다.
            fMask: 0x4000 | CMIC_MASK_PTINVOKE,
            hwnd,
            lpVerb: verb,
            lpVerbW: verb_w,
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        // SAFETY: 확장 구조체는 앞부분이 기본 구조체와 같다.
        unsafe { menu.InvokeCommand((&info as *const CMINVOKECOMMANDINFOEX).cast::<CMINVOKECOMMANDINFO>()) }
    }

    fn show_menu(hwnd: HWND, paths: &[PathBuf], background: bool) -> windows_core::Result<Option<Event>> {
        let menu = match paths.first() {
            Some(dir) if background => background_menu(hwnd, dir)?,
            _ => items_menu(hwnd, paths)?,
        };
        // SAFETY: 메뉴는 이 함수에서 만들고 없앤다.
        unsafe {
            let popup = CreatePopupMenu()?;
            let shown = (|| {
                menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL | CMF_CANRENAME).ok()?;
                // 통합 메뉴: 자체 기능을 맨 위에, 구분선 아래에 Windows 셸 항목.
                if !background {
                    let _ = InsertMenuW(popup, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
                    // 압축 풀기는 압축 파일 하나를 골랐을 때만 보여준다.
                    if paths.len() == 1 && crate::archive::is_archive_file(&paths[0]) {
                        let _ = InsertMenuW(popup, 0, MF_BYPOSITION | MF_STRING, 0x8002, w!("여기에 압축 풀기 (R.S AllDir)"));
                    }
                    let _ = InsertMenuW(popup, 0, MF_BYPOSITION | MF_STRING, 0x8001, w!("zip으로 압축 (R.S AllDir)"));
                }
                let mut at = POINT::default();
                GetCursorPos(&mut at)?;
                OPEN_MENU.with(|m| *m.borrow_mut() = Some(menu.clone()));
                let _ = SetForegroundWindow(hwnd);
                let chosen = TrackPopupMenuEx(popup, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, hwnd, None).0;
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                if chosen <= 0 {
                    return Ok(None);
                }
                if chosen == 0x8001 {
                    return Ok(Some(Event::OwnZip(paths.to_vec())));
                }
                if chosen == 0x8002 {
                    return Ok(paths.first().cloned().map(Event::OwnUnzip));
                }
                let offset = chosen as usize - 1;
                let mut name = [0u16; 128];
                let known = menu.GetCommandString(offset, GCS_VERBW, None, PSTR(name.as_mut_ptr().cast()), name.len() as u32).is_ok();
                let end = name.iter().position(|&c| c == 0).unwrap_or(0);
                if known && !background && paths.len() == 1 && String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("rename") {
                    return Ok(Some(Event::Rename(paths[0].clone())));
                }
                // 번호로 고른 명령은 문자열 자리에 번호를 넣어 넘긴다 (MAKEINTRESOURCE).
                invoke(&menu, hwnd, PCSTR(offset as *const u8), PCWSTR(offset as *const u16), at)?;
                Ok(Some(Event::Changed))
            })();
            OPEN_MENU.with(|m| *m.borrow_mut() = None);
            let _ = DestroyMenu(popup);
            shown
        }
    }

    /// 시험용: 화면에 띄우지 않고 셸 메뉴의 항목 수만 센다.
    #[cfg(test)]
    pub fn menu_len(paths: &[PathBuf], background: bool) -> windows_core::Result<i32> {
        use windows::Win32::UI::WindowsAndMessaging::GetMenuItemCount;
        // SAFETY: 이 시험 스레드에서 만들고 없앤다.
        unsafe {
            let _ = OleInitialize(None);
            let hwnd = create_window()?;
            let menu = if background { background_menu(hwnd, &paths[0])? } else { items_menu(hwnd, paths)? };
            let popup = CreatePopupMenu()?;
            menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL | CMF_CANRENAME).ok()?;
            let count = GetMenuItemCount(Some(popup));
            let _ = DestroyMenu(popup);
            Ok(count)
        }
    }

    fn properties(hwnd: HWND, paths: &[PathBuf]) -> windows_core::Result<()> {
        let menu = items_menu(hwnd, paths)?;
        // SAFETY: 명령을 부르기 전에 메뉴를 한 번 채워야 한다.
        unsafe {
            let popup = CreatePopupMenu()?;
            let filled = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL).ok();
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let result = filled.and_then(|()| invoke(&menu, hwnd, PCSTR(b"properties\0".as_ptr()), w!("properties"), at));
            let _ = DestroyMenu(popup);
            result
        }
    }

    fn shortcut(target: &Path, link: &Path) -> windows_core::Result<()> {
        let (target_w, link_w) = (wide(target), wide(link));
        // SAFETY: 문자열은 0으로 끝나고 호출 동안 살아 있다.
        unsafe {
            let shell_link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell_link.SetPath(PCWSTR(target_w.as_ptr()))?;
            if let Some(dir) = target.parent() {
                let dir_w = wide(dir);
                shell_link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))?;
            }
            shell_link.cast::<IPersistFile>()?.Save(PCWSTR(link_w.as_ptr()), true)
        }
    }

    /// Windows에 들어 있는 프로그램의 전체 경로 (검색 경로의 다른 것이 실행되지 않게).
    fn system(relative: &str) -> PathBuf {
        std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join(relative)
    }

    fn start(command: &mut std::process::Command) -> windows_core::Result<()> {
        command.spawn().map(|_| ()).map_err(|e| windows_core::Error::new(windows_core::HRESULT(0x80004005_u32 as i32), e.to_string()))
    }

    fn handle(hwnd: HWND, request: &Request) -> windows_core::Result<Option<Event>> {
        match request {
            Request::Menu { paths, background } => return show_menu(hwnd, paths, *background),
            #[cfg(test)]
            Request::DragOut(_) => {}
            Request::Properties(paths) => properties(hwnd, paths)?,
            Request::OpenWith(path) => {
                // rundll32는 뒤의 글자 전체를 경로로 읽으므로 따옴표를 붙이지 않는다.
                start(std::process::Command::new(system(r"System32\rundll32.exe")).raw_arg("shell32.dll,OpenAs_RunDLL").raw_arg(path))?;
            }
            Request::Reveal(path) => {
                let mut arg = std::ffi::OsString::from("/select,\"");
                arg.push(path);
                arg.push("\"");
                start(std::process::Command::new(system("explorer.exe")).raw_arg(arg))?;
            }
            Request::Shortcut { target, link } => {
                shortcut(target, link)?;
                return Ok(Some(Event::Changed));
            }
            Request::Terminal(dir) => {
                // Windows Terminal이 있으면 그것을, 없으면 PowerShell 창을 연다.
                // wt는 ';'를 명령 구분으로 읽으므로 앞에 '\'를 붙인다.
                let escaped = dir.to_string_lossy().replace(';', "\\;");
                if std::process::Command::new("wt.exe").arg("-d").arg(&escaped).spawn().is_err() {
                    const CREATE_NEW_CONSOLE: u32 = 0x10;
                    start(std::process::Command::new(system(r"System32\WindowsPowerShell\v1.0\powershell.exe")).current_dir(dir).creation_flags(CREATE_NEW_CONSOLE))?;
                }
            }
        }
        Ok(None)
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Event, Request};
    use std::sync::mpsc::{Receiver, Sender};

    pub fn poke(_: isize) {}

    pub fn run(_: Receiver<Request>, _: Sender<Event>, ready: Sender<Option<isize>>, _: impl Fn()) {
        let _ = ready.send(None);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Windows 셸을 실제로 부른다: 직접 실행"]
    fn the_real_shell_builds_menus_and_shortcuts() {
        let dir = std::env::temp_dir().join(format!("rsalldir_shell_한글_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("첫 파일.txt"), dir.join("둘.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        for (paths, background) in [(vec![a.clone()], false), (vec![a.clone(), b.clone()], false), (vec![dir.clone()], true)] {
            let count = sys::menu_len(&paths, background).unwrap();
            println!("{paths:?} background={background}: {count} items");
            assert!(count >= 3, "{count}");
        }
        let shell = Shell::start(|| {}).expect("shell thread");
        let link = dir.join("첫 파일 - 바로 가기.lnk");
        shell.send(Request::Shortcut { target: a.clone(), link: link.clone() });
        let event = shell.events.recv_timeout(std::time::Duration::from_secs(10)).expect("reply");
        assert!(matches!(event, Event::Changed), "{event:?}");
        assert!(std::fs::metadata(&link).unwrap().len() > 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, windows))]
mod drag_tests {
    #[test]
    #[ignore = "Windows 셸을 실제로 부른다: 직접 실행"]
    fn the_drag_data_carries_the_dragged_files() {
        let dir = std::env::temp_dir().join(format!("rsalldir_drag_한글 {}", std::process::id()));
        std::fs::create_dir_all(dir.join("폴더")).unwrap();
        let paths = vec![dir.join("첫 파일.txt"), dir.join("폴더")];
        std::fs::write(&paths[0], "a").unwrap();
        assert_eq!(super::sys::dragged_files(&paths).unwrap(), paths);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
