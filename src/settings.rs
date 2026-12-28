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

/// 패널은 최대 4개까지만 연다. 설정·메뉴·단축키가 모두 이 값을 따른다.
pub const MAX_PANELS: usize = 4;
/// 이름·날짜·유형·크기 칸의 기본 너비와 최소·최대 너비.
/// 날짜 최소값은 "2026-12-28 08:31"이 겹치지 않는 폭이다.
pub const DEFAULT_COL_WIDTHS: [u32; 8] = [160, 112, 72, 64, 112, 180, 64, 120];
pub const MIN_COL_WIDTHS: [u32; 8] = [90, 112, 64, 56, 112, 80, 48, 64];
pub const MAX_COL_WIDTHS: [u32; 8] = [600, 400, 400, 400, 400, 600, 200, 400];

/// 최근 폴더 목록에 남길 최대 개수.
pub const RECENT_DIRS_MAX: usize = 15;

/// 최근 폴더에 넣는다: 맨 앞으로, 같은 경로(대소문자 무시)는 하나로, 최대 [`RECENT_DIRS_MAX`]개.
pub fn push_recent_dir(list: &mut Vec<PathBuf>, path: &std::path::Path) {
    let text = path.to_string_lossy();
    list.retain(|old| !old.to_string_lossy().eq_ignore_ascii_case(&text));
    list.insert(0, path.to_path_buf());
    list.truncate(RECENT_DIRS_MAX);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub theme: String,
    pub panel_count: usize,
    /// 패널 배치: "grid"(격자) / "row"(가로 나열) / "column"(세로 나열).
    pub panel_layout: String,
    /// 열 너비 비율(permille, 합 1000). 비어 있으면 같은 너비.
    pub panel_col_weights: Vec<u32>,
    /// 행 높이 비율(permille, 합 1000). 비어 있으면 같은 높이.
    pub panel_row_weights: Vec<u32>,
    pub preview: bool,
    pub preview_side: String,
    pub show_hidden: bool,
    /// 목록의 수정한 날짜·유형·크기 칸.
    pub col_date: bool,
    pub col_type: bool,
    pub col_size: bool,
    pub col_created: bool,
    pub col_link: bool,
    pub col_attrs: bool,
    pub col_tags: bool,
    /// 이름·날짜·유형·크기·만든 날짜·링크 대상·속성·태그 칸의 너비. 패널마다 따로다.
    pub col_widths: [[u32; 8]; MAX_PANELS],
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
    /// 즐겨찾기 순서: "manual" 직접, "frequent" 자주 쓰는 순, "recent" 최근 쓴 순.
    pub fav_sort: String,
    /// 즐겨찾기 사용 기록 "횟수\t마지막(초)\t경로".
    pub fav_use: Vec<String>,
    /// 최근 접속한 네트워크 주소(`\\서버[\공유]`), 최근 것이 앞.
    pub recent_unc: Vec<String>,
    /// 최근 연 로컬 폴더, 최근 것이 앞. 최대 [`RECENT_DIRS_MAX`]개.
    pub recent_dirs: Vec<PathBuf>,
    pub context_hidden: Vec<String>,
    pub context_order: Vec<String>,
    /// 우클릭 메뉴 구성: 0 기본, 1~3 커스텀, 4 추천. 커스텀은 항목 번호와 구분선("-"),
    /// 하위메뉴 그룹 토큰("group:이름"~"endgroup", context_groups.rs)을 직접 늘어놓는다.
    pub context_profile: usize,
    pub context_custom: [Vec<String>; 3],
    /// (명령 이름, 단축키 표기) 쌍.
    pub shortcuts: Vec<(String, String)>,
    pub language: String,
    pub close_to_tray: bool,
    pub global_hotkey: String,
    pub compare_preview: bool,
    pub media_autoplay: bool,
    /// 0~100.
    pub media_volume: u32,
    pub media_muted: bool,
    pub media_subtitles: bool,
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
    /// 폴더마다 보기 방식·정렬을 기억한다.
    pub remember_folder_view: bool,
    /// 병렬처리: 압축 풀기·문서 내용 검색을 여러 코어에 나눠 돌린다. 기본 꺼짐.
    pub parallel: bool,
    /// 중복·그림 검사 캐시: 경로·크기·수정시각이 같으면 해시·그림 지문을 다시 쓰지 않는다.
    pub scan_cache: bool,
    /// 메모리 진단 로그(개발용). 켜면 메모리 반환 때마다 설정 폴더에 전후 사용량을 남긴다.
    pub mem_log: bool,
    /// 폴더별 보기: "경로\t보기\t정렬" 한 줄씩, 최근 것이 앞, 최대 200개.
    pub folder_views: Vec<String>,
    /// 확장자 색상 규칙 `jpg,png=#e5c07b` 목록. 앞 규칙이 이긴다.
    pub ext_colors: Vec<String>,
    /// 저장한 작업공간(tools::workspace_encode 한 줄씩).
    pub workspaces: Vec<String>,
    /// 첫 실행 안내를 봤는지. 기존 설정 파일이 있으면 본 것으로 읽는다.
    pub welcome_seen: bool,
    /// 우클릭 메뉴 사용자 명령(스크립트 자동화). 이름과 명령 글 쌍.
    pub user_commands: Vec<crate::user_commands::UserCommand>,
    /// 담기 바구니. 재시작 뒤에도 남고, 실행 전에 사라진 항목을 확인한다.
    pub basket: Vec<crate::basket::BasketItem>,
    /// 명령 팔레트 최근 실행 동작 id. 최대 12개.
    pub recent_commands: Vec<String>,
    /// 경로 기준 라벨·태그 기록. 파일에 쓰지 않으므로 복사본에는 따라가지 않는다.
    pub tag_records: Vec<crate::classify::TagRecord>,
    pub saved_searches: Vec<crate::classify::SavedSearch>,
}

impl Settings {
    pub fn folder_view(&self, path: &str) -> Option<(String, String)> {
        self.folder_views.iter().find_map(|line| {
            let mut it = line.split('\t');
            let (p, v, so) = (it.next()?, it.next()?, it.next()?);
            (p == path).then(|| (v.to_string(), so.to_string()))
        })
    }
    /// 즐겨찾기를 설정한 순서로. 자주/최근은 사용 기록 기준, 기록 없으면 뒤로.
    pub fn sorted_favorites(&self) -> Vec<PathBuf> {
        let mut list = self.favorites.clone();
        if self.fav_sort == "frequent" || self.fav_sort == "recent" {
            let stat = |p: &PathBuf| {
                self.fav_use.iter().find_map(|line| {
                    let mut it = line.splitn(3, '\t');
                    let (count, last, path) = (it.next()?, it.next()?, it.next()?);
                    (path == p.to_string_lossy()).then(|| (count.parse::<u64>().unwrap_or(0), last.parse::<u64>().unwrap_or(0)))
                }).unwrap_or((0, 0))
            };
            let frequent = self.fav_sort == "frequent";
            list.sort_by_key(|p| { let (c, l) = stat(p); std::cmp::Reverse(if frequent { (c, l) } else { (l, c) }) });
        }
        list
    }
    pub fn record_fav_use(&mut self, path: &std::path::Path) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let key = path.to_string_lossy().into_owned();
        let mut count = 1u64;
        self.fav_use.retain(|line| {
            let mut it = line.splitn(3, '\t');
            let (c, _, p) = (it.next().unwrap_or(""), it.next(), it.next().unwrap_or(""));
            if p == key { count = c.parse::<u64>().unwrap_or(0) + 1; false } else { true }
        });
        self.fav_use.push(format!("{count}\t{now}\t{key}"));
    }
    pub fn remember_folder(&mut self, path: &str, view: &str, sort: &str) {
        if path.is_empty() || path.contains('\t') { return; }
        self.folder_views.retain(|line| line.split('\t').next() != Some(path));
        self.folder_views.insert(0, format!("{path}\t{view}\t{sort}"));
        self.folder_views.truncate(200);
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            panel_count: 2,
            panel_layout: "grid".into(),
            panel_col_weights: Vec::new(),
            panel_row_weights: Vec::new(),
            preview: true,
            preview_side: "right".into(),
            show_hidden: false,
            col_date: true,
            col_type: true,
            col_size: true,
            col_created: false,
            col_link: false,
            col_attrs: false,
            col_tags: true,
            col_widths: [DEFAULT_COL_WIDTHS; MAX_PANELS],
            sort: "name".into(),
            view: "list".into(),
            ntfs_index: false,
            index_on: true,
            index_limit: 1_500_000,
            content_index: false,
            conflict: "ask".into(),
            trash: true,
            confirm_trash: false,
            copy_name: "copy".into(),
            editor_path: String::new(),
            tray: true,
            autostart: false,
            update_check: true,
            favorites: Vec::new(),
            fav_sort: "manual".into(),
            fav_use: Vec::new(),
            recent_unc: Vec::new(),
            recent_dirs: Vec::new(),
            context_hidden: Vec::new(),
            context_order: Vec::new(),
            context_profile: 0,
            context_custom: Default::default(),
            shortcuts: Vec::new(),
            language: "ko".into(),
            close_to_tray: true,
            global_hotkey: "Ctrl+Alt+Space".into(),
            compare_preview: false,
            media_autoplay: false,
            media_volume: 70,
            media_muted: false,
            media_subtitles: true,
            show_ext: true,
            single_click: false,
            show_parent_row: true,
            start_in: "pc".into(),
            accent: String::new(),
            font_size: 12,
            sync_nav: false,
            folder_size: false,
            remember_folder_view: true,
            parallel: false,
            scan_cache: true,
            mem_log: false,
            folder_views: Vec::new(),
            ext_colors: crate::tools::default_ext_colors(),
            workspaces: Vec::new(),
            welcome_seen: false,
            user_commands: Vec::new(),
            basket: Vec::new(),
            recent_commands: Vec::new(),
            tag_records: Vec::new(),
            saved_searches: Vec::new(),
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
                .map(|s| Settings { autostart: crate::autostart_registered(), welcome_seen: true, ..s })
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

/// 패널 하나의 격자 자리. `row_span`이 2면 두 행을 차지한다(3개 격자의 왼쪽 패널).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelCell {
    pub col: usize,
    pub row: usize,
    pub row_span: usize,
}

/// 배치 이름이 아는 값인지. 모르는 값은 격자로 본다.
pub fn panel_layout_of(layout: &str) -> &'static str {
    match layout {
        "row" => "row",
        "column" => "column",
        _ => "grid",
    }
}

/// 패널 수와 배치에 따른 열 수.
/// 격자: 1개 1열, 2~4개 2열.
pub fn layout_columns(layout: &str, count: usize) -> usize {
    let count = count.clamp(1, MAX_PANELS);
    match panel_layout_of(layout) {
        "row" => count,
        "column" => 1,
        _ => match count {
            1 => 1,
            _ => 2,
        },
    }
}

/// 패널 수와 배치에 따른 행 수.
pub fn layout_rows(layout: &str, count: usize) -> usize {
    let count = count.clamp(1, MAX_PANELS);
    match panel_layout_of(layout) {
        "row" => 1,
        "column" => count,
        _ => count.div_ceil(layout_columns(layout, count)).max(1),
    }
}

/// 패널 번호 순서대로 각 패널의 자리.
/// 격자 3개는 왼쪽 큰 패널 1개 + 오른쪽 위아래 2개, 4개는 2x2(1 2 / 3 4)로
/// 왼쪽 위부터 채운다.
pub fn layout_cells(layout: &str, count: usize) -> Vec<PanelCell> {
    let count = count.clamp(1, MAX_PANELS);
    if panel_layout_of(layout) == "grid" && count == 3 {
        return vec![
            PanelCell { col: 0, row: 0, row_span: 2 },
            PanelCell { col: 1, row: 0, row_span: 1 },
            PanelCell { col: 1, row: 1, row_span: 1 },
        ];
    }
    let cols = layout_columns(layout, count);
    (0..count)
        .map(|i| PanelCell { col: i % cols, row: i / cols, row_span: 1 })
        .collect()
}

/// 비율(permille)의 최소값. 이보다 작아지면 패널이 사실상 사라진다.
pub const MIN_PANEL_WEIGHT: u32 = 80;

/// 저장된 비율을 `n`개에 맞게 다듬는다: 모자란 칸은 같은 비율로 채우고,
/// 합은 1000, 각 칸은 [`MIN_PANEL_WEIGHT`] 이상이 된다.
pub fn normalize_weights(weights: &[u32], n: usize) -> Vec<u32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1000];
    }
    let equal = 1000 / n as u32;
    let raw: Vec<u32> = (0..n)
        .map(|i| weights.get(i).copied().filter(|w| *w > 0).unwrap_or(equal))
        .collect();
    let total: u32 = raw.iter().sum();
    let mut out: Vec<u32> = raw.iter().map(|w| (w * 1000 / total.max(1)).max(MIN_PANEL_WEIGHT)).collect();
    // 최소값을 올린 만큼, 가장 큰 칸부터 덜어 합을 1000으로 맞춘다.
    loop {
        let sum: u32 = out.iter().sum();
        if sum == 1000 {
            break;
        }
        if sum < 1000 {
            let at = out.iter().enumerate().max_by_key(|(_, w)| **w).map(|(i, _)| i).unwrap_or(0);
            out[at] += 1000 - sum;
        } else {
            let excess = sum - 1000;
            let Some(at) = out
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > MIN_PANEL_WEIGHT)
                .max_by_key(|(_, w)| **w)
                .map(|(i, _)| i)
            else {
                break;
            };
            let take = excess.min(out[at] - MIN_PANEL_WEIGHT);
            out[at] -= take;
        }
    }
    out
}

/// 경계(`boundary`와 `boundary + 1` 사이)를 `delta` permille만큼 옮긴 비율.
/// 양쪽 모두 최소 비율 아래로 내려가지 않는다.
pub fn adjust_weights(weights: &[u32], boundary: usize, delta: i32) -> Vec<u32> {
    let mut out = normalize_weights(weights, weights.len());
    if boundary + 1 >= out.len() {
        return out;
    }
    let room_right = out[boundary + 1].saturating_sub(MIN_PANEL_WEIGHT) as i32;
    let room_left = out[boundary].saturating_sub(MIN_PANEL_WEIGHT) as i32;
    let moved = delta.clamp(-room_left, room_right);
    out[boundary] = (out[boundary] as i32 + moved) as u32;
    out[boundary + 1] = (out[boundary + 1] as i32 - moved) as u32;
    out
}

/// 전체 길이에서 경계 간격(`gap`씩)을 뺀 나머지를 비율대로 나눈다.
pub fn split_sizes(total: f32, weights: &[u32], gap: f32) -> Vec<f32> {
    if weights.is_empty() {
        return Vec::new();
    }
    let room = (total - gap * (weights.len() - 1) as f32).max(0.);
    weights.iter().map(|w| room * *w as f32 / 1000.).collect()
}

fn parse_weights(value: &str) -> Vec<u32> {
    value
        .split(',')
        .filter_map(|part| part.trim().parse::<u32>().ok())
        .map(|w| w.clamp(1, 1000))
        .take(8)
        .collect()
}

fn weights_text(weights: &[u32]) -> String {
    weights.iter().map(|w| w.to_string()).collect::<Vec<_>>().join(",")
}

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
        line("panel_layout", &self.panel_layout);
        line("panel_col_weights", &weights_text(&self.panel_col_weights));
        line("panel_row_weights", &weights_text(&self.panel_row_weights));
        line("preview", bool_text(self.preview));
        line("preview_side", &self.preview_side);
        line("show_hidden", bool_text(self.show_hidden));
        line("col_date", bool_text(self.col_date));
        line("col_type", bool_text(self.col_type));
        line("col_size", bool_text(self.col_size));
        line("col_created", bool_text(self.col_created));
        line("col_link", bool_text(self.col_link));
        line("col_attrs", bool_text(self.col_attrs));
        line("col_tags", bool_text(self.col_tags));
        // 첫 패널은 예전 이름 그대로 적는다. 2번부터는 col_widths2, col_widths3…
        for (i, widths) in self.col_widths.iter().enumerate() {
            let key = if i == 0 { "col_widths".to_string() } else { format!("col_widths{}", i + 1) };
            line(&key, &widths.map(|w| w.to_string()).join(","));
        }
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
        line("media_autoplay", bool_text(self.media_autoplay));
        line("media_volume", &self.media_volume.min(100).to_string());
        line("media_muted", bool_text(self.media_muted));
        line("media_subtitles", bool_text(self.media_subtitles));
        line("show_ext", bool_text(self.show_ext));
        line("single_click", bool_text(self.single_click));
        line("show_parent_row", bool_text(self.show_parent_row));
        line("start_in", &self.start_in);
        line("accent", &self.accent);
        line("font_size", &self.font_size.to_string());
        line("sync_nav", bool_text(self.sync_nav));
        line("folder_size", bool_text(self.folder_size));
        line("remember_folder_view", bool_text(self.remember_folder_view));
        line("parallel", bool_text(self.parallel));
        line("scan_cache", bool_text(self.scan_cache));
        line("mem_log", bool_text(self.mem_log));
        line("welcome_seen", bool_text(self.welcome_seen));
        for item in &self.folder_views { line("folder_view", item); }
        line("fav_sort", &self.fav_sort);
        for path in &self.favorites {
            line("favorite", &path.to_string_lossy());
        }
        for item in &self.fav_use { line("fav_use", item); }
        for addr in &self.recent_unc {
            line("recent_unc", addr);
        }
        for path in &self.recent_dirs {
            line("recent_dir", &path.to_string_lossy());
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
        for command in &self.user_commands {
            line("user_command", &command.encode());
        }
        for item in &self.basket {
            line("basket", &item.encode());
        }
        for id in &self.recent_commands {
            line("recent_command", id);
        }
        for record in &self.tag_records {
            line("tag_record", &record.encode());
        }
        for saved in &self.saved_searches {
            line("saved_search", &saved.encode());
        }
        for (action, key) in &self.shortcuts {
            // 명령 이름과 단축키는 탭으로 나눈다 (둘 다 '='를 품을 수 있다).
            line("shortcut", &format!("{}\t{}", one_line(action), one_line(key)));
        }
        out
    }

    fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        // 안내가 생기기 전부터 쓰던 설정 파일이면 이미 익숙한 사용자로 본다.
        // welcome_seen 줄이 있으면 아래에서 그 값을 따른다.
        s.welcome_seen = !text.trim().is_empty();
        // 목록은 파일에 적힌 것이 전부다. 첫 항목이 나오면 기본 목록을 버린다.
        let mut seen_favorites = false;
        let mut seen_recent_unc = false;
        let mut seen_recent_dirs = false;
        let mut seen_ext_colors = false;
        let mut seen_workspaces = false;
        let mut seen_hidden = false;
        let mut seen_order = false;
        let mut seen_custom = [false; 3];
        let mut seen_shortcuts = false;
        let mut seen_folder_views = false;
        let mut seen_user_commands = false;
        let mut seen_basket = false;
        let mut seen_recent_commands = false;
        let mut seen_tag_records = false;
        let mut seen_saved_searches = false;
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
                "fav_sort" => { s.fav_sort = value.trim().to_string(); continue; }
                "fav_use" => { if value.contains('\t') { s.fav_use.push(value.to_string()); } continue; }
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
                "recent_dir" => {
                    if !seen_recent_dirs {
                        s.recent_dirs.clear();
                        seen_recent_dirs = true;
                    }
                    if s.recent_dirs.len() < RECENT_DIRS_MAX && !value.is_empty() {
                        s.recent_dirs.push(PathBuf::from(value));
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
                "user_command" => {
                    if !seen_user_commands {
                        s.user_commands.clear();
                        seen_user_commands = true;
                    }
                    if s.user_commands.len() < 64 {
                        if let Some(command) = crate::user_commands::UserCommand::decode(value) {
                            s.user_commands.push(command);
                        }
                    }
                    continue;
                }
                "basket" => {
                    if !seen_basket {
                        s.basket.clear();
                        seen_basket = true;
                    }
                    if s.basket.len() < 2000 {
                        if let Some(item) = crate::basket::BasketItem::decode(value) {
                            crate::basket::add_items(&mut s.basket, [item]);
                        }
                    }
                    continue;
                }
                "recent_command" => {
                    if !seen_recent_commands {
                        s.recent_commands.clear();
                        seen_recent_commands = true;
                    }
                    if s.recent_commands.len() < 12 && !value.trim().is_empty() {
                        s.recent_commands.push(value.trim().to_string());
                    }
                    continue;
                }
                "tag_record" => {
                    if !seen_tag_records {
                        s.tag_records.clear();
                        seen_tag_records = true;
                    }
                    if s.tag_records.len() < crate::classify::MAX_TAG_RECORDS {
                        if let Some(record) = crate::classify::TagRecord::decode(value) {
                            if !record.is_empty() {
                                s.tag_records.push(record);
                            }
                        }
                    }
                    continue;
                }
                "saved_search" => {
                    if !seen_saved_searches {
                        s.saved_searches.clear();
                        seen_saved_searches = true;
                    }
                    if s.saved_searches.len() < crate::classify::MAX_SAVED_SEARCHES {
                        if let Some(saved) = crate::classify::SavedSearch::decode(value) {
                            s.saved_searches.push(saved);
                        }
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
                        // 예전 설정의 5~8개도 4개로 줄여 읽는다.
                        s.panel_count = n.clamp(1, MAX_PANELS);
                    }
                }
                "panel_layout" if matches!(value, "grid" | "row" | "column") => s.panel_layout = value.into(),
                "panel_col_weights" => s.panel_col_weights = parse_weights(value),
                "panel_row_weights" => s.panel_row_weights = parse_weights(value),
                "preview" => set_bool(&mut s.preview, value),
                "preview_side" if !value.is_empty() => s.preview_side = value.into(),
                "show_hidden" => set_bool(&mut s.show_hidden, value),
                "col_date" => set_bool(&mut s.col_date, value),
                "col_type" => set_bool(&mut s.col_type, value),
                "col_size" => set_bool(&mut s.col_size, value),
                "col_created" => set_bool(&mut s.col_created, value),
                "col_link" => set_bool(&mut s.col_link, value),
                "col_attrs" => set_bool(&mut s.col_attrs, value),
                "col_tags" => set_bool(&mut s.col_tags, value),
                // 예전 파일에는 col_widths 한 줄뿐이라 모든 패널에 적용하고, 뒤의 번호 붙은 줄이 덮는다.
                "col_widths" => {
                    let mut widths = s.col_widths[0];
                    set_widths(&mut widths, value);
                    s.col_widths = [widths; MAX_PANELS];
                }
                "col_widths2" => set_widths(&mut s.col_widths[1], value),
                "col_widths3" => set_widths(&mut s.col_widths[2], value),
                "col_widths4" => set_widths(&mut s.col_widths[3], value),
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
                "media_autoplay" => set_bool(&mut s.media_autoplay, value),
                "media_volume" => {
                    if let Ok(n) = value.parse::<u32>() {
                        s.media_volume = n.min(100);
                    }
                }
                "media_muted" => set_bool(&mut s.media_muted, value),
                "media_subtitles" => set_bool(&mut s.media_subtitles, value),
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
                "remember_folder_view" => set_bool(&mut s.remember_folder_view, value),
                "parallel" => set_bool(&mut s.parallel, value),
                "scan_cache" => set_bool(&mut s.scan_cache, value),
                "mem_log" => set_bool(&mut s.mem_log, value),
                "welcome_seen" => set_bool(&mut s.welcome_seen, value),
                "folder_view" => {
                    if !seen_folder_views { s.folder_views.clear(); seen_folder_views = true; }
                    if s.folder_views.len() < 200 && value.matches('\t').count() >= 2 { s.folder_views.push(value.to_string()); }
                }
                _ => {}
            }
        }
        s
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// "이름,날짜,유형,크기" 너비를 읽는다. 예전 "날짜,유형,크기" 세 값도 받아
/// 이름 칸은 기본값으로 둔다. 읽지 못한 칸은 그대로 둔다.
fn set_widths(slots: &mut [u32; 8], value: &str) {
    let parts: Vec<&str> = value.split(',').collect();
    let offset = if parts.len() == 3 { 1 } else { 0 };
    for (i, part) in parts.into_iter().enumerate() {
        let Some(slot) = slots.get_mut(i + offset) else { break };
        if let Ok(w) = part.trim().parse::<u32>() {
            *slot = w.clamp(MIN_COL_WIDTHS[i + offset], MAX_COL_WIDTHS[i + offset]);
        }
    }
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
    fn column_widths_are_kept_per_panel_and_an_old_line_covers_all() {
        // 예전 파일은 한 줄뿐이라 모든 패널이 그 값으로 시작한다.
        // 예전 세 값은 날짜·유형·크기로 읽고 이름 칸은 기본값으로 채운다.
        let old = Settings::parse("col_widths=120,90,70\n");
        assert_eq!(old.col_widths, [[160, 120, 90, 70, 112, 180, 64, 120]; MAX_PANELS]);
        let new = Settings::parse("col_widths=120,90,70\ncol_widths2=260,200,50,9999\n");
        assert_eq!(new.col_widths[0], [160, 120, 90, 70, 112, 180, 64, 120]);
        assert_eq!(new.col_widths[1], [260, 200, 64, 400, 112, 180, 64, 120]);
        assert_eq!(new.col_widths[2], [160, 120, 90, 70, 112, 180, 64, 120]);
        // 너무 좁게 저장된 날짜 칸도 글자가 겹치지 않는 최소값으로 올린다.
        assert_eq!(Settings::parse("col_widths=40,40,40,40\n").col_widths[0], [90, 112, 64, 56, 112, 180, 64, 120]);
    }

    #[test]
    fn recent_dirs_move_to_front_without_duplicates() {
        let mut list = vec![];
        for p in [r"C:\a", r"C:\b", r"c:\A"] {
            push_recent_dir(&mut list, std::path::Path::new(p));
        }
        assert_eq!(list, [PathBuf::from(r"c:\A"), PathBuf::from(r"C:\b")]);
        for n in 0..30 {
            push_recent_dir(&mut list, std::path::Path::new(&format!(r"D:\{n}")));
        }
        assert_eq!(list.len(), RECENT_DIRS_MAX);
    }

    #[test]
    fn favorites_sort_by_use() {
        let mut s = Settings { favorites: vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")], ..Default::default() };
        s.fav_use = vec!["1\t100\ta".into(), "5\t50\tb".into(), "2\t200\tc".into()];
        assert_eq!(s.sorted_favorites(), s.favorites);
        s.fav_sort = "frequent".into();
        assert_eq!(s.sorted_favorites(), vec![PathBuf::from("b"), PathBuf::from("c"), PathBuf::from("a")]);
        s.fav_sort = "recent".into();
        assert_eq!(s.sorted_favorites(), vec![PathBuf::from("c"), PathBuf::from("a"), PathBuf::from("b")]);
        s.record_fav_use(std::path::Path::new("a"));
        assert_eq!(s.sorted_favorites()[0], PathBuf::from("a"));
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let original = Settings {
            theme: "light".into(),
            panel_count: 3,
            panel_layout: "column".into(),
            panel_col_weights: vec![620, 380],
            panel_row_weights: vec![300, 700],
            preview: false,
            preview_side: "bottom".into(),
            show_hidden: true,
            col_date: false,
            col_type: false,
            col_size: false,
            col_created: true,
            col_link: true,
            col_attrs: true,
            col_tags: false,
            col_widths: [[180, 120, 90, 70, 112, 180, 64, 120], [190, 130, 100, 80, 112, 180, 64, 120], [160, 112, 72, 64, 112, 180, 64, 120], [200, 140, 64, 56, 112, 180, 64, 120]],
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
            fav_sort: "frequent".into(),
            fav_use: vec!["3\t1700000000\tD:\\자료".into()],
            recent_unc: vec![r"\\nas\docs".into(), r"\\192.168.0.2".into()],
            recent_dirs: vec![PathBuf::from(r"C:\작업\보고서"), PathBuf::from(r"D:\사진")],
            context_hidden: vec!["open".into(), "zip".into()],
            context_order: vec!["zip".into(), "open".into()],
            context_profile: 2,
            context_custom: [vec![], vec!["open".into(), "-".into(), "group:내 도구".into(), "shell_verb_print".into(), "endgroup".into()], vec![]],
            shortcuts: vec![("settings".into(), "Ctrl+,".into()), ("search".into(), "Ctrl+Shift+F".into())],
            language: "ja".into(),
            close_to_tray: false,
            global_hotkey: "Ctrl+Alt+F".into(),
            compare_preview: true,
            media_autoplay: true,
            media_volume: 35,
            media_muted: true,
            media_subtitles: false,
            show_ext: false,
            single_click: true,
            show_parent_row: false,
            start_in: "home".into(),
            accent: "1f6fcb".into(),
            font_size: 14,
            sync_nav: true,
            folder_size: true,
            remember_folder_view: false,
            parallel: true,
            scan_cache: false,
            mem_log: true,
            folder_views: vec!["C:\\x\tgrid\tsize_desc".into()],
            ext_colors: vec!["jpg,png=#e5c07b".into()],
            welcome_seen: true,
            user_commands: vec![crate::user_commands::UserCommand::new("사진 줄이기", "magick {files} -resize 50%").unwrap()],
            basket: vec![crate::basket::BasketItem::new(PathBuf::from(r"C:\영상\a.mp4"), 123, false)],
            recent_commands: vec!["find_duplicates".into(), "basket_open".into()],
            tag_records: vec![crate::classify::TagRecord { path: PathBuf::from(r"C:\영상\a.mp4"), label: 1, tags: vec!["작업".into()] }],
            saved_searches: vec![crate::classify::SavedSearch { name: "작업 영상".into(), query: "tag:작업".into(), all: true, kinds: 8, content: false }],
            workspaces: vec![crate::tools::workspace_encode(&crate::tools::Workspace {
                name: "작업".into(),
                panels: vec![(0, vec![PathBuf::from(r"C:\a")])],
            })],
        };
        assert_eq!(Settings::parse(&original.to_text()), original);
    }

    #[test]
    fn welcome_shows_only_for_new_settings() {
        assert!(!Settings::parse("").welcome_seen);
        assert!(Settings::parse("theme=dark\n").welcome_seen);
        assert!(!Settings::parse("welcome_seen=false\n").welcome_seen);
        assert!(Settings::parse("welcome_seen=true\n").welcome_seen);
    }

    #[test]
    fn grid_layout_places_one_to_four_panels() {
        let cells = |n| layout_cells("grid", n).iter().map(|c| (c.col, c.row, c.row_span)).collect::<Vec<_>>();
        assert_eq!(cells(1), vec![(0, 0, 1)]);
        assert_eq!(cells(2), vec![(0, 0, 1), (1, 0, 1)]);
        // 3개: 왼쪽 큰 1개 + 오른쪽 위아래 2개.
        assert_eq!(cells(3), vec![(0, 0, 2), (1, 0, 1), (1, 1, 1)]);
        // 4개: 2x2, 번호는 1 2 / 3 4.
        assert_eq!(cells(4), vec![(0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1)]);
        // 범위 밖 개수는 1~4로 묶는다.
        assert_eq!(layout_cells("grid", 0).len(), 1);
        assert_eq!(layout_cells("grid", 5).len(), MAX_PANELS);
        assert_eq!(layout_cells("grid", 99).len(), MAX_PANELS);
    }

    #[test]
    fn row_and_column_layouts_line_up_panels() {
        for n in 1..=MAX_PANELS {
            assert_eq!((layout_columns("row", n), layout_rows("row", n)), (n, 1));
            assert_eq!((layout_columns("column", n), layout_rows("column", n)), (1, n));
            assert!(layout_cells("row", n).iter().enumerate().all(|(i, c)| c.col == i && c.row == 0));
            assert!(layout_cells("column", n).iter().enumerate().all(|(i, c)| c.col == 0 && c.row == i));
        }
        // 모르는 배치 이름은 격자로 본다.
        assert_eq!(layout_columns("엉뚱", 4), 2);
    }

    #[test]
    fn weights_normalize_to_a_thousand_with_a_floor() {
        assert_eq!(normalize_weights(&[], 1), vec![1000]);
        assert_eq!(normalize_weights(&[], 2), vec![500, 500]);
        assert_eq!(normalize_weights(&[750, 250], 2), vec![750, 250]);
        // 모자란 칸은 같은 비율로 채워 다시 나눈다.
        let padded = normalize_weights(&[900], 3);
        assert_eq!(padded.iter().sum::<u32>(), 1000);
        assert!(padded.iter().all(|w| *w >= MIN_PANEL_WEIGHT));
        // 한쪽이 지나치게 크면 반대쪽이 최소 비율까지만 줄어든다.
        assert_eq!(normalize_weights(&[1000, 1], 2), vec![1000 - MIN_PANEL_WEIGHT, MIN_PANEL_WEIGHT]);
        for n in 2..=8 {
            let out = normalize_weights(&[1000], n);
            assert_eq!(out.len(), n);
            assert_eq!(out.iter().sum::<u32>(), 1000, "{n}개");
            assert!(out.iter().all(|w| *w >= MIN_PANEL_WEIGHT), "{n}개: {out:?}");
        }
    }

    #[test]
    fn dragging_a_boundary_moves_weight_but_keeps_the_floor() {
        assert_eq!(adjust_weights(&[500, 500], 0, 120), vec![620, 380]);
        assert_eq!(adjust_weights(&[500, 500], 0, -120), vec![380, 620]);
        assert_eq!(adjust_weights(&[500, 500], 0, 10_000), vec![1000 - MIN_PANEL_WEIGHT, MIN_PANEL_WEIGHT]);
        assert_eq!(adjust_weights(&[500, 500], 0, -10_000), vec![MIN_PANEL_WEIGHT, 1000 - MIN_PANEL_WEIGHT]);
        // 없는 경계는 그대로 둔다.
        assert_eq!(adjust_weights(&[500, 500], 1, 100), vec![500, 500]);
        assert_eq!(split_sizes(1016., &[500, 500], 8.), vec![504., 504.]);
    }

    #[test]
    fn panel_layout_settings_parse_and_reject_unknown_values() {
        let parsed = Settings::parse("panel_layout=row\npanel_col_weights=620,380\npanel_row_weights=300, 700\n");
        assert_eq!(parsed.panel_layout, "row");
        assert_eq!(parsed.panel_col_weights, vec![620, 380]);
        assert_eq!(parsed.panel_row_weights, vec![300, 700]);
        let parsed = Settings::parse("panel_layout=diagonal\npanel_col_weights=엉뚱\n");
        assert_eq!(parsed.panel_layout, "grid");
        assert!(parsed.panel_col_weights.is_empty());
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
        // 내용이 있는 기존 파일이라 첫 실행 안내만 본 것으로 친다.
        assert_eq!(parsed, Settings { welcome_seen: true, ..Settings::default() });
        let parsed = Settings::parse("panel_count=99\nshow_hidden=on\ntray=0\n");
        assert_eq!(parsed.panel_count, MAX_PANELS);
        // 예전 설정에 남은 5~8개도 4개로 줄여 읽는다.
        assert_eq!(Settings::parse("panel_count=8\n").panel_count, MAX_PANELS);
        assert_eq!(Settings::parse("panel_count=5\n").panel_count, MAX_PANELS);
        assert!(parsed.show_hidden);
        assert!(!parsed.tray);
    }
}
