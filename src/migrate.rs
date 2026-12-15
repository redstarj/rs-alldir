//! egui판(0.17)의 설정 파일을 처음 한 번 읽어 온다.
//!
//! egui판은 설정 하나에 파일 하나(`*-v1.txt`)를 쓴다. 같은 데이터 폴더에
//! `settings.txt`가 없고 이 파일들이 있으면 값을 옮긴다. egui판 파일은
//! 그대로 둔다(되돌아가도 설정이 남는다).

use std::path::{Path, PathBuf};

use crate::settings::Settings;

/// egui판이 한 번이라도 실행된 폴더인지 알 수 있는 파일.
const SIGNS: [&str; 6] = [
    "tabs-v1.txt",
    "window-v1.txt",
    "index-cache-v1.txt",
    "update-check-v1.txt",
    "favorites-v1.txt",
    "language-v1.txt",
];

fn list(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let path = PathBuf::from(line);
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// egui판 설정이 없으면 `None`. 저장한 적 없는 값은 egui판의 기본값이다.
pub fn from_egui(dir: &Path, system_language: &str) -> Option<Settings> {
    if !SIGNS.iter().any(|name| dir.join(name).is_file()) {
        return None;
    }
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    let word = |name: &str| read(name).trim().to_string();

    let mut s = Settings::default();
    s.language = match word("language-v1.txt") {
        code if code.is_empty() => system_language.to_string(),
        code => code,
    };
    if word("theme-v1.txt") == "light" {
        s.theme = "light".into();
    }
    if let Ok(n @ 1..=4) = word("layout-v1.txt").parse() {
        s.panel_count = n;
    }
    match word("preview-v1.txt").as_str() {
        "bottom" => s.preview_side = "bottom".into(),
        "off" => {
            s.preview_side = "off".into();
            s.preview = false;
        }
        _ => {}
    }
    s.show_hidden = word("show-hidden-v1.txt") == "show";
    s.ntfs_index = word("ntfs-index-v1.txt") == "on";
    s.index_on = word("index-on-v1.txt") != "off";
    if let Ok(limit) = word("index-limit-v1.txt").parse() {
        s.index_limit = limit;
    }
    s.conflict = match word("conflict-default-v1.txt").as_str() {
        "1" => "replace".into(),
        "2" => "skip".into(),
        _ => "keep".into(),
    };
    s.tray = word("tray-v1.txt") == "on";
    s.close_to_tray = s.tray;
    s.global_hotkey = match word("hotkey-v1.txt").as_str() {
        "off" => String::new(),
        "ctrl-alt-space" => "Ctrl+Alt+Space".into(),
        "win-alt-f" => "Win+Alt+F".into(),
        _ => "Ctrl+Alt+F".into(),
    };
    // egui판의 전역 단축키는 트레이 상주가 켜져 있을 때만 쓴다.
    if !s.tray {
        s.global_hotkey.clear();
    }
    s.update_check = read("update-check-v1.txt").lines().next().map(str::trim) != Some("off");
    s.favorites = list(&read("favorites-v1.txt"));
    s.shortcuts = read("keys-v1.txt")
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(id, key)| (id.trim().replace('-', "_"), key.trim().to_string()))
        .collect();
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rsg-migrate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in files {
            std::fs::write(dir.join(file), text).unwrap();
        }
        dir
    }

    #[test]
    fn nothing_to_import_without_egui_files() {
        let dir = folder("empty", &[("theme.txt", "preset = light")]);
        assert_eq!(from_egui(&dir, "en"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_choices_are_carried_over() {
        let dir = folder(
            "full",
            &[
                ("language-v1.txt", "ja"),
                ("theme-v1.txt", "light"),
                ("layout-v1.txt", "4"),
                ("preview-v1.txt", "bottom"),
                ("show-hidden-v1.txt", "show"),
                ("index-on-v1.txt", "off"),
                ("index-limit-v1.txt", "600000"),
                ("conflict-default-v1.txt", "2"),
                ("tray-v1.txt", "on"),
                ("hotkey-v1.txt", "win-alt-f"),
                ("update-check-v1.txt", "off\n2026-12-01\n0.17.1\n"),
                ("favorites-v1.txt", "C:\\a b\nD:\\사진\n"),
                ("keys-v1.txt", "new-tab=Ctrl+N\nrename=F3\n"),
            ],
        );
        let s = from_egui(&dir, "en").unwrap();
        assert_eq!((s.language.as_str(), s.theme.as_str(), s.panel_count), ("ja", "light", 4));
        assert_eq!((s.preview_side.as_str(), s.show_hidden, s.index_on), ("bottom", true, false));
        assert_eq!((s.index_limit, s.conflict.as_str(), s.update_check), (600_000, "skip", false));
        assert_eq!((s.tray, s.close_to_tray, s.global_hotkey.as_str()), (true, true, "Win+Alt+F"));
        assert_eq!(s.favorites, [PathBuf::from("C:\\a b"), PathBuf::from("D:\\사진")]);
        assert_eq!(s.shortcuts, [("new_tab".into(), "Ctrl+N".into()), ("rename".into(), "F3".into())]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unsaved_choices_keep_the_egui_defaults() {
        let dir = folder("defaults", &[("window-v1.txt", "1 1 1000 700 0")]);
        let s = from_egui(&dir, "zh").unwrap();
        assert_eq!(s.language, "zh");
        assert!(s.index_on && s.update_check && !s.tray && !s.close_to_tray);
        assert!(s.global_hotkey.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
