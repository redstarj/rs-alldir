//! 트레이 아이콘, 전역 단축키, 중복 실행 방지, Windows 시작 시 실행.
//!
//! 창을 숨기면 eframe은 화면을 갱신하지 않는다. 그래서 트레이는 자기 스레드에서 메시지를 받고,
//! 앱 창을 Windows API로 직접 띄운 다음 무슨 일이 있었는지 알려 준다.

use std::path::PathBuf;
use crate::shell::DragEnd;
use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};

use eframe::egui;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::WindowId;

/// 검색 창을 부르는 전역 단축키.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hotkey {
    Off,
    #[default]
    CtrlAltF,
    CtrlAltSpace,
    WinAltF,
}

pub const HOTKEYS: [(Hotkey, &str); 4] = [
    (Hotkey::CtrlAltF, "Ctrl+Alt+F"),
    (Hotkey::CtrlAltSpace, "Ctrl+Alt+Space"),
    (Hotkey::WinAltF, "Win+Alt+F"),
    (Hotkey::Off, "-"),
];

impl Hotkey {
    pub fn id(self) -> &'static str {
        match self {
            Hotkey::Off => "off",
            Hotkey::CtrlAltF => "ctrl-alt-f",
            Hotkey::CtrlAltSpace => "ctrl-alt-space",
            Hotkey::WinAltF => "win-alt-f",
        }
    }

    pub fn parse(text: &str) -> Self {
        HOTKEYS.iter().map(|h| h.0).find(|h| h.id() == text.trim()).unwrap_or_default()
    }

    /// `RegisterHotKey`의 (보조 키, 가상 키).
    #[cfg(windows)]
    fn codes(self) -> Option<(u32, u32)> {
        const ALT: u32 = 1;
        const CTRL: u32 = 2;
        const WIN: u32 = 8;
        const SPACE: u32 = 0x20;
        match self {
            Hotkey::Off => None,
            Hotkey::CtrlAltF => Some((CTRL | ALT, u32::from(b'F'))),
            Hotkey::CtrlAltSpace => Some((CTRL | ALT, SPACE)),
            Hotkey::WinAltF => Some((WIN | ALT, u32::from(b'F'))),
        }
    }
}

/// 트레이에서 일어난 일. `was_hidden`은 창이 숨어 있었는지.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Search { was_hidden: bool },
    Open { was_hidden: bool },
    Quit,
    /// 다른 프로그램이 이미 쓰는 단축키라 등록하지 못했다.
    HotkeyTaken,
}

pub struct Tray {
    pub events: Receiver<Event>,
    /// 트레이 숨은 창 (끝낼 때 닫는다).
    window: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Tray {
    fn drop(&mut self) {
        sys::close(self.window);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// 트레이 아이콘을 띄운다. `main`은 앱 창의 핸들.
pub fn start(ctx: egui::Context, main: isize, hotkey: Hotkey) -> Option<Tray> {
    let (events_tx, events) = channel();
    let (ready_tx, ready) = channel();
    let thread = std::thread::spawn(move || sys::run(ctx, main, hotkey, events_tx, ready_tx));
    let window = ready.recv().ok().flatten()?;
    Some(Tray { events, window, thread: Some(thread) })
}

/// 실행 파일마다 다른 이름: 설치판과 포터블판은 따로 뜰 수 있다.
fn instance_name(exe: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    exe.to_string_lossy().to_lowercase().hash(&mut h);
    format!("rs-alldir-tray-{:016x}", h.finish())
}

/// 다른 프로세스가 창을 띄우라고 알리면 `main` 창을 앞으로 가져온다. 트레이를 끈 창을 위한 것.
pub fn listen_for_second_instance(ctx: egui::Context, main: isize) {
    if let Ok(exe) = std::env::current_exe() {
        sys::listen(&instance_name(&exe), ctx, main);
    }
}

/// 같은 프로그램이 이미 떠 있으면 그 창을 띄우라고 알리고 true를 돌려준다.
pub fn hand_over_to_running_instance() -> bool {
    std::env::current_exe().is_ok_and(|exe| sys::hand_over(&instance_name(&exe)))
}

pub fn hide_window(main: isize) {
    sys::hide(main);
}

/// 창을 트레이로 숨긴 상태인지.
static HIDDEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// 붙여넣기 키를 눌렀다. egui는 클립보드에 글자가 없으면(파일만 있으면) Ctrl+V를 버리므로 따로 알린다.
    static PASTE_KEY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    static MODIFIERS: std::cell::Cell<ModifiersState> = const { std::cell::Cell::new(ModifiersState::empty()) };
}

/// Ctrl+V 또는 Shift+Insert. 한글 자판처럼 글자 키가 라틴 문자가 아니면 자리로 본다.
fn is_paste_key(physical: PhysicalKey, logical: &Key, mods: ModifiersState) -> bool {
    let v = match logical {
        Key::Character(c) if c.is_ascii() => c.eq_ignore_ascii_case("v"),
        _ => physical == PhysicalKey::Code(KeyCode::KeyV),
    };
    (mods.control_key() && !mods.alt_key() && v) || (mods.shift_key() && !mods.control_key() && physical == PhysicalKey::Code(KeyCode::Insert))
}

thread_local! {
    static DRAG_REQUEST: std::cell::RefCell<Option<(isize, Vec<PathBuf>)>> = const { std::cell::RefCell::new(None) };
    static DRAG_END: std::cell::Cell<Option<DragEnd>> = const { std::cell::Cell::new(None) };
}

/// 창 밖 끌기를 부탁한다. 화면을 그리는 중에 바로 하면 창 메시지가 겹쳐 들어온다.
#[cfg_attr(test, allow(dead_code))]
pub fn request_drag_out(window: isize, paths: Vec<PathBuf>) {
    DRAG_REQUEST.with(|r| *r.borrow_mut() = Some((window, paths)));
}

pub fn take_drag_end() -> Option<DragEnd> {
    DRAG_END.with(|e| e.take())
}

/// 시험용: 끌기가 끝난 것처럼 만든다.
#[cfg(test)]
pub fn finish_drag_out(end: DragEnd) {
    DRAG_END.with(|e| e.set(Some(end)));
}

pub fn note_paste_key() {
    PASTE_KEY.with(|p| p.set(true));
}

/// 눌렸으면 한 번만 true.
pub fn take_paste_key() -> bool {
    PASTE_KEY.with(|p| p.replace(false))
}

/// eframe 0.32는 숨은 창에 다시 그리기를 요청하면 화면이 올 때까지 쉬지 않고 돈다
/// (CPU 코어 하나를 계속 쓴다). 숨어 있는 동안에는 일이 올 때까지 재운다.
pub struct SleepWhileHidden<A>(pub A);

impl<T: 'static, A: ApplicationHandler<T>> ApplicationHandler<T> for SleepWhileHidden<A> {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.0.new_events(event_loop, cause);
    }
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.0.resumed(event_loop);
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: T) {
        self.0.user_event(event_loop, event);
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match &event {
            WindowEvent::ModifiersChanged(m) => MODIFIERS.with(|state| state.set(m.state())),
            WindowEvent::KeyboardInput { event: key, is_synthetic: false, .. } if key.state.is_pressed() && !key.repeat => {
                if is_paste_key(key.physical_key, &key.logical_key, MODIFIERS.with(|state| state.get())) {
                    note_paste_key();
                }
            }
            _ => {}
        }
        self.0.window_event(event_loop, id, event);
    }
    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.0.device_event(event_loop, id, event);
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.0.about_to_wait(event_loop);
        if let Some((window, paths)) = DRAG_REQUEST.with(|r| r.borrow_mut().take()) {
            let end = crate::shell::drag_out(window, &paths);
            DRAG_END.with(|e| e.set(Some(end)));
        }
        if HIDDEN.load(Ordering::Relaxed) {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.0.suspended(event_loop);
    }
    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.0.exiting(event_loop);
    }
    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.0.memory_warning(event_loop);
    }
}

/// 시작 프로그램에 적는 명령.
fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

/// Windows 시작 시 실행이 이 실행 파일로 켜져 있는지.
pub fn autostart_enabled() -> bool {
    std::env::current_exe().is_ok_and(|exe| autostart::read().as_deref() == Some(autostart_command(&exe).as_str()))
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    autostart::write(on.then(|| autostart_command(&exe)))
}

/// 테스트는 실제 레지스트리를 건드리지 않는다.
#[cfg(test)]
mod autostart {
    use std::cell::RefCell;

    thread_local!(static VALUE: RefCell<Option<String>> = const { RefCell::new(None) });

    pub fn read() -> Option<String> {
        VALUE.with(|v| v.borrow().clone())
    }
    pub fn write(value: Option<String>) -> Result<(), String> {
        VALUE.with(|v| *v.borrow_mut() = value);
        Ok(())
    }
}

#[cfg(all(windows, not(test)))]
mod autostart {
    use super::sys::wide;

    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "R.S AllDir";

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(key: isize, sub: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut u16, size: *mut u32) -> i32;
        fn RegSetKeyValueW(key: isize, sub: *const u16, name: *const u16, kind: u32, data: *const u16, size: u32) -> i32;
        fn RegDeleteKeyValueW(key: isize, sub: *const u16, name: *const u16) -> i32;
    }

    pub fn read() -> Option<String> {
        const REG_SZ_ONLY: u32 = 0x2;
        let mut data = [0u16; 1024];
        let mut size = std::mem::size_of_val(&data) as u32;
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr(), REG_SZ_ONLY, std::ptr::null_mut(), data.as_mut_ptr(), &mut size)
        };
        if status != 0 {
            return None;
        }
        let n = data.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&data[..n]))
    }

    pub fn write(value: Option<String>) -> Result<(), String> {
        const REG_SZ: u32 = 1;
        const NOT_FOUND: i32 = 2;
        let status = match value {
            Some(v) => {
                let v = wide(&v);
                unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr(), REG_SZ, v.as_ptr(), (v.len() * 2) as u32) }
            }
            None => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr()) },
        };
        match status {
            0 | NOT_FOUND => Ok(()),
            code => Err(format!("registry error {code}")),
        }
    }
}

#[cfg(all(not(windows), not(test)))]
mod autostart {
    pub fn read() -> Option<String> {
        None
    }
    pub fn write(_value: Option<String>) -> Result<(), String> {
        Err("Windows only".into())
    }
}

#[cfg(windows)]
mod sys {
    use std::cell::RefCell;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::Sender;

    use eframe::egui;

    use super::{instance_name, Event, Hotkey};
    use crate::lang::tr;

    type Handle = isize;

    const WM_DESTROY: u32 = 0x2;
    const WM_CLOSE: u32 = 0x10;
    const WM_LBUTTONUP: u32 = 0x202;
    const WM_RBUTTONUP: u32 = 0x205;
    const WM_HOTKEY: u32 = 0x312;
    const WM_TRAY: u32 = 0x8000 + 1;
    const WM_SECOND_INSTANCE: u32 = 0x8000 + 2;
    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const HOTKEY_ID: i32 = 1;
    const MENU_OPEN: usize = 1;
    const MENU_SEARCH: usize = 2;
    const MENU_QUIT: usize = 3;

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
        fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: *const u8) -> Handle;
        fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
        fn DestroyWindow(window: Handle) -> i32;
        fn GetMessageW(msg: *mut Message, window: Handle, min: u32, max: u32) -> i32;
        fn DispatchMessageW(msg: *const Message) -> isize;
        fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
        fn PostQuitMessage(code: i32);
        fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn RegisterHotKey(window: Handle, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(window: Handle, id: i32) -> i32;
        fn CreatePopupMenu() -> Handle;
        fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, window: Handle, rect: *const u8) -> i32;
        fn DestroyMenu(menu: Handle) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(window: Handle) -> i32;
        fn AllowSetForegroundWindow(process: u32) -> i32;
        fn ShowWindow(window: Handle, command: i32) -> i32;
        fn IsWindowVisible(window: Handle) -> i32;
        fn IsIconic(window: Handle) -> i32;
        fn DestroyIcon(icon: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(action: u32, data: *const NotifyIcon) -> i32;
        fn ExtractIconExW(file: *const u16, index: i32, large: *mut Handle, small: *mut Handle, count: u32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Handle;
        fn CreateMutexW(attributes: *const u8, owner: i32, name: *const u16) -> Handle;
        fn CreateEventW(attributes: *const u8, manual: i32, initial: i32, name: *const u16) -> Handle;
        fn SetEvent(event: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetCurrentProcess() -> Handle;
        fn SetProcessWorkingSetSize(process: Handle, min: usize, max: usize) -> i32;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn show(main: Handle) {
        const SW_SHOW: i32 = 5;
        const SW_RESTORE: i32 = 9;
        super::HIDDEN.store(false, Ordering::Relaxed);
        unsafe {
            ShowWindow(main, if IsIconic(main) != 0 { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(main);
        }
    }

    pub fn hide(main: Handle) {
        super::HIDDEN.store(true, Ordering::Relaxed);
        unsafe { ShowWindow(main, 0) };
        trim_memory();
        // 시작 직후에는 색인 스레드가 아직 도는 중이라, 잠시 뒤에도 숨어 있으면 한 번 더 반납한다.
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(30));
            if unsafe { IsWindowVisible(main) } == 0 {
                trim_memory();
            }
        });
    }

    /// 숨어 있는 동안 쓰지 않는 메모리를 Windows에 돌려준다. 다시 쓰면 필요한 만큼 돌아온다.
    fn trim_memory() {
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }

    pub fn close(window: Handle) {
        unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    }

    pub fn hand_over(name: &str) -> bool {
        const ALREADY_EXISTS: u32 = 183;
        const ANY_PROCESS: u32 = u32::MAX;
        // 이 뮤텍스는 프로그램이 끝날 때까지 잡고 있는다.
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) };
        if mutex == 0 {
            return false;
        }
        let first = unsafe { GetLastError() } != ALREADY_EXISTS;
        // 알림용 이벤트. 처음 켠 쪽이 만들어 두므로, 그 창이 아직 뜨기 전에 온 알림도 남는다.
        let show_event = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(&event_name(name)).as_ptr()) };
        if first {
            return false;
        }
        let other = unsafe { FindWindowW(wide(name).as_ptr(), std::ptr::null()) };
        unsafe { AllowSetForegroundWindow(ANY_PROCESS) };
        // 트레이가 있으면 그쪽에 알려 숨은 창까지 꺼낸다. 없으면 창이 기다리는 이벤트를 켠다.
        let told = unsafe {
            if other != 0 {
                PostMessageW(other, WM_SECOND_INSTANCE, 0, 0) != 0
            } else {
                show_event != 0 && SetEvent(show_event) != 0
            }
        };
        unsafe {
            CloseHandle(mutex);
            if show_event != 0 {
                CloseHandle(show_event);
            }
        }
        told
    }

    fn event_name(name: &str) -> String {
        format!("{name}-show")
    }

    pub fn listen(name: &str, ctx: egui::Context, main: Handle) {
        const INFINITE: u32 = u32::MAX;
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(&event_name(name)).as_ptr()) };
        if event == 0 {
            return;
        }
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(event, INFINITE) } == 0 {
                show(main);
                ctx.request_repaint();
            }
        });
    }

    struct State {
        ctx: egui::Context,
        main: Handle,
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

    /// 창을 띄우고 앱에 알린다.
    fn report(make: impl FnOnce(bool) -> Event) {
        STATE.with(|s| {
            if let Some(s) = s.borrow().as_ref() {
                let was_hidden = unsafe { IsWindowVisible(s.main) } == 0;
                show(s.main);
                let _ = s.events.send(make(was_hidden));
                s.ctx.request_repaint();
            }
        });
    }

    fn menu(window: Handle) {
        const RETURN_COMMAND: u32 = 0x100;
        const SEPARATOR: u32 = 0x800;
        let mut at = Point { x: 0, y: 0 };
        let chosen = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, 0, MENU_SEARCH, wide(tr("검색", "Search")).as_ptr());
            AppendMenuW(menu, 0, MENU_OPEN, wide(tr("R.S AllDir 열기", "Open R.S AllDir")).as_ptr());
            AppendMenuW(menu, SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, 0, MENU_QUIT, wide(tr("끝내기", "Exit")).as_ptr());
            GetCursorPos(&mut at);
            // 바깥을 누르면 메뉴가 닫히게 하려면 먼저 앞으로 가져와야 한다.
            SetForegroundWindow(window);
            let chosen = TrackPopupMenu(menu, RETURN_COMMAND, at.x, at.y, 0, window, std::ptr::null());
            DestroyMenu(menu);
            chosen as usize
        };
        match chosen {
            MENU_OPEN => report(|was_hidden| Event::Open { was_hidden }),
            MENU_SEARCH => report(|was_hidden| Event::Search { was_hidden }),
            MENU_QUIT => report(|_| Event::Quit),
            _ => {}
        }
    }

    unsafe extern "system" fn window_proc(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
        match message {
            WM_TRAY => match lparam as u32 & 0xffff {
                WM_LBUTTONUP => report(|was_hidden| Event::Open { was_hidden }),
                WM_RBUTTONUP => menu(window),
                _ => {}
            },
            WM_HOTKEY => report(|was_hidden| Event::Search { was_hidden }),
            WM_SECOND_INSTANCE => report(|was_hidden| Event::Open { was_hidden }),
            WM_CLOSE => {
                UnregisterHotKey(window, HOTKEY_ID);
                Shell_NotifyIconW(NIM_DELETE, &notify_icon(window, 0));
                DestroyWindow(window);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => {
                let again = STATE.with(|s| s.borrow().as_ref().filter(|s| s.taskbar_created == message).map(|s| s.icon));
                if let Some(icon) = again {
                    Shell_NotifyIconW(NIM_ADD, &notify_icon(window, icon));
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
        }
        0
    }

    pub fn run(ctx: egui::Context, main: Handle, hotkey: Hotkey, events: Sender<Event>, ready: Sender<Option<Handle>>) {
        let Ok(exe) = std::env::current_exe() else {
            let _ = ready.send(None);
            return;
        };
        let class_name = wide(&instance_name(&exe));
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
        let window = unsafe { CreateWindowExW(0, class_name.as_ptr(), class_name.as_ptr(), 0, 0, 0, 0, 0, 0, 0, instance, std::ptr::null()) };
        if window == 0 {
            let _ = ready.send(None);
            return;
        }
        let mut icon = 0;
        let path = wide(&exe.to_string_lossy());
        unsafe { ExtractIconExW(path.as_ptr(), 0, std::ptr::null_mut(), &mut icon, 1) };
        let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
        STATE.with(|s| *s.borrow_mut() = Some(State { ctx, main, events: events.clone(), taskbar_created, icon }));
        unsafe { Shell_NotifyIconW(NIM_ADD, &notify_icon(window, icon)) };
        if let Some((modifiers, key)) = hotkey.codes() {
            const NO_REPEAT: u32 = 0x4000;
            if unsafe { RegisterHotKey(window, HOTKEY_ID, modifiers | NO_REPEAT, key) } == 0 {
                let _ = events.send(Event::HotkeyTaken);
            }
        }
        let _ = ready.send(Some(window));
        let mut message: Message = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut message, 0, 0, 0) } > 0 {
            unsafe { DispatchMessageW(&message) };
        }
        STATE.with(|s| *s.borrow_mut() = None);
        if icon != 0 {
            unsafe { DestroyIcon(icon as *mut _) };
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use std::sync::mpsc::Sender;

    use eframe::egui;

    pub fn run(_: egui::Context, _: isize, _: super::Hotkey, _: Sender<super::Event>, ready: Sender<Option<isize>>) {
        let _ = ready.send(None);
    }
    pub fn close(_: isize) {}
    pub fn hide(_: isize) {}
    pub fn hand_over(_: &str) -> bool {
        false
    }
    pub fn listen(_: &str, _: egui::Context, _: isize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_second_start_is_handed_to_the_first_even_without_a_tray() {
        let name = format!("rs-alldir-test-{}", std::process::id());
        assert!(!sys::hand_over(&name), "처음 켠 것은 그대로 뜬다");
        assert!(sys::hand_over(&name), "두 번째는 넘기고 끝낸다");
        assert!(sys::hand_over(&name), "세 번째도");
    }

    #[test]
    fn hotkey_choices_survive_saving() {
        for (h, _) in HOTKEYS {
            assert_eq!(Hotkey::parse(h.id()), h);
        }
        assert_eq!(Hotkey::parse("엉뚱한 값"), Hotkey::CtrlAltF);
    }

    #[test]
    fn autostart_runs_this_exe_hidden_in_the_tray() {
        assert_eq!(autostart_command(Path::new(r"C:\a b\rs-alldir.exe")), r#""C:\a b\rs-alldir.exe" --tray"#);
        assert!(!autostart_enabled());
        set_autostart(true).unwrap();
        assert!(autostart_enabled());
        set_autostart(false).unwrap();
        assert!(!autostart_enabled());
    }
}

#[cfg(test)]
mod paste_key_tests {
    use super::*;

    #[test]
    fn ctrl_v_and_shift_insert_are_paste_keys_on_any_layout() {
        let v = PhysicalKey::Code(KeyCode::KeyV);
        let insert = PhysicalKey::Code(KeyCode::Insert);
        let ch = |c: &str| Key::Character(c.into());
        let other = Key::Named(winit::keyboard::NamedKey::Insert);
        assert!(is_paste_key(v, &ch("v"), ModifiersState::CONTROL));
        assert!(is_paste_key(v, &ch("ㅍ"), ModifiersState::CONTROL));
        assert!(is_paste_key(insert, &other, ModifiersState::SHIFT));
        assert!(!is_paste_key(v, &ch("v"), ModifiersState::empty()));
        assert!(!is_paste_key(v, &ch("v"), ModifiersState::CONTROL | ModifiersState::ALT), "AltGr");
        assert!(!is_paste_key(v, &ch("k"), ModifiersState::CONTROL), "다른 라틴 자판");
    }
}
