//! 같은 실행 파일을 두 번 켜면 이미 떠 있는 창을 앞으로 꺼내고 끝낸다.

/// 이미 떠 있으면 그 창을 띄우고 true. 뮤텍스는 프로그램이 끝날 때까지 잡고 있는다.
#[cfg(windows)]
pub fn hand_over(title: &str) -> bool {
    use std::hash::{Hash, Hasher};
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.hash(&mut hasher);
    let name = HSTRING::from(format!("rs-alldir-gpui-{:016x}", hasher.finish()));
    // SAFETY: 이름은 호출 동안 살아 있고, 핸들은 일부러 닫지 않는다.
    unsafe {
        if CreateMutexW(None, false, &name).is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        if let Ok(window) = FindWindowW(w!("Zed::Window"), &HSTRING::from(title)) {
            let _ = ShowWindow(window, SW_SHOW);
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
    }
    true
}

#[cfg(not(windows))]
pub fn hand_over(_: &str) -> bool {
    false
}
