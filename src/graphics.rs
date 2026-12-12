//! 화면을 어느 그래픽 방식으로 그릴지 고른다.
//!
//! 기본은 DirectX 12. Vulkan은 메모리를 훨씬 덜 쓰지만 일부 환경(원격 프로그램 등)에서는
//! 시작하다 죽는다. 그래서 켠 뒤 화면을 한 번도 못 그리고 끝났으면 DX12로 되돌린다.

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

pub fn wanted(dir: &Path) -> bool {
    fs::read_to_string(dir.join(SETTING)).is_ok_and(|t| t.trim() == "vulkan")
}

/// 프로그램을 시작할 때 한 번 부른다.
pub fn choose(dir: &Path) -> Choice {
    let marker = dir.join(STARTING);
    let dx12 = |fell_back| Choice { vulkan: false, fell_back };
    if !wanted(dir) {
        let _ = fs::remove_file(marker);
        return dx12(false);
    }
    if marker.exists() {
        let _ = fs::write(dir.join(SETTING), "dx12");
        let _ = fs::remove_file(marker);
        return dx12(true);
    }
    // 표시를 남기지 못하면 죽어도 되돌릴 수 없으니 Vulkan을 쓰지 않는다.
    if fs::write(&marker, "").is_err() {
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
    fn dx12_is_the_default_and_leaves_no_marker() {
        let d = dir("default");
        assert_eq!(choose(&d), Choice { vulkan: false, fell_back: false });
        assert!(!d.join(STARTING).exists());
    }

    #[test]
    fn vulkan_is_used_when_chosen_and_keeps_being_used_after_a_good_start() {
        let d = dir("good");
        fs::write(d.join(SETTING), "vulkan").unwrap();
        assert!(choose(&d).vulkan);
        assert!(d.join(STARTING).exists(), "그리기 전에 죽으면 알아야 한다");
        started(&d);
        assert_eq!(choose(&d), Choice { vulkan: true, fell_back: false });
    }

    #[test]
    fn a_start_that_never_drew_goes_back_to_dx12_for_good() {
        let d = dir("crash");
        fs::write(d.join(SETTING), "vulkan").unwrap();
        choose(&d);
        // 화면을 그리기 전에 프로그램이 죽었다.
        assert_eq!(choose(&d), Choice { vulkan: false, fell_back: true });
        assert!(!wanted(&d));
        assert_eq!(choose(&d), Choice { vulkan: false, fell_back: false });
    }
}
