//! Windows 셸에 맡기는 일: 탐색기 우클릭 메뉴, 속성 창, 연결 프로그램,
//! 위치 열기, 바로가기, 터미널, 그리고 탐색기 등으로 끌어내기.
//!
//! 셸 메뉴와 속성 창은 자기 메시지 루프를 돌리므로, 화면 스레드가 아닌
//! 전용 스레드에서 연다 ([`Shell::start`]). 끌어내기([`drag_out`])만은
//! 마우스를 쥔 화면 스레드에서 직접 부른다.
//!
//! 0.17판 `shell.rs`를 이식하되, 통합 메뉴 위쪽의 자체 항목을 zip 압축/풀기로
//! 고정하지 않고 호출자가 [`OwnItem`] 목록으로 넘기게 했다. Windows가 아니면
//! [`Shell::start`]가 `None`을 돌려주고 끌어내기는 곧장 되돌아온 것으로 친다.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

/// 통합 메뉴 맨 위에 얹는 자체 항목. 셸 항목 위, 구분선 위에 순서대로 들어간다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnItem {
    /// 골랐을 때 [`Event::Own`]으로 돌아오는 호출자 쪽 식별자.
    pub id: u32,
    pub label: String,
    /// false면 회색으로 보이고 고를 수 없다.
    pub enabled: bool,
}

impl OwnItem {
    pub fn new(id: u32, label: impl Into<String>) -> Self {
        OwnItem { id, label: label.into(), enabled: true }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// 셸에 시킬 일.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// 탐색기의 우클릭 메뉴를 마우스 자리에 띄운다.
    /// `background`면 `paths[0]` 폴더 빈 곳의 메뉴이고, `own`은 맨 위에 얹을 자체 항목이다.
    Menu { paths: Vec<PathBuf>, background: bool, own: Vec<OwnItem> },
    /// 셸 확장을 미리 읽어 둔다. 처음 Windows 메뉴를 열 때의 긴 지연을 줄이려고 시작할 때 한 번 보낸다.
    Warm(PathBuf),
    /// 우클릭 메뉴를 띄우지 않고 미리 만들어 둔다. 셸이 항목을 채우는 데 1초 가까이 걸려서,
    /// 앱의 메뉴가 열릴 때 보내 두면 "Windows 메뉴 더 보기"를 고를 때 바로 뜬다.
    Prepare { paths: Vec<PathBuf>, background: bool },
    /// 미리 만든 메뉴를 버린다 (앱의 메뉴를 그냥 닫았을 때).
    Discard,
    /// 속성 창.
    Properties(Vec<PathBuf>),
    /// 셸 명령 하나(`print`, `link`, `runas`, `pintohome` 등)를 그 파일들에 실행한다.
    Verb(Vec<PathBuf>, &'static str),
    /// 연결 프로그램 선택 창.
    OpenWith(PathBuf),
    /// 탐색기를 열어 그 파일이 선택된 상태로 보여 준다.
    /// (지금 화면은 `fs_ops::reveal`로 가서 아직 안 쓴다. 셸 스레드 쪽 처리는 있다.)
    #[allow(dead_code)]
    Reveal(PathBuf),
    /// `link` 자리에 `target`을 가리키는 바로가기(.lnk)를 만든다.
    /// (지금 화면은 셸 명령 `link`로 가서 아직 안 쓴다.)
    #[allow(dead_code)]
    Shortcut { target: PathBuf, link: PathBuf },
    /// 그 폴더에서 터미널을 연다 (Windows Terminal이 있으면 그것, 없으면 PowerShell).
    /// (지금 화면은 직접 띄워서 아직 안 쓴다.)
    #[allow(dead_code)]
    Terminal(PathBuf),
}

/// 셸에서 돌아온 결과. (Windows가 아니면 만들 일이 없다.)
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// 셸 메뉴에서 "이름 바꾸기"를 골랐다. 이름 바꾸기는 앱이 한다.
    Rename(PathBuf),
    /// 통합 메뉴의 자체 항목을 골랐다. `paths`는 메뉴를 띄울 때 넘긴 경로 그대로다.
    Own { id: u32, paths: Vec<PathBuf> },
    /// 셸 명령을 실행했다. 파일이 바뀌었을 수 있으니 목록을 새로 읽는 편이 좋다.
    Changed,
    Failed(String),
}

/// 끌어내기로 허용할/실제로 일어난 효과. (Windows가 아니면 `Any`만 쓴다.)
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEffect {
    Copy,
    Move,
    Link,
    /// 복사·이동·바로가기 모두 허용 (받는 쪽과 Ctrl/Shift로 정해진다).
    Any,
}

/// 창 밖으로 끌기가 끝난 모양. (Windows가 아니면 `Returned`만 쓴다.)
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragEnd {
    /// 다시 우리 창 위로 왔다. 앱 안의 끌기를 이어 간다.
    Returned,
    /// Esc나 받을 수 없는 자리에서 놓아 취소됐다.
    Cancelled,
    /// 다른 프로그램/탐색기에 놓았고 그 효과가 일어났다.
    Dropped(DragEffect),
}

/// 셸 전용 스레드와의 통로. [`Shell::start`]로 만든다.
pub struct Shell {
    requests: Sender<Request>,
    pub events: Receiver<Event>,
    window: isize,
}

impl Shell {
    /// 전용 스레드를 띄운다. `wake`는 결과가 생겼을 때 화면을 다시 그리게 한다.
    /// Windows가 아니거나 스레드/창을 만들지 못하면 `None`.
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Shell> {
        let (requests, inbox) = channel();
        let (outbox, events) = channel();
        let (ready, window) = channel();
        std::thread::Builder::new()
            .name("shell".into())
            .spawn(move || sys::run(inbox, outbox, ready, wake))
            .ok()?;
        let window = window.recv().ok().flatten()?;
        Some(Shell { requests, events, window })
    }

    pub fn send(&self, request: Request) {
        if self.requests.send(request).is_ok() {
            sys::poke(self.window);
        }
    }

    /// 우클릭 메뉴. `own`은 맨 위에 얹을 자체 항목 (없으면 빈 목록).
    pub fn menu(&self, paths: Vec<PathBuf>, background: bool, own: Vec<OwnItem>) {
        self.send(Request::Menu { paths, background, own });
    }

    pub fn prepare(&self, paths: Vec<PathBuf>, background: bool) {
        self.send(Request::Prepare { paths, background });
    }

    pub fn discard_prepared(&self) {
        self.send(Request::Discard);
    }

    pub fn properties(&self, paths: Vec<PathBuf>) {
        self.send(Request::Properties(paths));
    }

    pub fn warm(&self, dir: PathBuf) {
        self.send(Request::Warm(dir));
    }

    pub fn verb(&self, paths: Vec<PathBuf>, verb: &'static str) {
        self.send(Request::Verb(paths, verb));
    }

    pub fn open_with(&self, path: PathBuf) {
        self.send(Request::OpenWith(path));
    }

}

/// 뒤에 새 준비나 버리기가 이미 와 있으면 그 준비는 건너뛴다 (우클릭을 연달아 한 경우).
/// (Windows 셸 스레드에서만 부른다.)
#[cfg_attr(not(windows), allow(dead_code))]
fn superseded(request: &Request, later: &[Request]) -> bool {
    matches!(request, Request::Prepare { .. })
        && later.iter().any(|r| matches!(r, Request::Prepare { .. } | Request::Discard))
}

/// 커서가 그 창(자식 창 포함) 위에 있는지.
#[cfg(windows)]
pub fn cursor_over_window(window: isize) -> bool {
    sys::cursor_over_window(window)
}
#[cfg(not(windows))]
pub fn cursor_over_window(_window: isize) -> bool {
    true
}

/// 마우스 왼쪽 단추가 지금 눌려 있는지.
#[cfg(windows)]
pub fn left_button_down() -> bool {
    sys::left_button_down()
}
#[cfg(not(windows))]
pub fn left_button_down() -> bool {
    false
}

/// 마우스를 누른 채 창 밖으로 나갔을 때 Windows의 끌어 놓기를 한다.
/// 화면 스레드에서 부르고, 놓거나 돌아올 때까지 돌아오지 않는다.
///
/// 데이터는 탐색기가 쓰는 셸 데이터 객체라 CF_HDROP을 받는 프로그램은 모두
/// 알아본다. `allowed`가 허용 효과이고, 실제로 일어난 효과는
/// [`DragEnd::Dropped`]로 돌아온다 (이동이면 원래 목록을 새로 읽어야 한다).
/// 커서가 우리 창 위로 돌아오면 취소하고 [`DragEnd::Returned`]를 돌려주므로
/// 앱 안 끌기를 이어 갈 수 있다.
#[cfg(windows)]
pub fn drag_out(main_window: isize, paths: &[PathBuf], allowed: DragEffect) -> DragEnd {
    sys::drag_out(main_window, paths, allowed)
}
#[cfg(not(windows))]
pub fn drag_out(_main_window: isize, _paths: &[PathBuf], _allowed: DragEffect) -> DragEnd {
    DragEnd::Returned
}

#[cfg(windows)]
mod sys {
    use super::{DragEffect, DragEnd, Event, OwnItem, Request};
    use std::cell::RefCell;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, Sender};
    use windows::core::{w, Interface, BOOL, HRESULT, PCSTR, PCWSTR, PSTR};
    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, LPARAM, LRESULT,
        POINT, S_OK, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoTaskMemFree, IDataObject, IPersistFile, CLSCTX_INPROC_SERVER,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, DROPEFFECT, DROPEFFECT_COPY,
        DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        IContextMenu, IContextMenu2, IContextMenu3, IShellFolder, IShellLinkW, ShellLink,
        SHBindToParent, SHGetDesktopFolder, SHParseDisplayName, CMF_CANRENAME, CMF_NORMAL,
        CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, CMIC_MASK_PTINVOKE, GCS_VERBW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DispatchMessageW, GetAncestor, GetCursorPos, GetMessageW, InsertMenuW, PostMessageW,
        RegisterClassExW, SetForegroundWindow, TrackPopupMenuEx, TranslateMessage, WindowFromPoint,
        GA_ROOT, HMENU, MF_BYPOSITION, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, SW_SHOWNORMAL,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_DRAWITEM, WM_INITMENUPOPUP,
        WM_LBUTTONUP, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL, WNDCLASSEXW, WS_POPUP,
    };

    /// 셸 항목 명령 번호는 1..=0x7FFF, 자체 항목은 0x8000부터 쓴다.
    const OWN_BASE: usize = 0x8000;

    thread_local! {
        /// 떠 있는 셸 메뉴. 하위 메뉴(보내기, 연결 프로그램)를 그리려면 메시지를 넘겨줘야 한다.
        static OPEN_MENU: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
            let menu = OPEN_MENU.with(|m| m.borrow().clone());
            if let Some(menu) = menu {
                if let Ok(menu3) = menu.cast::<IContextMenu3>() {
                    let mut result = LRESULT(0);
                    // SAFETY: 창 프로시저가 받은 값을 그대로 넘긴다.
                    if unsafe { menu3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result)) }
                        .is_ok()
                    {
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

    fn create_window() -> windows::core::Result<HWND> {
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
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("rs-alldir-shell"),
                w!("R.S AllDir"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
    }

    pub fn run(
        inbox: Receiver<Request>,
        outbox: Sender<Event>,
        ready: Sender<Option<isize>>,
        wake: impl Fn(),
    ) {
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
            let mut pending: Vec<Request> = inbox.try_iter().collect();
            while !pending.is_empty() {
                let request = pending.remove(0);
                if super::superseded(&request, &pending) {
                    continue;
                }
                let event = match handle(hwnd, &request) {
                    Ok(event) => event,
                    Err(e) => Some(Event::Failed(e.message())),
                };
                if let Some(event) = event {
                    let _ = outbox.send(event);
                    wake();
                }
                pending.extend(inbox.try_iter());
            }
        }
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn wide_str(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 셸이 쓰는 항목 식별자. 다 쓰면 풀어 준다.
    struct Pidl(*mut ITEMIDLIST);

    impl Pidl {
        fn of(path: &Path) -> windows::core::Result<Pidl> {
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
    /// 서로 다른 폴더의 경로를 섞으면 셸이 거부할 수 있다.
    fn ui_object<T: Interface>(hwnd: HWND, paths: &[PathBuf]) -> windows::core::Result<T> {
        let pidls = paths.iter().map(|p| Pidl::of(p)).collect::<windows::core::Result<Vec<_>>>()?;
        let mut folder: Option<IShellFolder> = None;
        let mut children: Vec<*const ITEMIDLIST> = Vec::new();
        for pidl in &pidls {
            let mut child = std::ptr::null_mut();
            // SAFETY: `child`는 `pidl` 안을 가리키며 `pidls`가 살아 있는 동안만 쓴다.
            let parent: IShellFolder = unsafe { SHBindToParent(pidl.0, Some(&mut child))? };
            folder.get_or_insert(parent);
            children.push(child);
        }
        let folder = folder.ok_or_else(windows::core::Error::empty)?;
        // SAFETY: 모두 같은 폴더의 항목이다.
        unsafe { folder.GetUIObjectOf(hwnd, &children, None) }
    }

    fn items_menu(hwnd: HWND, paths: &[PathBuf]) -> windows::core::Result<IContextMenu> {
        ui_object(hwnd, paths)
    }

    fn background_menu(hwnd: HWND, dir: &Path) -> windows::core::Result<IContextMenu> {
        let pidl = Pidl::of(dir)?;
        // SAFETY: 바탕 화면 폴더에서 `dir` 폴더 객체를 얻는다.
        unsafe {
            let folder: IShellFolder = SHGetDesktopFolder()?.BindToObject(pidl.0, None)?;
            folder.CreateViewObject(hwnd)
        }
    }

    /// 항목을 채워 둔 셸 메뉴.
    struct Built {
        menu: IContextMenu,
        popup: HMENU,
    }

    impl Built {
        fn new(hwnd: HWND, paths: &[PathBuf], background: bool) -> windows::core::Result<Built> {
            let menu = match paths.first() {
                Some(dir) if background => background_menu(hwnd, dir)?,
                _ => items_menu(hwnd, paths)?,
            };
            // SAFETY: 만든 메뉴는 `Drop`이 없앤다.
            let built = Built { popup: unsafe { CreatePopupMenu()? }, menu };
            unsafe {
                built.menu.QueryContextMenu(built.popup, 0, 1, 0x7FFF, CMF_NORMAL | CMF_CANRENAME).ok()?;
            }
            Ok(built)
        }
    }

    impl Drop for Built {
        fn drop(&mut self) {
            // SAFETY: `new`에서 만든 메뉴를 한 번만 없앤다.
            let _ = unsafe { DestroyMenu(self.popup) };
        }
    }

    thread_local! {
        /// 미리 만들어 둔 메뉴와 그 대상.
        static PREPARED: RefCell<Option<(Vec<PathBuf>, bool, Built)>> = const { RefCell::new(None) };
    }

    fn window_under_cursor_is(hwnd: HWND) -> bool {
        let mut at = POINT::default();
        // SAFETY: 조회만 한다.
        unsafe { GetCursorPos(&mut at).is_ok() && GetAncestor(WindowFromPoint(at), GA_ROOT) == hwnd }
    }

    pub fn cursor_over_window(main: isize) -> bool {
        window_under_cursor_is(HWND(main as *mut _))
    }

    pub fn left_button_down() -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
        // SAFETY: 키 상태를 읽기만 한다. 최상위 비트가 눌림이다.
        unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
    }

    // `implement` 매크로가 `windows_core::` 경로로 펼치므로 windows-core가
    // 직접 의존성으로 필요하다 (0.17판 Cargo.toml과 같다).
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

    fn to_drop_effect(effect: DragEffect) -> DROPEFFECT {
        match effect {
            DragEffect::Copy => DROPEFFECT_COPY,
            DragEffect::Move => DROPEFFECT_MOVE,
            DragEffect::Link => DROPEFFECT_LINK,
            DragEffect::Any => DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
        }
    }

    fn from_drop_effect(effect: DROPEFFECT) -> Option<DragEffect> {
        // 받는 쪽은 보통 하나만 돌려주지만, 여럿이면 이동 > 복사 > 바로가기 순으로 읽는다.
        if effect.0 & DROPEFFECT_MOVE.0 != 0 {
            Some(DragEffect::Move)
        } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
            Some(DragEffect::Copy)
        } else if effect.0 & DROPEFFECT_LINK.0 != 0 {
            Some(DragEffect::Link)
        } else {
            None
        }
    }

    pub fn drag_out(main: isize, paths: &[PathBuf], allowed: DragEffect) -> DragEnd {
        let hwnd = HWND(main as *mut _);
        let end = std::rc::Rc::new(std::cell::Cell::new(DragEnd::Cancelled));
        let run = || -> windows::core::Result<DragEnd> {
            // SAFETY: 화면 스레드에 OLE를 켠다. 이미 켜져 있으면 S_FALSE가 오고
            // 그 경우에도 끌기는 되므로 결과를 보지 않는다. 끄지는 않는다
            // (다른 코드가 켜 둔 것일 수 있다).
            let _ = unsafe { OleInitialize(None) };
            // 탐색기와 같은 셸 데이터 객체: CF_HDROP과 셸 항목 목록을 함께 담는다.
            let data: IDataObject = ui_object(hwnd, paths)?;
            let source: IDropSource = DragSource { home: hwnd, end: end.clone() }.into();
            let mut done = DROPEFFECT_NONE;
            // SAFETY: 두 객체는 호출 동안 살아 있고, `done`은 쓰기 가능한 자리다.
            let result = unsafe { DoDragDrop(&data, &source, to_drop_effect(allowed), &mut done) };
            Ok(if result == DRAGDROP_S_DROP {
                match from_drop_effect(done) {
                    Some(effect) => DragEnd::Dropped(effect),
                    None => DragEnd::Cancelled,
                }
            } else if end.get() == DragEnd::Returned {
                DragEnd::Returned
            } else {
                DragEnd::Cancelled
            })
        };
        let outcome = run().unwrap_or(DragEnd::Returned);
        // 마우스 버튼을 뗀 알림은 Windows 끌기가 가져갔다. 창에 알려야 눌린 채로 남지 않는다.
        // 창 위에서 뗐으면 그 자리에서 뗀 것으로 해 앱 끌기가 마무리한다.
        // SAFETY: 조회와 알림만 한다.
        unsafe {
            let released = GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0;
            if released || outcome != DragEnd::Returned {
                let mut at = POINT::default();
                let _ = GetCursorPos(&mut at);
                let _ = ScreenToClient(hwnd, &mut at);
                let lparam = ((at.y as u16 as u32) << 16 | at.x as u16 as u32) as isize;
                let _ = PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lparam));
            }
        }
        outcome
    }

    fn invoke(
        menu: &IContextMenu,
        hwnd: HWND,
        verb: PCSTR,
        verb_w: PCWSTR,
        at: POINT,
    ) -> windows::core::Result<()> {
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
        unsafe {
            menu.InvokeCommand(
                (&info as *const CMINVOKECOMMANDINFOEX).cast::<CMINVOKECOMMANDINFO>(),
            )
        }
    }

    fn show_menu(
        hwnd: HWND,
        paths: &[PathBuf],
        background: bool,
        own: &[OwnItem],
    ) -> windows::core::Result<Option<Event>> {
        // 같은 대상으로 미리 만든 것이 있으면 그것을 쓴다.
        let built = match PREPARED.take() {
            Some((p, b, built)) if p == paths && b == background => built,
            _ => Built::new(hwnd, paths, background)?,
        };
        let (menu, popup) = (built.menu.clone(), built.popup);
        // SAFETY: 메뉴는 `built`가 이 함수 끝까지 살려 둔다.
        unsafe {
            let shown = (|| {
                // 통합 메뉴: 자체 기능을 맨 위에, 구분선 아래에 Windows 셸 항목.
                if !own.is_empty() {
                    let _ = InsertMenuW(popup, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
                    // 뒤에서부터 넣어야 넘긴 순서대로 보인다.
                    for (index, item) in own.iter().enumerate().rev() {
                        let flags = MF_BYPOSITION
                            | MF_STRING
                            | if item.enabled { Default::default() } else { MF_GRAYED };
                        let label = wide_str(&item.label);
                        let _ = InsertMenuW(
                            popup,
                            0,
                            flags,
                            OWN_BASE + index,
                            PCWSTR(label.as_ptr()),
                        );
                    }
                }
                let mut at = POINT::default();
                GetCursorPos(&mut at)?;
                OPEN_MENU.with(|m| *m.borrow_mut() = Some(menu.clone()));
                let _ = SetForegroundWindow(hwnd);
                let chosen =
                    TrackPopupMenuEx(popup, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, hwnd, None).0;
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                if chosen <= 0 {
                    return Ok(None);
                }
                if (chosen as usize) >= OWN_BASE {
                    let index = chosen as usize - OWN_BASE;
                    return Ok(own.get(index).map(|item| Event::Own {
                        id: item.id,
                        paths: paths.to_vec(),
                    }));
                }
                let offset = chosen as usize - 1;
                let mut name = [0u16; 128];
                let known = menu
                    .GetCommandString(
                        offset,
                        GCS_VERBW,
                        None,
                        PSTR(name.as_mut_ptr().cast()),
                        name.len() as u32,
                    )
                    .is_ok();
                let end = name.iter().position(|&c| c == 0).unwrap_or(0);
                if known
                    && !background
                    && paths.len() == 1
                    && String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("rename")
                {
                    return Ok(Some(Event::Rename(paths[0].clone())));
                }
                // 번호로 고른 명령은 문자열 자리에 번호를 넣어 넘긴다 (MAKEINTRESOURCE).
                invoke(&menu, hwnd, PCSTR(offset as *const u8), PCWSTR(offset as *const u16), at)?;
                Ok(Some(Event::Changed))
            })();
            OPEN_MENU.with(|m| *m.borrow_mut() = None);
            shown
        }
    }

    fn run_verb(hwnd: HWND, paths: &[PathBuf], verb: &str) -> windows::core::Result<()> {
        let verb_a: Vec<u8> = verb.bytes().chain(Some(0)).collect();
        let verb_w: Vec<u16> = verb.encode_utf16().chain(Some(0)).collect();
        let menu = items_menu(hwnd, paths)?;
        // SAFETY: 명령을 부르기 전에 메뉴를 한 번 채워야 한다.
        unsafe {
            let popup = CreatePopupMenu()?;
            let filled = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL).ok();
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let result = filled.and_then(|()| {
                invoke(&menu, hwnd, PCSTR(verb_a.as_ptr()), PCWSTR(verb_w.as_ptr()), at)
            });
            let _ = DestroyMenu(popup);
            result
        }
    }

    fn shortcut(target: &Path, link: &Path) -> windows::core::Result<()> {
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
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join(relative)
    }

    fn start(command: &mut std::process::Command) -> windows::core::Result<()> {
        command.spawn().map(|_| ()).map_err(|e| {
            windows::core::Error::new(windows::core::HRESULT(0x8000_4005_u32 as i32), e.to_string())
        })
    }

    fn handle(hwnd: HWND, request: &Request) -> windows::core::Result<Option<Event>> {
        match request {
            Request::Menu { paths, background, own } => {
                return show_menu(hwnd, paths, *background, own)
            }
            Request::Warm(dir) => {
                if let Ok(menu) = items_menu(hwnd, std::slice::from_ref(dir)) {
                    // SAFETY: 메뉴는 여기서 만들고 바로 없앤다.
                    unsafe {
                        if let Ok(popup) = CreatePopupMenu() {
                            let _ = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL | CMF_CANRENAME);
                            let _ = DestroyMenu(popup);
                        }
                    }
                }
            }
            Request::Prepare { paths, background } => {
                // 만들지 못해도 조용히 넘어간다: 메뉴를 열 때 다시 만들고 그때 알린다.
                let built = Built::new(hwnd, paths, *background).ok();
                PREPARED.set(built.map(|b| (paths.clone(), *background, b)));
            }
            Request::Discard => PREPARED.set(None),
            Request::Properties(paths) => run_verb(hwnd, paths, "properties")?,
            Request::Verb(paths, verb) => {
                run_verb(hwnd, paths, verb)?;
                return Ok(Some(Event::Changed));
            }
            Request::OpenWith(path) => {
                // rundll32는 뒤의 글자 전체를 경로로 읽으므로 따옴표를 붙이지 않는다.
                start(
                    std::process::Command::new(system(r"System32\rundll32.exe"))
                        .raw_arg("shell32.dll,OpenAs_RunDLL")
                        .raw_arg(path),
                )?;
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
                    start(
                        std::process::Command::new(system(
                            r"System32\WindowsPowerShell\v1.0\powershell.exe",
                        ))
                        .current_dir(dir)
                        .creation_flags(CREATE_NEW_CONSOLE),
                    )?;
                }
            }
        }
        Ok(None)
    }

    /// 시험용: 화면에 띄우지 않고 셸 메뉴의 항목 수만 센다.
    #[cfg(test)]
    pub fn menu_len(paths: &[PathBuf], background: bool) -> windows::core::Result<i32> {
        use windows::Win32::UI::WindowsAndMessaging::GetMenuItemCount;
        // SAFETY: 이 시험 스레드에서 만들고 없앤다.
        unsafe {
            let _ = OleInitialize(None);
            let hwnd = create_window()?;
            let menu = if background {
                background_menu(hwnd, &paths[0])?
            } else {
                items_menu(hwnd, paths)?
            };
            let popup = CreatePopupMenu()?;
            menu.QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL | CMF_CANRENAME).ok()?;
            let count = GetMenuItemCount(Some(popup));
            let _ = DestroyMenu(popup);
            Ok(count)
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Event, Request};
    use std::sync::mpsc::{Receiver, Sender};

    pub fn poke(_window: isize) {}

    pub fn run(
        _inbox: Receiver<Request>,
        _outbox: Sender<Event>,
        ready: Sender<Option<isize>>,
        _wake: impl Fn(),
    ) {
        let _ = ready.send(None);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_prepared_menu_is_built() {
        let prepare = || Request::Prepare { paths: vec![PathBuf::from("a")], background: false };
        let menu = Request::Menu { paths: vec![PathBuf::from("a")], background: false, own: vec![] };
        assert!(superseded(&prepare(), &[prepare()]));
        assert!(superseded(&prepare(), &[Request::Discard]));
        // 바로 고른 메뉴는 준비한 것을 그대로 쓴다.
        assert!(!superseded(&prepare(), &[menu.clone()]));
        assert!(!superseded(&menu, &[Request::Discard]));
    }

    #[test]
    #[ignore = "Windows 셸을 실제로 부른다: 직접 실행"]
    fn the_real_shell_builds_menus_and_shortcuts() {
        let dir = std::env::temp_dir().join(format!("rsalldir_shell_한글_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("첫 파일.txt"), dir.join("둘.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        for (paths, background) in
            [(vec![a.clone()], false), (vec![a.clone(), b.clone()], false), (vec![dir.clone()], true)]
        {
            let count = sys::menu_len(&paths, background).unwrap();
            println!("{paths:?} background={background}: {count} items");
            assert!(count >= 3, "{count}");
        }
        let shell = Shell::start(|| {}).expect("shell thread");
        let link = dir.join("첫 파일 - 바로 가기.lnk");
        shell.send(Request::Shortcut { target: a.clone(), link: link.clone() });
        let event = shell
            .events
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("reply");
        assert!(matches!(event, Event::Changed), "{event:?}");
        assert!(std::fs::metadata(&link).unwrap().len() > 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
