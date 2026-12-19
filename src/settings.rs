//! 설정 저장/로드. `key=value` 한 줄씩인 텍스트 파일.
//!
//! 저장 위치:
//! - 실행 파일 옆에 `portable.txt`가 있으면 그 옆 `data/settings.txt` (포터블 모드)
//! - 없으면 Windows `%LOCALAPPDATA%\rs-alldir\settings.txt`,
//!   그 외 `~/.config/rs-alldir/settings.txt`
//!
//! 0.17(egui판)과 같은 폴더를 쓰고, 처음에는 그 설정을 읽어 온다([`crate::migrate`]).
//!
//! 목록 값(즐겨찾기 등)은 같은 키를 여러 줄 반복해서 적는다.
//! 모르는 키와 잘못된 값은 무시하고 기본값을 유지한다.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub theme: String,
    pub panel_count: usize,
    pub preview: bool,
    pub preview_side: String,
    pub show_hidden: bool,
    /// 목록의 수정한 날짜·유형·크기 칸.
    pub col_date: bool,
    pub col_type: bool,
    pub col_size: bool,
    /// 날짜·유형·크기 칸의 너비.
    pub col_widths: [u32; 3],
    pub sort: String,
    pub view: String,
    pub ntfs_index: bool,
    pub index_on: bool,
    pub index_limit: usize,
    /// 문서 내용 색인(캐시). 켜면 문서 내용 검색에서 읽은 글을 캐시에 담아
    /// 다음 검색에서 다시 읽지 않는다. 기본은 꺼짐.
    pub content_index: bool,
    pub conflict: String,
    pub trash: bool,
    /// 휴지통으로 보내기 전에도 물을지.
    pub confirm_trash: bool,
    /// 둘 다 남길 때 새 이름 모양: "copy" 또는 "number".
    pub copy_name: String,
    /// "편집"에 쓸 프로그램. 비어 있으면 메모장.
    pub editor_path: String,
    pub tray: bool,
    pub autostart: bool,
    pub update_check: bool,
    pub favorites: Vec<PathBuf>,
    /// 최근 접속한 네트워크 주소(`\\서버[\공유]`), 최근 것이 앞.
    pub recent_unc: Vec<String>,
    pub context_hidden: Vec<String>,
    pub context_order: Vec<String>,
    /// 우클릭 메뉴 구성: 0 기본, 1~3 커스텀. 커스텀은 항목 번호와 구분선("-")을 직접 늘어놓는다.
    pub context_profile: usize,
    pub context_custom: [Vec<String>; 3],
    /// (명령 이름, 단축키 표기) 쌍.
    pub shortcuts: Vec<(String, String)>,
    pub language: String,
    pub close_to_tray: bool,
    pub global_hotkey: String,
    pub compare_preview: bool,
    /// 파일 이름 뒤의 확장명을 보일지.
    pub show_ext: bool,
    /// 한 번 눌러서 열지(끄면 두 번).
    pub single_click: bool,
    /// 목록 맨 위의 ".."(상위 폴더) 줄을 보일지. 끄면 마우스 오조작이 줄고, 위로 가기는 도구줄·단축키로 한다.
    pub show_parent_row: bool,
    /// 처음 열 곳: "pc"(내 PC) 또는 "home"(사용자 폴더).
    pub start_in: String,
    /// 강조 색 `RRGGBB`. 비면 테마 기본.
    pub accent: String,
    /// 글자 크기(px). 11 작게, 12 보통, 13 크게, 15 아주 크게.
    pub font_size: u32,
    /// 동기 탐색: 한 패널이 옮기면 다른 패널도 같은 상대 위치로 따라간다.
    pub sync_nav: bool,
    /// 크기 칸에 폴더 크기도 계산해 보여 준다(비동기·캐시).
    pub folder_size: bool,
    /// 확장자 색상 규칙 `jpg,png=#e5c07b` 목록. 앞 규칙이 이긴다.
    pub ext_colors: Vec<String>,
    /// 저장한 작업공간(tools::workspace_encode 한 줄씩).
    pub workspaces: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            panel_count: 2,
            preview: true,
            preview_side: "right".into(),
            show_hidden: false,
            col_date: true,
            col_type: true,
            col_size: true,
            col_widths: [104, 88, 68],
            sort: "name".into(),
            view: "list".into(),
            ntfs_index: false,
            index_on: true,
            index_limit: 1_500_000,
            content_index: false,
            conflict: "keep".into(),
            trash: true,
            confirm_trash: false,
            copy_name: "copy".into(),
            editor_path: String::new(),
            tray: true,
            autostart: false,
            update_check: true,
            favorites: Vec::new(),
            recent_unc: Vec::new(),
            context_hidden: Vec::new(),
            context_order: Vec::new(),
            context_profile: 0,
            context_custom: Default::default(),
            shortcuts: Vec::new(),
            language: "ko".into(),
            close_to_tray: true,
            global_hotkey: "Ctrl+Alt+Space".into(),
            compare_preview: false,
            show_ext: true,
            single_click: false,
            show_parent_row: true,
            start_in: "pc".into(),
            accent: String::new(),
            font_size: 12,
            sync_nav: false,
            folder_size: false,
            ext_colors: crate::tools::default_ext_colors(),
            workspaces: Vec::new(),
        }
    }
}

/// 설정 파일 경로. 폴더 고르는 규칙(포터블 모드 포함)은
/// [`crate::index_cache::data_dir`]와 같다.
pub fn settings_path() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from));
    // 환경 변수가 없을 때의 최후 수단: 실행 파일 옆 data 폴더.
    let Some(local) = local_base() else {
        return exe_dir
            .unwrap_or_else(|| PathBuf::from("."))
            .join("data")
            .join("settings.txt");
    };
    crate::index_cache::data_dir(exe_dir.as_deref(), local).join("settings.txt")
}

/// `rs-alldir` 폴더를 둘 바탕 자리.
fn local_base() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(local));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(profile).join("AppData").join("Local"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(home).join(".config"));
        }
    }
    None
}

/// 저장된 설정을 읽는다. 파일이 없거나 읽을 수 없으면 기본값.
/// 화면 전체 기본 글자 크기. 설정을 읽거나 바꿀 때 맞춘다.
pub static FONT_SIZE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(12);

pub fn font_px() -> f32 {
    FONT_SIZE.load(std::sync::atomic::Ordering::Relaxed) as f32
}

pub fn load() -> Settings {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => Settings::parse(&text),
        Err(_) => {
            // 파일은 있는데 못 읽었으면(깨진 인코딩 등) 기본값으로 덮어쓰기 전에
            // 백업을 남긴다. 파일이 아예 없는 것은 처음 실행이라 백업할 것이 없다.
            if path.exists() {
                backup_broken(&path);
            }
            let dir = settings_path().parent().map(PathBuf::from).unwrap_or_default();
            crate::migrate::from_egui(&dir, crate::lang::Lang::system().code())
                .map(|s| Settings { autostart: crate::autostart_registered(), ..s })
                .unwrap_or_else(|| Settings {
                language: crate::lang::Lang::system().code().into(),
                ..Settings::default()
            })
        }
    }
}

/// 못 읽은 설정 파일을 `settings.txt.bak`으로 복사해 둔다. 이미 있으면 번호를 붙인다.
fn backup_broken(path: &std::path::Path) {
    for n in 0..100 {
        let name = if n == 0 { "settings.txt.bak".to_string() } else { format!("settings.txt.bak{n}") };
        let dest = path.with_file_name(name);
        if !dest.exists() {
            let _ = std::fs::copy(path, dest);
            return;
        }
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" => Some(true),
        "false" | "0" | "off" | "no" => Some(false),
        _ => None,
    }
}

/// 한 줄 값으로 쓸 수 있게 줄바꿈을 없앤다.
fn one_line(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

/// 보기 방식을 큰 것부터 작은 것까지 늘어놓은 순서. Ctrl+휠이 이 순서로 오간다.
pub const VIEW_LEVELS: [&str; 5] = ["grid_l", "grid", "grid_s", "list", "simple"];

impl Settings {
    /// 아이콘 격자 보기인지.
    pub fn is_grid(&self) -> bool {
        self.view.starts_with("grid")
    }

    /// 격자 한 칸의 (너비, 아이콘 크기, 그림 미리보기 너비, 높이).
    pub fn tile(&self) -> (f32, f32, f32, f32) {
        match self.view.as_str() {
            "grid_s" => (84., 20., 64., 48.),
            "grid_l" => (168., 64., 152., 114.),
            _ => (110., 32., 96., 72.),
        }
    }

    /// Ctrl+휠: 위로 돌리면 더 크게(격자 쪽), 아래로 돌리면 더 작게(목록 쪽).
    pub fn zoom_view(&mut self, bigger: bool) {
        let at = VIEW_LEVELS.iter().position(|v| *v == self.view).unwrap_or(3);
        let next = if bigger { at.saturating_sub(1) } else { (at + 1).min(VIEW_LEVELS.len() - 1) };
        self.view = VIEW_LEVELS[next].into();
    }

    /// 설정을 파일에 쓴다. 실패해도 프로그램은 계속 돈다(다음 저장 때 다시 시도).
    pub fn save(&self) {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        // 쓰는 도중 꺼져도 파일이 깨지지 않게 임시 파일에 쓰고 갈아 끼운다.
        let tmp = path.with_extension(format!("txt.tmp{}", std::process::id()));
        if std::fs::write(&tmp, self.to_text()).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }

    fn to_text(&self) -> String {
        let mut out = String::new();
        let mut line = |key: &str, value: &str| {
            out.push_str(key);
            out.push('=');
            out.push_str(&one_line(value));
            out.push('\n');
        };
        line("theme", &self.theme);
        line("panel_count", &self.panel_count.to_string());
        line("preview", bool_text(self.preview));
        line("preview_side", &self.preview_side);
        line("show_hidden", bool_text(self.show_hidden));
        line("col_date", bool_text(self.col_date));
        line("col_type", bool_text(self.col_type));
        line("col_size", bool_text(self.col_size));
        line("col_widths", &self.col_widths.map(|w| w.to_string()).join(","));
        line("sort", &self.sort);
        line("view", &self.view);
        line("ntfs_index", bool_text(self.ntfs_index));
        line("index_on", bool_text(self.index_on));
        line("index_limit", &self.index_limit.to_string());
        line("content_index", bool_text(self.content_index));
        line("conflict", &self.conflict);
        line("trash", bool_text(self.trash));
        line("confirm_trash", bool_text(self.confirm_trash));
        line("copy_name", &self.copy_name);
        line("editor_path", &self.editor_path);
        line("tray", bool_text(self.tray));
        line("autostart", bool_text(self.autostart));
        line("update_check", bool_text(self.update_check));
        line("language", &self.language);
        line("close_to_tray", bool_text(self.close_to_tray));
        line("global_hotkey", &self.global_hotkey);
        line("compare_preview", bool_text(self.compare_preview));
        line("show_ext", bool_text(self.show_ext));
        line("single_click", bool_text(self.single_click));
        line("show_parent_row", bool_text(self.show_parent_row));
        line("start_in", &self.start_in);
        line("accent", &self.accent);
        line("font_size", &self.font_size.to_string());
        line("sync_nav", bool_text(self.sync_nav));
        line("folder_size", bool_text(self.folder_size));
        for path in &self.favorites {
            line("favorite", &path.to_string_lossy());
        }
        for addr in &self.recent_unc {
            line("recent_unc", addr);
        }
        if self.ext_colors.is_empty() {
            // 규칙을 다 지운 상태도 남긴다(없으면 기본 규칙이 되살아난다).
            line("ext_color", "");
        }
        for rule in &self.ext_colors {
            line("ext_color", rule);
        }
        for ws in &self.workspaces {
            line("workspace", ws);
        }
        for item in &self.context_hidden {
            line("context_hidden", item);
        }
        for item in &self.context_order {
            line("context_order", item);
        }
        line("context_profile", &self.context_profile.to_string());
        for (n, list) in self.context_custom.iter().enumerate() {
            for item in list {
                line(&format!("context_custom{}", n + 1), item);
            }
        }
        for (action, key) in &self.shortcuts {
            // 명령 이름과 단축키는 탭으로 나눈다 (둘 다 '='를 품을 수 있다).
            line("shortcut", &format!("{}\t{}", one_line(action), one_line(key)));
        }
        out
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        // 목록은 파일에 적힌 것이 전부다. 첫 항목이 나오면 기본 목록을 버린다.
        let mut seen_favorites = false;
        let mut seen_recent_unc = false;
        let mut seen_ext_colors = false;
        let mut seen_workspaces = false;
        let mut seen_hidden = false;
        let mut seen_order = false;
        let mut seen_custom = [false; 3];
        let mut seen_shortcuts = false;
        for raw in text.lines() {
            let line = raw.trim_start();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim();
            // 목록 값은 경로 앞뒤 공백이 의미 있을 수 있어 그대로 둔다.
            match key {
                "favorite" => {
                    if !seen_favorites {
                        s.favorites.clear();
                        seen_favorites = true;
                    }
                    if !value.is_empty() {
                        s.favorites.push(PathBuf::from(value));
                    }
                    continue;
                }
                "recent_unc" => {
                    if !seen_recent_unc {
                        s.recent_unc.clear();
                        seen_recent_unc = true;
                    }
                    // UNC 꼴만, 최대 개수까지. 잘못 적힌 줄은 버린다.
                    if s.recent_unc.len() < crate::network::RECENT_MAX && crate::network::parse(value).is_some() {
                        s.recent_unc.push(value.to_string());
                    }
                    continue;
                }
                "ext_color" => {
                    if !seen_ext_colors {
                        s.ext_colors.clear();
                        seen_ext_colors = true;
                    }
                    if let Some(rule) = crate::tools::parse_ext_rule(value) {
                        s.ext_colors.push(rule);
                    }
                    continue;
                }
                "workspace" => {
                    if !seen_workspaces {
                        s.workspaces.clear();
                        seen_workspaces = true;
                    }
                    if crate::tools::workspace_decode(value).is_some() {
                        s.workspaces.push(value.to_string());
                    }
                    continue;
                }
                "context_hidden" => {
                    if !seen_hidden {
                        s.context_hidden.clear();
                        seen_hidden = true;
                    }
                    if !value.is_empty() {
                        s.context_hidden.push(value.to_string());
                    }
                    continue;
                }
                "context_profile" => {
                    if let Ok(n) = value.trim().parse::<usize>() {
                        s.context_profile = n.min(4);
                    }
                    continue;
                }
                "context_custom1" | "context_custom2" | "context_custom3" => {
                    let n = usize::from(key.as_bytes()[14] - b'1');
                    if !seen_custom[n] {
                        s.context_custom[n].clear();
                        seen_custom[n] = true;
                    }
                    if !value.is_empty() {
                        s.context_custom[n].push(value.to_string());
                    }
                    continue;
                }
                "context_order" => {
                    if !seen_order {
                        s.context_order.clear();
                        seen_order = true;
                    }
                    if !value.is_empty() {
                        s.context_order.push(value.to_string());
                    }
                    continue;
                }
                "shortcut" => {
                    if !seen_shortcuts {
                        s.shortcuts.clear();
                        seen_shortcuts = true;
                    }
                    if let Some((action, keys)) = value.split_once('\t') {
                        if !action.is_empty() {
                            s.shortcuts.push((action.to_string(), keys.to_string()));
                        }
                    }
                    continue;
                }
                _ => {}
            }
            let value = value.trim();
            match key {
                "theme" if !value.is_empty() => s.theme = value.into(),
                "panel_count" => {
                    if let Ok(n) = value.parse::<usize>() {
                        s.panel_count = n.clamp(1, 8);
                    }
                }
                "preview" => set_bool(&mut s.preview, value),
                "preview_side" if !value.is_empty() => s.preview_side = value.into(),
                "show_hidden" => set_bool(&mut s.show_hidden, value),
                "col_date" => set_bool(&mut s.col_date, value),
                "col_type" => set_bool(&mut s.col_type, value),
                "col_size" => set_bool(&mut s.col_size, value),
                "col_widths" => {
                    for (slot, part) in s.col_widths.iter_mut().zip(value.split(',')) {
                        if let Ok(w) = part.trim().parse::<u32>() {
                            *slot = w.clamp(40, 400);
                        }
                    }
                }
                "sort" if !value.is_empty() => s.sort = value.into(),
                "view" if !value.is_empty() => s.view = value.into(),
                "ntfs_index" => set_bool(&mut s.ntfs_index, value),
                "index_on" => set_bool(&mut s.index_on, value),
                "index_limit" => {
                    if let Ok(n) = value.parse::<usize>() {
                        // 설정창에서 고를 수 있는 범위 안으로 묶는다.
                        s.index_limit = n.clamp(10_000, 3_000_000);
                    }
                }
                "content_index" => set_bool(&mut s.content_index, value),
                "conflict" if !value.is_empty() => s.conflict = value.into(),
                "trash" => set_bool(&mut s.trash, value),
                "confirm_trash" => set_bool(&mut s.confirm_trash, value),
                "copy_name" if !value.is_empty() => s.copy_name = value.into(),
                "editor_path" => s.editor_path = value.into(),
                "tray" => set_bool(&mut s.tray, value),
                "autostart" => set_bool(&mut s.autostart, value),
                "update_check" => set_bool(&mut s.update_check, value),
                "language" if !value.is_empty() => s.language = value.into(),
                "close_to_tray" => set_bool(&mut s.close_to_tray, value),
                "global_hotkey" => s.global_hotkey = value.into(),
                "compare_preview" => set_bool(&mut s.compare_preview, value),
                "show_ext" => set_bool(&mut s.show_ext, value),
                "single_click" => set_bool(&mut s.single_click, value),
                "show_parent_row" => set_bool(&mut s.show_parent_row, value),
                "font_size" => {
                    if let Ok(n) = value.trim().parse::<u32>() {
                        s.font_size = n.clamp(10, 20);
                    }
                }
                "start_in" if matches!(value, "pc" | "home" | "last") => s.start_in = value.into(),
                "accent" if value.is_empty() || crate::theme::parse_hex(value).is_some() => s.accent = value.into(),
                "sync_nav" => set_bool(&mut s.sync_nav, value),
                "folder_size" => set_bool(&mut s.folder_size, value),
                _ => {}
            }
        }
        s
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn set_bool(slot: &mut bool, value: &str) {
    if let Some(parsed) = parse_bool(value) {
        *slot = parsed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let original = Settings {
            theme: "light".into(),
            panel_count: 3,
            preview: false,
            preview_side: "bottom".into(),
            show_hidden: true,
            col_date: false,
            col_type: false,
            col_size: false,
            col_widths: [120, 90, 70],
            sort: "modified".into(),
            view: "grid".into(),
            ntfs_index: false,
            index_on: false,
            index_limit: 500_000,
            content_index: true,
            conflict: "skip".into(),
            trash: false,
            confirm_trash: true,
            copy_name: "number".into(),
            editor_path: r"C:\my editor\main.py".into(),
            tray: false,
            autostart: true,
            update_check: false,
            favorites: vec![PathBuf::from(r"C:\Users\a b\문서"), PathBuf::from(r"D:\자료")],
            recent_unc: vec![r"\\nas\docs".into(), r"\\192.168.0.2".into()],
            context_hidden: vec!["open".into(), "zip".into()],
            context_order: vec!["zip".into(), "open".into()],
            context_profile: 2,
            context_custom: [vec![], vec!["open".into(), "-".into(), "shell_verb_print".into()], vec![]],
            shortcuts: vec![("settings".into(), "Ctrl+,".into()), ("search".into(), "Ctrl+Shift+F".into())],
            language: "ja".into(),
            close_to_tray: false,
            global_hotkey: "Ctrl+Alt+F".into(),
            compare_preview: true,
            show_ext: false,
            single_click: true,
            show_parent_row: false,
            start_in: "home".into(),
            accent: "1f6fcb".into(),
            font_size: 14,
            sync_nav: true,
            folder_size: true,
            ext_colors: vec!["jpg,png=#e5c07b".into()],
            workspaces: vec![crate::tools::workspace_encode(&crate::tools::Workspace {
                name: "작업".into(),
                panels: vec![(0, vec![PathBuf::from(r"C:\a")])],
            })],
        };
        assert_eq!(Settings::parse(&original.to_text()), original);
    }

    #[test]
    fn index_limit_is_clamped() {
        assert_eq!(Settings::parse("index_limit=999999999\n").index_limit, 3_000_000);
        assert_eq!(Settings::parse("index_limit=1\n").index_limit, 10_000);
        assert_eq!(Settings::parse("index_limit=600000\n").index_limit, 600_000);
    }

    #[test]
    fn missing_and_broken_values_fall_back_to_defaults() {
        assert_eq!(Settings::parse(""), Settings::default());
        let parsed = Settings::parse("# 주석\ntheme=\npanel_count=엉뚱\npreview=maybe\n모르는키=값\n깨진줄\n");
        assert_eq!(parsed, Settings::default());
        let parsed = Settings::parse("panel_count=99\nshow_hidden=on\ntray=0\n");
        assert_eq!(parsed.panel_count, 8);
        assert!(parsed.show_hidden);
        assert!(!parsed.tray);
    }
}
