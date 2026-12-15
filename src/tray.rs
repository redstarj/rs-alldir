//! Windows 트레이 아이콘. 자기 스레드에서 숨은 창으로 메시지를 받는다.
//!
//! 더블클릭하거나 우클릭 메뉴에서 "열기"를 고르면 [`Event::Show`],
//! "종료"를 고르면 [`Event::Quit`]를 보낸다. 창을 실제로 띄우고 끄는 일은
//! [`show_window`]/[`hide_window`]/[`toggle_window`]으로 받는 쪽이 한다.
//! Windows가 아니면 빈 채널을 돌려주고 창 함수들은 아무 일도 하지 않는다.
//!
//! 0.17판 `tray.rs`의 raw Win32 방식을 이식했다. `windows` 크레이트를 넣지
//! 않아 컴파일이 가볍다.

use std::sync::mpsc::{channel, Receiver};

/// 트레이에서 일어난 일.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Show,
    Quit,
}

/// 트레이 아이콘 스레드를 시작하고 이벤트 수신 채널을 돌려준다.
pub fn start() -> Receiver<Event> {
    let (tx, rx) = channel();
    #[cfg(windows)]
    std::thread::spawn(move || sys::run(tx));
    #[cfg(not(windows))]
    drop(tx);
    rx
}

/// 창 핸들을 직접 알 때 쓰는 숨기기/보이기. 핸들은 `isize`로 넘긴다
/// (GPUI 창 핸들을 얻기 어려우면 [`main_window`]로 찾는다).

/// 창을 보이게 하고 앞으로 가져온다. 최소화돼 있었으면 되돌린다.
pub fn show_window(window: isize) {
    #[cfg(windows)]
    win::show(window);
    #[cfg(not(windows))]
    let _ = window;
}

/// 창이 화면에 보이는 상태인지.
pub fn is_visible(window: isize) -> bool {
    #[cfg(windows)]
    return win::visible(window as _);
    #[cfg(not(windows))]
    {
        let _ = window;
        false
    }
}

/// 창을 숨긴다. 프로그램은 트레이에 남아 계속 돈다.
pub fn hide_window(window: isize) {
    #[cfg(windows)]
    win::hide(window);
    #[cfg(not(windows))]
    let _ = window;
}

/// 보이면 숨기고, 숨겨져 있으면 보인다. 바꾼 뒤 보이는 상태인지 돌려준다.
pub fn toggle_window(window: isize) -> bool {
    #[cfg(windows)]
    {
        win::toggle(window)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        false
    }
}

/// 창이 지금 보이는 상태인지 (최소화 상태도 보이는 것으로 친다).
pub fn is_window_visible(window: isize) -> bool {
    #[cfg(windows)]
    {
        win::visible(window)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        false
    }
}

/// 이 프로세스의 주 창을 찾는다. 트레이 숨은 창은 제외하고, 보이는 창을
/// 먼저, 그다음 큰 창을 고른다. 숨겨 둔 창도 찾으므로 트레이 "열기"와
/// 전역 단축키 토글에 그대로 쓸 수 있다. 못 찾으면 `None`.
pub fn main_window() -> Option<isize> {
    #[cfg(windows)]
    {
        win::main_window()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
mod win {
    type Handle = isize;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const GW_OWNER: u32 = 4;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(window: Handle, command: i32) -> i32;
        fn IsWindowVisible(window: Handle) -> i32;
        fn IsIconic(window: Handle) -> i32;
        fn IsWindow(window: Handle) -> i32;
        fn SetForegroundWindow(window: Handle) -> i32;
        fn BringWindowToTop(window: Handle) -> i32;
        fn EnumWindows(
            callback: unsafe extern "system" fn(Handle, isize) -> i32,
            param: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(window: Handle, process_id: *mut u32) -> u32;
        fn GetWindow(window: Handle, command: u32) -> Handle;
        fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
        fn GetClassNameW(window: Handle, name: *mut u16, max: i32) -> i32;
        fn GetWindowTextW(window: Handle, text: *mut u16, max: i32) -> i32;
    }

    pub fn visible(window: Handle) -> bool {
        window != 0 && unsafe { IsWindow(window) != 0 && IsWindowVisible(window) != 0 }
    }

    pub fn show(window: Handle) {
        if window == 0 {
            return;
        }
        // SAFETY: 핸들 조회와 표시 상태 변경만 한다.
        unsafe {
            if IsWindow(window) == 0 {
                return;
            }
            ShowWindow(window, if IsIconic(window) != 0 { SW_RESTORE } else { SW_SHOW });
            BringWindowToTop(window);
            SetForegroundWindow(window);
        }
    }

    pub fn hide(window: Handle) {
        if window != 0 {
            // SAFETY: 표시 상태 변경만 한다.
            unsafe {
                if IsWindow(window) != 0 {
                    ShowWindow(window, SW_HIDE);
                }
            }
        }
    }

    pub fn toggle(window: Handle) -> bool {
        if visible(window) && unsafe { IsIconic(window) } == 0 {
            hide(window);
            false
        } else {
            show(window);
            visible(window)
        }
    }

    struct Candidates {
        process_id: u32,
        /// (창, 보이는지, 넓이)
        found: Vec<(Handle, bool, i64)>,
    }

    unsafe extern "system" fn collect(window: Handle, param: isize) -> i32 {
        // SAFETY: `param`은 main_window가 넘긴 Candidates를 가리키고 열거 동안 살아 있다.
        let candidates = unsafe { &mut *(param as *mut Candidates) };
        let mut process_id = 0;
        // SAFETY: 조회만 한다.
        unsafe {
            GetWindowThreadProcessId(window, &mut process_id);
            if process_id != candidates.process_id || GetWindow(window, GW_OWNER) != 0 {
                return 1;
            }
            // 트레이 숨은 창(클래스 이름에 표시가 있다)은 주 창이 아니다.
            let mut class = [0u16; 64];
            let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
            if class.starts_with("rs-alldir-gpui-tray") || class.starts_with("rs-alldir-shell") {
                return 1;
            }
            // 편집 창은 제목이 다르다. 주 창만 고른다.
            let mut title = [0u16; 16];
            let len = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            if String::from_utf16_lossy(&title[..len.max(0) as usize]) != "R.S AllDir" {
                return 1;
            }
            let mut rect = Rect::default();
            let area = if GetWindowRect(window, &mut rect) != 0 {
                i64::from(rect.right - rect.left).abs() * i64::from(rect.bottom - rect.top).abs()
            } else {
                0
            };
            candidates.found.push((window, IsWindowVisible(window) != 0, area));
        }
        1
    }

    pub fn main_window() -> Option<Handle> {
        let mut candidates = Candidates { process_id: std::process::id(), found: Vec::new() };
        // SAFETY: 콜백은 위 Candidates만 만지고, 열거가 끝나면 돌아온다.
        unsafe { EnumWindows(collect, &mut candidates as *mut Candidates as isize) };
        candidates
            .found
            .into_iter()
            // 넓이가 0인 숨은 창(메시지 전용 등)은 버린다.
            .filter(|&(_, _, area)| area > 0)
            .max_by_key(|&(_, visible, area)| (visible, area))
            .map(|(window, _, _)| window)
    }
}

#[cfg(windows)]
mod sys {
    use std::cell::RefCell;
    use std::sync::mpsc::Sender;

    use super::Event;

    type Handle = isize;

    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_TRAY: u32 = 0x8000 + 1;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const MENU_SHOW: usize = 1;
    const MENU_QUIT: usize = 2;

    #[repr(C)]
    struct WindowClass {
        style: u32,
        proc: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
        class_extra: i32,
        window_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    struct Message {
        window: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct NotifyIcon {
        size: u32,
        window: Handle,
        id: u32,
        flags: u32,
        callback: u32,
        icon: Handle,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u8; 16],
        balloon_icon: Handle,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WindowClass) -> u16;
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Handle,
            menu: Handle,
            instance: Handle,
            param: *const u8,
        ) -> Handle;
        fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
        fn DestroyWindow(window: Handle) -> i32;
        fn GetMessageW(msg: *mut Message, window: Handle, min: u32, max: u32) -> i32;
        fn DispatchMessageW(msg: *const Message) -> isize;
        fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
        fn PostQuitMessage(code: i32);
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn CreatePopupMenu() -> Handle;
        fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: Handle,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            window: Handle,
            rect: *const u8,
        ) -> i32;
        fn DestroyMenu(menu: Handle) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(window: Handle) -> i32;
        fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
        fn DestroyIcon(icon: Handle) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(action: u32, data: *const NotifyIcon) -> i32;
        fn ExtractIconExW(
            file: *const u16,
            index: i32,
            large: *mut Handle,
            small: *mut Handle,
            count: u32,
        ) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Handle;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    struct State {
        events: Sender<Event>,
        /// 탐색기가 다시 시작하면 아이콘을 다시 넣는다.
        taskbar_created: u32,
        icon: Handle,
    }

    thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

    fn notify_icon(window: Handle, icon: Handle) -> NotifyIcon {
        const MESSAGE: u32 = 1;
        const ICON: u32 = 2;
        const TIP: u32 = 4;
        let mut data: NotifyIcon = unsafe { std::mem::zeroed() };
        data.size = std::mem::size_of::<NotifyIcon>() as u32;
        data.window = window;
        data.id = 1;
        data.flags = MESSAGE | ICON | TIP;
        data.callback = WM_TRAY;
        data.icon = icon;
        for (slot, c) in data.tip.iter_mut().zip("R.S AllDir".encode_utf16()) {
            *slot = c;
        }
        data
    }

    fn send(event: Event) {
        STATE.with(|s| {
            if let Some(s) = s.borrow().as_ref() {
                let _ = s.events.send(event);
            }
        });
    }

    /// 아이콘을 지우고 스레드를 끝낸다.
    fn shutdown(window: Handle) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &notify_icon(window, 0));
            DestroyWindow(window);
        }
    }

    fn menu(window: Handle) {
        const RETURN_COMMAND: u32 = 0x0100;
        const RIGHT_BUTTON: u32 = 0x0002;
        const SEPARATOR: u32 = 0x0800;
        let mut at = Point { x: 0, y: 0 };
        let chosen = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, 0, MENU_SHOW, wide(crate::lang::tx("열기")).as_ptr());
            AppendMenuW(menu, SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, 0, MENU_QUIT, wide(crate::lang::tx("종료")).as_ptr());
            GetCursorPos(&mut at);
            // 바깥을 누르면 메뉴가 닫히게 하려면 먼저 앞으로 가져와야 한다.
            SetForegroundWindow(window);
            let chosen =
                TrackPopupMenu(menu, RETURN_COMMAND | RIGHT_BUTTON, at.x, at.y, 0, window, std::ptr::null());
            DestroyMenu(menu);
            // 메뉴가 닫힌 뒤 숨은 창이 다음 클릭을 삼키지 않게 한다.
            PostMessageW(window, 0, 0, 0);
            chosen as usize
        };
        match chosen {
            MENU_SHOW => send(Event::Show),
            MENU_QUIT => {
                send(Event::Quit);
                shutdown(window);
            }
            _ => {}
        }
    }

    unsafe extern "system" fn window_proc(
        window: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match message {
            // 기본 버전(0)이라 lparam에 마우스 메시지가 그대로 온다.
            WM_TRAY => match lparam as u32 & 0xffff {
                WM_LBUTTONDBLCLK => send(Event::Show),
                WM_RBUTTONUP => menu(window),
                _ => {}
            },
            WM_CLOSE => shutdown(window),
            WM_DESTROY => PostQuitMessage(0),
            _ => {
                let again = STATE.with(|s| {
                    s.borrow()
                        .as_ref()
                        .filter(|s| s.taskbar_created == message)
                        .map(|s| s.icon)
                });
                if let Some(icon) = again {
                    Shell_NotifyIconW(NIM_ADD, &notify_icon(window, icon));
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
        }
        0
    }

    pub fn run(events: Sender<Event>) {
        // 같은 프로그램을 두 번 띄워도, 껐다 켜도 클래스 이름이 겹치지 않게 한다.
        let class_name = wide(&format!("rs-alldir-gpui-tray-{}", std::process::id()));
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class = WindowClass {
            style: 0,
            proc: window_proc,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: 0,
            cursor: 0,
            background: 0,
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
        };
        // 이미 등록돼 있으면(트레이를 껐다 켠 경우) 실패해도 창은 만들 수 있다.
        unsafe { RegisterClassW(&class) };
        let window = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                instance,
                std::ptr::null(),
            )
        };
        if window == 0 {
            return; // 채널이 닫혀 받는 쪽이 실패를 안다.
        }
        // 실행 파일의 아이콘을 쓰고, 없으면 기본 아이콘으로 떨어진다.
        let mut icon = 0;
        let mut own_icon = false;
        if let Ok(exe) = std::env::current_exe() {
            let path = wide(&exe.to_string_lossy());
            unsafe { ExtractIconExW(path.as_ptr(), 0, std::ptr::null_mut(), &mut icon, 1) };
            own_icon = icon != 0;
        }
        if icon == 0 {
            const IDI_APPLICATION: usize = 32512;
            icon = unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) };
        }
        let taskbar_created =
            unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
        STATE.with(|s| {
            *s.borrow_mut() = Some(State { events, taskbar_created, icon });
        });
        unsafe { Shell_NotifyIconW(NIM_ADD, &notify_icon(window, icon)) };
        let mut message: Message = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut message, 0, 0, 0) } > 0 {
            unsafe { DispatchMessageW(&message) };
        }
        STATE.with(|s| *s.borrow_mut() = None);
        if own_icon {
            unsafe { DestroyIcon(icon) };
        }
    }
}
