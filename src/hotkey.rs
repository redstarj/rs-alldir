//! 전역 단축키. 자기 스레드에서 `RegisterHotKey`로 등록하고 눌릴 때마다
//! 채널로 식별자를 보낸다. 창이 숨겨져 있어도, 다른 프로그램이 앞에 있어도 듣는다.
//!
//! 트레이(`tray.rs`)와 같은 raw Win32 방식이라 `windows` 크레이트 feature가
//! 더 필요하지 않다. Windows가 아니면 등록이 모두 실패한 것으로 돌려준다
//! ([`Hotkeys::failed`]에 전부 들어가고 이벤트는 오지 않는다).

use std::sync::mpsc::{channel, Receiver};

/// 단축키 조합의 보조 키. `Modifiers::CTRL | Modifiers::ALT`처럼 합친다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const ALT: Modifiers = Modifiers(1);
    pub const CTRL: Modifiers = Modifiers(2);
    pub const SHIFT: Modifiers = Modifiers(4);
    pub const WIN: Modifiers = Modifiers(8);

    pub fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// `"ctrl"`, `"alt"`, `"shift"`, `"win"`(대소문자 무시) 하나를 읽는다.
    pub fn from_name(name: &str) -> Option<Modifiers> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Some(Modifiers::CTRL),
            "alt" => Some(Modifiers::ALT),
            "shift" => Some(Modifiers::SHIFT),
            "win" | "super" | "meta" => Some(Modifiers::WIN),
            _ => None,
        }
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Modifiers;
    fn bitor(self, rhs: Modifiers) -> Modifiers {
        Modifiers(self.0 | rhs.0)
    }
}

impl std::fmt::Display for Modifiers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut first = true;
        for (flag, name) in [
            (Modifiers::CTRL, "Ctrl"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::SHIFT, "Shift"),
            (Modifiers::WIN, "Win"),
        ] {
            if self.contains(flag) {
                if !first {
                    write!(f, "+")?;
                }
                write!(f, "{name}")?;
                first = false;
            }
        }
        Ok(())
    }
}

/// 단축키 하나. `key`는 가상 키 코드(VK_*)다. [`vk_from_name`]으로 이름을 바꿀 수 있다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    /// 눌렸을 때 채널로 돌아오는 식별자. 0..=0xBFFF여야 하고 겹치면 안 된다.
    pub id: u32,
    pub modifiers: Modifiers,
    pub key: u32,
}

impl Binding {
    pub fn new(id: u32, modifiers: Modifiers, key: u32) -> Binding {
        Binding { id, modifiers, key }
    }

    /// `"Ctrl+Alt+Space"`, `"Win+E"` 같은 표기를 읽는다. 마지막 조각이 키 이름이다.
    pub fn parse(id: u32, text: &str) -> Option<Binding> {
        let mut parts = text.split('+').map(str::trim).filter(|p| !p.is_empty());
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        for part in parts.by_ref() {
            if let Some(flag) = Modifiers::from_name(part) {
                modifiers = modifiers | flag;
            } else {
                key = Some(vk_from_name(part)?);
                break;
            }
        }
        // 키 뒤에 남은 조각이 있으면 잘못 쓴 표기다.
        if parts.next().is_some() {
            return None;
        }
        Some(Binding { id, modifiers, key: key? })
    }
}

/// 키 이름을 가상 키 코드로 바꾼다. 글자·숫자·F1~F24와 자주 쓰는 이름만 안다.
pub fn vk_from_name(name: &str) -> Option<u32> {
    let name = name.trim();
    let upper = name.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() == 1 {
        let c = bytes[0];
        if c.is_ascii_alphanumeric() {
            return Some(c as u32);
        }
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + n - 1); // VK_F1..
            }
        }
    }
    Some(match upper.as_str() {
        "SPACE" => 0x20,
        "ENTER" | "RETURN" => 0x0D,
        "ESC" | "ESCAPE" => 0x1B,
        "TAB" => 0x09,
        "BACKSPACE" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "PAUSE" => 0x13,
        "CAPSLOCK" => 0x14,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "SCROLLLOCK" => 0x91,
        "NUMLOCK" => 0x90,
        "`" | "GRAVE" => 0xC0,
        "-" | "MINUS" => 0xBD,
        "=" | "EQUALS" => 0xBB,
        "[" => 0xDB,
        "]" => 0xDD,
        "\\" => 0xDC,
        ";" | "SEMICOLON" => 0xBA,
        "'" | "QUOTE" => 0xDE,
        "," | "COMMA" => 0xBC,
        "." | "PERIOD" => 0xBE,
        "/" | "SLASH" => 0xBF,
        _ => return None,
    })
}

/// 등록된 전역 단축키들. 떨어뜨리면(Drop) 등록을 풀고 스레드를 끝낸다.
pub struct Hotkeys {
    /// 눌린 단축키의 [`Binding::id`]가 오는 채널.
    pub events: Receiver<u32>,
    /// 등록에 실패한 식별자들 (다른 프로그램이 이미 쓰는 조합, 잘못된 id, 중복 등).
    pub failed: Vec<u32>,
    #[cfg_attr(not(windows), allow(dead_code))]
    thread_id: u32,
}

impl Hotkeys {
    /// 등록을 풀고 스레드를 끝낸다. 이미 끝났으면 아무 일도 없다.
    pub fn stop(&self) {
        #[cfg(windows)]
        sys::stop(self.thread_id);
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 단축키 스레드를 시작한다. 등록 결과([`Hotkeys::failed`])까지 확인하고 돌아온다.
///
/// 키를 누르고 있어도 반복 이벤트는 오지 않는다 (`MOD_NOREPEAT`).
/// 같은 조합을 다른 프로그램이 이미 등록했으면 그 항목만 `failed`에 들어간다.
pub fn start(bindings: Vec<Binding>) -> Result<Hotkeys, String> {
    let (tx, events) = channel();
    #[cfg(windows)]
    {
        let (thread_id, failed) = sys::start(bindings, tx)?;
        Ok(Hotkeys { events, failed, thread_id })
    }
    #[cfg(not(windows))]
    {
        drop(tx);
        let failed = bindings.iter().map(|b| b.id).collect();
        Ok(Hotkeys { events, failed, thread_id: 0 })
    }
}

#[cfg(windows)]
mod sys {
    use super::{Binding, Modifiers};
    use std::sync::mpsc::{channel, Sender};

    const WM_HOTKEY: u32 = 0x0312;
    const WM_QUIT: u32 = 0x0012;
    const MOD_NOREPEAT: u32 = 0x4000;
    /// RegisterHotKey 식별자의 허용 범위.
    const MAX_ID: u32 = 0xBFFF;

    #[repr(C)]
    struct Message {
        window: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(window: isize, id: i32, modifiers: u32, key: u32) -> i32;
        fn UnregisterHotKey(window: isize, id: i32) -> i32;
        fn GetMessageW(msg: *mut Message, window: isize, min: u32, max: u32) -> i32;
        fn PostThreadMessageW(thread_id: u32, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    fn flags(modifiers: Modifiers) -> u32 {
        // Modifiers의 비트 배치가 MOD_ALT/CTRL/SHIFT/WIN 값과 같다.
        modifiers.0 as u32 | MOD_NOREPEAT
    }

    pub fn stop(thread_id: u32) {
        if thread_id != 0 {
            // SAFETY: 그 스레드의 메시지 큐에 종료 알림만 넣는다.
            unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
        }
    }

    pub fn start(bindings: Vec<Binding>, events: Sender<u32>) -> Result<(u32, Vec<u32>), String> {
        let (ready_tx, ready_rx) = channel::<(u32, Vec<u32>)>();
        std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || run(bindings, events, ready_tx))
            .map_err(|e| tf!("단축키 스레드 시작 실패: {e}"; e))?;
        ready_rx.recv().map_err(|_| crate::lang::tx("단축키 스레드가 응답하지 않는다").to_string())
    }

    fn run(bindings: Vec<Binding>, events: Sender<u32>, ready: Sender<(u32, Vec<u32>)>) {
        // 창 없이 스레드에 등록하면 WM_HOTKEY가 이 스레드 큐로 온다.
        let mut registered: Vec<i32> = Vec::new();
        let mut failed: Vec<u32> = Vec::new();
        for binding in &bindings {
            let duplicate = registered.contains(&(binding.id as i32));
            let ok = !duplicate
                && binding.id <= MAX_ID
                && binding.key != 0
                // SAFETY: 등록만 한다. 실패하면 0이 돌아온다.
                && unsafe {
                    RegisterHotKey(0, binding.id as i32, flags(binding.modifiers), binding.key)
                } != 0;
            if ok {
                registered.push(binding.id as i32);
            } else {
                failed.push(binding.id);
            }
        }
        // SAFETY: 자기 스레드 식별자 조회.
        let thread_id = unsafe { GetCurrentThreadId() };
        if ready.send((thread_id, failed)).is_err() {
            // 받는 쪽이 사라졌으면 등록을 풀고 끝낸다.
            unregister(&registered);
            return;
        }
        let mut message: Message = unsafe { std::mem::zeroed() };
        // SAFETY: 표준 메시지 루프. WM_QUIT에서 0이 돌아온다.
        while unsafe { GetMessageW(&mut message, 0, 0, 0) } > 0 {
            if message.message == WM_HOTKEY && events.send(message.wparam as u32).is_err() {
                break; // 받는 쪽이 사라졌다.
            }
        }
        unregister(&registered);
    }

    fn unregister(ids: &[i32]) {
        for &id in ids {
            // SAFETY: 이 스레드가 등록한 것만 푼다.
            unsafe { UnregisterHotKey(0, id) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_text_is_parsed() {
        let b = Binding::parse(1, "Ctrl+Alt+Space").unwrap();
        assert_eq!(b.modifiers, Modifiers::CTRL | Modifiers::ALT);
        assert_eq!(b.key, 0x20);
        assert_eq!(Binding::parse(2, "win+e").unwrap().key, b'E' as u32);
        assert_eq!(Binding::parse(3, "F9").unwrap().modifiers, Modifiers::NONE);
        for bad in ["", "Ctrl+", "Ctrl+Alt", "Ctrl+Nope", "A+B", "Ctrl++Space+Extra"] {
            assert_eq!(Binding::parse(4, bad), None, "{bad}");
        }
    }

    #[test]
    fn key_names_cover_the_usual_ones() {
        assert_eq!(vk_from_name("a"), Some(b'A' as u32));
        assert_eq!(vk_from_name("9"), Some(b'9' as u32));
        assert_eq!(vk_from_name("F1"), Some(0x70));
        assert_eq!(vk_from_name("F24"), Some(0x87));
        assert_eq!(vk_from_name("F25"), None);
        assert_eq!(vk_from_name("`"), Some(0xC0));
        assert_eq!(vk_from_name("없는키"), None);
    }

    #[test]
    fn modifiers_print_in_a_stable_order() {
        assert_eq!((Modifiers::WIN | Modifiers::CTRL).to_string(), "Ctrl+Win");
        assert_eq!(Modifiers::NONE.to_string(), "");
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_everything_fails_to_register() {
        let hotkeys = start(vec![Binding::parse(7, "Ctrl+Space").unwrap()]).unwrap();
        assert_eq!(hotkeys.failed, vec![7]);
        assert!(hotkeys.events.try_recv().is_err());
    }
}
