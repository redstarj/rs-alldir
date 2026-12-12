//! 화면 언어: 한국어 / English. 문구는 쓰는 자리에 두 언어를 나란히 적는다.

/// 지금 화면 언어가 영어인지.
pub fn english() -> bool {
    store::get()
}

pub fn set_english(on: bool) {
    store::set(on);
}

/// 지금 언어의 문구.
pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    if english() {
        en
    } else {
        ko
    }
}

/// `format!`의 두 언어판: `tf!("{n}개", "{n} items")`.
macro_rules! tf {
    ($ko:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() {
            format!($en $(, $arg)*)
        } else {
            format!($ko $(, $arg)*)
        }
    };
}

/// 저장한 선택이 없을 때: Windows 표시 언어가 한국어가 아니면 영어.
pub fn system_is_english() -> bool {
    #[cfg(all(windows, not(test)))]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        const KOREAN: u16 = 0x12;
        (unsafe { GetUserDefaultUILanguage() } & 0x3ff) != KOREAN
    }
    #[cfg(not(all(windows, not(test))))]
    {
        false
    }
}

#[cfg(not(test))]
mod store {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ENGLISH: AtomicBool = AtomicBool::new(false);

    pub fn get() -> bool {
        ENGLISH.load(Ordering::Relaxed)
    }
    pub fn set(on: bool) {
        ENGLISH.store(on, Ordering::Relaxed);
    }
}

/// 테스트는 동시에 돌기 때문에 스레드마다 따로 둔다.
#[cfg(test)]
mod store {
    use std::cell::Cell;

    thread_local!(static ENGLISH: Cell<bool> = const { Cell::new(false) });

    pub fn get() -> bool {
        ENGLISH.with(Cell::get)
    }
    pub fn set(on: bool) {
        ENGLISH.with(|e| e.set(on));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_follows_the_chosen_language() {
        let n = 3;
        assert_eq!(tr("열기", "Open"), "열기");
        assert_eq!(tf!("{n}개", "{n} items"), "3개");
        set_english(true);
        assert_eq!(tr("열기", "Open"), "Open");
        assert_eq!(tf!("{n}개 / {}", "{n} items / {}", 7), "3 items / 7");
        set_english(false);
    }
}
