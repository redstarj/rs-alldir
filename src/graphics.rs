//! 화면을 어느 그래픽 방식으로 그릴지 고른다.
//!
//! 기본은 Vulkan (DirectX 12보다 메모리를 수백 MB 덜 쓴다). 일부 환경(원격 프로그램 등)에서는
//! 시작하다 죽으므로, 화면을 한 번도 못 그리고 끝났으면 DX12로 되돌린다. 원격 데스크톱
//! 접속 중이거나 Vulkan이 없는 PC에서는 그때만 DX12를 쓴다.

use std::fs;
use std::path::Path;

/// 사용자가 고른 방식 (`vulkan` 또는 `dx12`).
pub const SETTING: &str = "graphics-v1.txt";
/// Vulkan으로 시작하는 동안에만 있는 표시.
const STARTING: &str = "graphics-starting-v1.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub vulkan: bool,
    /// 지난번 Vulkan 시작이 끝나지 않아 DX12로 되돌렸다.
    pub fell_back: bool,
}

/// 고른 적이 없으면 Vulkan.
pub fn wanted(dir: &Path) -> bool {
    match fs::read_to_string(dir.join(SETTING)) {
        Ok(text) => text.trim() == "vulkan",
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// 이 PC, 이 접속에서 Vulkan을 시도할 만한지.
pub fn available() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetSystemMetrics(index: i32) -> i32;
        }
        const SM_REMOTESESSION: i32 = 0x1000;
        let loader = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("System32").join("vulkan-1.dll"));
        loader.is_some_and(|p| p.is_file()) && unsafe { GetSystemMetrics(SM_REMOTESESSION) } == 0
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// 그 번호의 프로세스가 아직 돌고 있는지.
fn running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn WaitForSingleObject(handle: isize, millis: u32) -> u32;
            fn CloseHandle(handle: isize) -> i32;
        }
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const WAIT_TIMEOUT: u32 = 258;
        unsafe {
            let handle = OpenProcess(SYNCHRONIZE, 0, pid);
            if handle == 0 {
                return false;
            }
            let alive = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
            CloseHandle(handle);
            alive
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// 프로그램을 시작할 때 한 번 부른다. `available`은 [`available`]의 결과.
pub fn choose(dir: &Path, available: bool) -> Choice {
    let marker = dir.join(STARTING);
    let dx12 = |fell_back| Choice { vulkan: false, fell_back };
    if !wanted(dir) {
        let _ = fs::remove_file(marker);
        return dx12(false);
    }
    if let Ok(text) = fs::read_to_string(&marker) {
        // 방금 연 다른 창이 아직 시작하는 중이면 죽은 것이 아니다.
        if text.trim().parse().is_ok_and(running) {
            return Choice { vulkan: available, fell_back: false };
        }
        let _ = fs::write(dir.join(SETTING), "dx12");
        let _ = fs::remove_file(marker);
        return dx12(true);
    }
    // 표시를 남기지 못하면 죽어도 되돌릴 수 없으니 Vulkan을 쓰지 않는다.
    if !available || fs::create_dir_all(dir).and_then(|()| fs::write(&marker, std::process::id().to_string())).is_err() {
        return dx12(false);
    }
    Choice { vulkan: true, fell_back: false }
}

/// 화면이 그려졌다.
pub fn started(dir: &Path) {
    let _ = fs::remove_file(dir.join(STARTING));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rsalldir_graphics_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn vulkan_is_the_default_where_it_can_run() {
        let d = dir("default");
        assert!(wanted(&d));
        assert_eq!(choose(&d, true), Choice { vulkan: true, fell_back: false });
        // 쓸 수 없는 환경(원격 데스크톱 등)에서는 이번만 DX12이고 선택은 남긴다.
        let d = dir("unavailable");
        assert_eq!(choose(&d, false), Choice { vulkan: false, fell_back: false });
        assert!(wanted(&d) && !d.join(STARTING).exists());
    }

    #[test]
    fn a_chosen_dx12_stays() {
        let d = dir("dx12");
        fs::write(d.join(SETTING), "dx12").unwrap();
        assert_eq!(choose(&d, true), Choice { vulkan: false, fell_back: false });
        assert!(!d.join(STARTING).exists());
    }

    #[test]
    fn vulkan_keeps_being_used_after_a_good_start() {
        let d = dir("good");
        assert!(choose(&d, true).vulkan);
        assert!(d.join(STARTING).exists(), "그리기 전에 죽으면 알아야 한다");
        started(&d);
        assert_eq!(choose(&d, true), Choice { vulkan: true, fell_back: false });
    }

    #[test]
    fn a_second_window_opened_while_the_first_starts_is_not_a_crash() {
        let d = dir("twice");
        assert!(choose(&d, true).vulkan);
        // 표시를 남긴 프로그램(이 시험)이 아직 살아 있다.
        assert_eq!(choose(&d, true), Choice { vulkan: true, fell_back: false });
        assert!(wanted(&d));
    }

    #[test]
    fn a_start_that_never_drew_goes_back_to_dx12_for_good() {
        let d = dir("crash");
        // 화면을 그리기 전에 죽은 프로그램이 남긴 표시 (그런 번호의 프로세스는 없다).
        fs::write(d.join(STARTING), "4294967295").unwrap();
        assert_eq!(choose(&d, true), Choice { vulkan: false, fell_back: true });
        assert!(!wanted(&d));
        assert_eq!(choose(&d, true), Choice { vulkan: false, fell_back: false });
    }
}
