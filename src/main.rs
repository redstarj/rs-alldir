//! R.S AllDir: 멀티 패널·탭 파일 탐색기 + 이미지/PDF 뷰어 + 파일 검색
//!
//! - 상단: Everything식 즉시 검색 (홈 디렉터리 백그라운드 인덱싱)
//! - 중단: QDir식 4분할 파일 탐색기 (패널별 독립 이동)
//! - 하단: 미리보기 (이미지 표시/확대/이전·다음, PDF 페이지 렌더링, 그 외 파일 정보)
//! - 3단계: 파일 작업(복사/이동/이름 변경/삭제), 썸네일 스트립, 슬라이드쇼, 단축키
//! - 4단계: 파일 변경 실시간 감시 + 인덱스 디스크 캐시 + 다중 선택 + 드래그 앤 드롭
//!
//! 실행: `cargo run` (X11/Wayland 데스크톱 필요)

// 릴리스 빌드에서는 콘솔 창을 띄우지 않는다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod archive;
mod favorites;
mod fileops;
mod fonts;
mod index_cache;
mod indexer;
mod mypc;
mod panel;
mod preview;
mod search;
mod tabs;
mod thumbs;
mod views;
mod winstate;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui;
use fileops::{copy_to, delete_permanent, delete_to_trash, move_to, rename_path, ClipboardItem, ClipboardKind};
use index_cache::{cache_path, load_cache, meta_of, save_cache, IndexEntry};
use indexer::{apply_watch_ops, event_to_ops, IndexMsg, WatchOp};
use panel::{human_size, is_my_pc, my_pc, Panel};
use preview::{
    is_image_path, load_preview, render_pdf_page, sibling_images, PreviewData,
    DEFAULT_PDF_DPI, PDF_DPI_OPTIONS,
};
use tabs::Tabs;
use thumbs::ThumbCache;

/// 감시 이벤트를 묶어서 처리하는 간격 (4단계).
const WATCH_DEBOUNCE: Duration = Duration::from_millis(700);
/// 화면에 보여주는 위치 이름 ("내 PC" 또는 실제 경로).
fn display_path(path: &std::path::Path) -> String {
    if is_my_pc(path) {
        "내 PC".to_string()
    } else {
        archive::display(path)
    }
}

/// 항목을 열었을 때 패널이 들어갈 위치. 폴더와 zip 파일은 들어가고, 그 밖의 파일은 None.
fn open_target(path: &std::path::Path, is_dir: bool) -> Option<PathBuf> {
    if is_dir {
        Some(path.to_path_buf())
    } else if archive::is_archive_file(path) {
        Some(archive::join(path, ""))
    } else {
        None
    }
}

/// 주소창에 입력한 글에서 폴더 경로를 얻는다. 따옴표·공백은 무시하고, 폴더가 아니면 None.
fn resolve_dir_input(text: &str) -> Option<PathBuf> {
    let t = text.trim().trim_matches('"').trim();
    if t.is_empty() {
        return None;
    }
    let squeezed: String = t.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    if squeezed == "내pc" || squeezed == "내컴퓨터" || squeezed == "thispc" || t == panel::MY_PC_NAME {
        return Some(my_pc());
    }
    if let Some(p) = archive::parse_user_path(t) {
        return Some(p);
    }
    let p = PathBuf::from(t);
    p.is_dir().then_some(p)
}

/// 미리보기 하나가 가지는 상태. 비교 모드의 오른쪽 미리보기에 쓰는 두 번째 벌이다.
struct PreviewSlot {
    selected: Option<PathBuf>,
    preview: PreviewData,
    texture: Option<egui::TextureHandle>,
    texture_for: Option<PathBuf>,
    zoom: f32,
    fit: bool,
    shown_scale: f32,
    pdf_page: usize,
    pdf_dpi: u16,
    pdf_effective_dpi: u16,
}

impl PreviewSlot {
    fn new() -> Self {
        Self {
            selected: None,
            preview: PreviewData::default(),
            texture: None,
            texture_for: None,
            zoom: 1.0,
            fit: true,
            shown_scale: 1.0,
            pdf_page: 0,
            pdf_dpi: DEFAULT_PDF_DPI,
            pdf_effective_dpi: DEFAULT_PDF_DPI,
        }
    }
}

/// 미리보기를 놓는 위치.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PreviewPos {
    Right,
    Bottom,
    Off,
}

const PREVIEW_FILE_NAME: &str = "preview-v1.txt";
const WINDOW_FILE_NAME: &str = "window-v1.txt";
const STARTUP_FILE_NAME: &str = "startup-v1.txt";

/// 처음 실행할 때 보이는 패널 수.
const DEFAULT_PANEL_COUNT: usize = 2;
const LAYOUT_FILE_NAME: &str = "layout-v1.txt";
const THEME_FILE_NAME: &str = "theme-v1.txt";
/// 검색 창에 보여 주는 최대 결과 수.
const FIND_LIMIT: usize = 2000;
const EXCLUDED_FILE_NAME: &str = "index-excluded-v1.txt";
const DRIVES_FILE_NAME: &str = "index-drives-v1.txt";
const HIDDEN_FILE_NAME: &str = "show-hidden-v1.txt";
const INFO_FILE_NAME: &str = "preview-info-v1.txt";
const VIEWS_FILE_NAME: &str = "views-v1.txt";
const FAVORITES_FILE_NAME: &str = "favorites-v1.txt";
/// 탭 구성을 저장하는 파일 (인덱스 캐시와 같은 폴더).
const TABS_FILE_NAME: &str = "tabs-v1.txt";
/// 한 프레임에 받아들이는 인덱서 묶음 수 (묶음 하나는 512개).
const BATCHES_PER_FRAME: usize = 8;
/// 인덱스 캐시를 다시 저장하는 최소 간격.
const CACHE_SAVE_INTERVAL: Duration = Duration::from_secs(60);

fn home_dir() -> PathBuf {
    // Windows에서는 HOME 환경변수가 보통 없으므로 dirs 크레이트를 쓴다.
    // (Linux: $HOME, Windows: %USERPROFILE%)
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn subdir_or_home(home: &PathBuf, name: &str) -> PathBuf {
    let p = home.join(name);
    if p.is_dir() {
        p
    } else {
        home.clone()
    }
}

/// OS 표준 폴더를 쓴다. 없으면 홈 아래 같은 이름 폴더로 폴백한다.
/// (Windows: 문서/다운로드/사진 폴더, Linux: ~/Documents 등)
fn standard_dir(kind: &str, home: &PathBuf) -> PathBuf {
    let std_dir = match kind {
        "Documents" => dirs::document_dir(),
        "Downloads" => dirs::download_dir(),
        "Pictures" => dirs::picture_dir(),
        _ => None,
    };
    match std_dir {
        Some(p) if p.is_dir() => p,
        _ => subdir_or_home(home, kind),
    }
}

enum PanelAction {
    /// 압축 풀기·꺼내기: (패널, 대상들, 어디로, 기준 경로)
    Extract(usize, Vec<PathBuf>, ExtractTo, PathBuf),
    EnterDir(usize, PathBuf),
    GoUp(usize),
    OpenTab(usize, PathBuf),
    Select(usize, PathBuf),
    ClearPreview(usize),
    OpenFile(usize, PathBuf),
}

/// 압축 풀기 목적지.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ExtractTo {
    /// 압축 파일이 있는 폴더.
    Here,
    /// 옆 패널이 보고 있는 폴더.
    OtherPanel,
    /// 폴더 선택 창.
    Pick,
}

/// 압축 파일 암호를 묻는 창의 상태.
struct PwPrompt {
    zip: PathBuf,
    input: String,
    /// 직전에 넣은 암호가 틀렸다.
    wrong: bool,
    /// 암호를 받은 뒤 다시 할 압축 풀기 (대상들, 목적지).
    retry: Option<(Vec<PathBuf>, PathBuf)>,
}

/// 4단계: 앱 안에서 패널 간에 끌고 있는 파일들.
struct DragState {
    paths: Vec<PathBuf>,
    from_panel: usize,
    /// Ctrl을 누른 채 끌면 복사, 아니면 이동.
    copy: bool,
}

/// 별도 검색 창의 상태. 결과는 (경로, 크기, 수정 시각 초).
#[derive(Default)]
struct FindState {
    open: bool,
    query: String,
    results: Vec<(PathBuf, u64, u64)>,
    sel: usize,
    /// 결과를 만든 때의 (검색어, 색인 크기): 바뀌면 다시 찾는다.
    key: (String, usize),
    sort: Option<(panel::SortKey, bool)>,
    focus: bool,
    scroll: bool,
    /// 검색 창 미리보기의 (배율, 정보 높이, 직전 높이). 본 창 값과 섞이지 않게 따로 둔다.
    view: (f32, f32, f32),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum SettingsTab {
    #[default]
    General,
    View,
    Search,
}

struct App {
    home: PathBuf,
    panels: [Panel; 4],
    /// 화면에 보이는 패널 수 (1~4). 나머지는 숨기고 작업 대상에서 뺀다.
    panel_count: usize,
    /// 검색창의 위젯 id (입력 중에는 단축키를 막기 위해 기억한다).
    search_box_id: Option<egui::Id>,
    /// 패널별 주소창의 위젯 id와 입력 중인 글.
    path_box_ids: [Option<egui::Id>; 4],
    path_text: [String; 4],
    /// 주소창을 눌렀을 때 아래에 펼치는 빠른 이동 목록 (패널 번호, 항목들).
    path_popup: Option<(usize, Vec<(String, PathBuf)>)>,
    show_about: bool,
    /// 주소창 목록에 보여 줄 즐겨찾기 폴더.
    favorites: Vec<PathBuf>,
    /// 마지막으로 기본 프로그램으로 열려고 한 파일.
    last_opened: Option<PathBuf>,
    /// 직전 프레임에 미리보기가 차지한 높이 (레이아웃이 흔들리는지 테스트가 본다).
    last_preview_h: f32,
    /// 직전 프레임에서 미리보기 내용이 패널 폭을 넘친 길이 (0이면 잘리지 않음).
    last_preview_overflow: f32,
    /// 파일 목록 배율 (Ctrl+휠, 보기 메뉴). 1.0이 기본.
    row_scale: f32,
    /// 폴더별로 사용자가 직접 고른 썸네일 보기 여부 (없으면 사진 폴더인지 보고 자동으로 정한다).
    view_memory: std::collections::HashMap<PathBuf, bool>,
    /// 패널마다 마지막으로 보기 방식을 정한 폴더.
    seen_dir: [Option<PathBuf>; 4],
    /// 마지막으로 파일에 쓴 보기 설정 (바뀌었는지 비교용).
    saved_views_text: String,
    last_views_save: Instant,
    show_help: bool,
    /// 프로그램 정보 창에서 버전 기록을 펼쳤는지.
    show_history: bool,
    /// 패널별 탭과 마지막으로 저장한 내용.
    tabs: [Tabs; 4],
    saved_tabs: String,
    /// 마지막으로 클릭한 패널 (다중 선택·붙여넣기·드롭 대상).
    active_panel: usize,
    /// 마지막으로 선택한 파일 (미리보기 대상).
    selected: Option<PathBuf>,
    preview: PreviewData,
    texture: Option<egui::TextureHandle>,
    texture_for: Option<PathBuf>,
    zoom: f32,
    /// PDF 미리보기: 현재 페이지(0부터)와 렌더링 DPI.
    pdf_page: usize,
    pdf_dpi: u16,
    /// 긴 변 제한으로 낮춰진 경우의 실제 렌더링 DPI.
    pdf_effective_dpi: u16,
    /// 좌우 비교 모드: 켜면 패널 1(왼쪽)·패널 2(오른쪽)에서 고른 파일을 나란히 본다.
    compare: bool,
    /// 비교 모드의 오른쪽 미리보기 상태 (평소에는 쓰지 않는다).
    alt: PreviewSlot,

    query: String,
    index: Vec<PathBuf>,
    index_set: HashSet<PathBuf>,
    index_meta: HashMap<PathBuf, (u64, u64, u32)>,
    index_rx: Receiver<IndexMsg>,
    indexing_done: bool,
    indexed_count: usize,
    /// 전체 스캔에서 본 경로들 (캐시와 비교해 사라진 항목을 지울 때 쓴다).
    scan_seen: HashSet<PathBuf>,
    /// 검색 결과 캐시 (쿼리/인덱스 변경 시에만 다시 계산).
    cached_query: String,
    cached_results: Vec<PathBuf>,
    cached_index_len: usize,

    // --- 4단계: 실시간 감시 + 디스크 캐시 ---
    /// 감시자는 읽지 않지만 들고 있어야 감시가 유지된다 (버리면 감시 중단).
    #[allow(dead_code)]
    watcher: Option<notify::RecommendedWatcher>,
    watch_rx: Option<Receiver<Result<notify::Event, notify::Error>>>,
    /// 감시 중인 폴더 수 (읽을 수 없는 폴더는 제외).
    watch_dirs: usize,
    /// 파일 감시를 시작하지 못했을 때의 오류 메시지.
    watch_error: Option<String>,
    /// 아직 적용하지 않은 감시 연산들 (700ms 단위로 묶어 처리).
    pending_watch: Vec<WatchOp>,
    watch_first_event: Option<Instant>,
    /// 캐시 파일 위치와 마지막 저장 시각.
    cache_file: PathBuf,
    cache_dirty: bool,
    cache_last_saved: Instant,
    /// 캐시에서 불러온 항목 수 (상태 표시줄에 표시).
    cache_loaded_count: usize,

    // --- 4단계: 드래그 앤 드롭 ---
    drag: Option<DragState>,
    panel_rects: [egui::Rect; 4],
    drag_hover_panel: Option<usize>,

    // --- 3단계: 파일 작업 ---
    clipboard: Option<ClipboardItem>,
    /// 삭제 확인 중인 경로들.
    confirm_delete: Vec<PathBuf>,
    pw_prompt: Option<PwPrompt>,
    /// 미리보기를 백그라운드에서 불러온다 (실제 앱). 테스트는 바로 불러온다.
    async_preview: bool,
    preview_job: Option<(PathBuf, Receiver<PreviewData>)>,
    /// 시작할 때 이전 탭을 되살린다 (꺼져 있으면 내 PC에서 시작).
    restore_tabs: bool,
    /// 방향키로 옮긴 뒤 보이게 스크롤할 행, 마지막 스크롤 위치, 목록 높이 (패널별).
    scroll_to: [Option<usize>; 4],
    scroll_off: [f32; 4],
    view_h: [f32; 4],
    /// 이름 변경 중인 경로와 입력 중인 새 이름.
    rename_target: Option<PathBuf>,
    rename_text: String,
    /// 파일 작업 결과/오류 메시지 (상태 표시줄에 표시).
    fileop_msg: Option<String>,
    /// 복사/이동 대상 패널 (0..3).
    target_panel: usize,

    // --- 3단계: 썸네일 / 슬라이드쇼 ---
    thumb_cache: ThumbCache,
    slideshow_playing: bool,
    slideshow_interval_secs: u64,
    slideshow_last: Instant,
    /// 미리보기를 크게 표시한다.
    /// 미리보기를 창에 맞춰 보여 줄지 (파일을 새로 고르면 다시 켠다).
    fit: bool,
    /// 직전에 그린 그림의 실제 배율.
    shown_scale: f32,
    /// 상세 정보를 펼쳤는지, 다음 파일에서도 펼쳐 둘지.
    info_open: bool,
    info_pinned: bool,
    /// 직전 프레임의 정보 영역 높이 (그림이 쓸 높이를 계산한다).
    info_h: f32,
    /// 빠른 검색 결과가 겹쳐 떠 있는지, 그중 몇 번째를 골랐는지.
    search_open: bool,
    search_sel: usize,
    search_focus: bool,
    search_scroll: bool,
    /// 별도 검색 창.
    find: FindState,
    /// 사용자 폴더 말고 더 색인할 드라이브.
    index_drives: Vec<PathBuf>,
    show_hidden: bool,
    /// 검색에서 뺄 폴더 (이름 또는 전체 경로).
    excluded: Vec<String>,
    show_settings: bool,
    settings_tab: SettingsTab,
    /// 지난 프레임에 각 패널이 보던 폴더.
    seen_dirs: Vec<PathBuf>,
    exclude_input: String,
    exclude_box_id: Option<egui::Id>,
    find_box_id: Option<egui::Id>,
    /// 미리보기 위치 (설정에서 바꾼다).
    preview_pos: PreviewPos,
    /// 미리보기를 끄기 전의 위치 (다시 켤 때 돌아간다).
    preview_prev: PreviewPos,
    /// 마지막으로 알려진 보통(최대화 아님) 창 위치·크기와 마지막으로 저장한 글.
    win_normal: Option<winstate::WindowState>,
    win_saved: String,
    win_last_write: Instant,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let font_dirs: Vec<PathBuf> = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("fonts")))
            .into_iter()
            .collect();
        let font = fonts::install(&cc.egui_ctx, &font_dirs);
        let mut app = Self::build(&cc.egui_ctx, home_dir(), cache_path(), true);
        if font.is_none() {
            app.fileop_msg = Some("Korean font not found: put a .ttf file in the fonts folder".into());
        }
        app
    }

    /// 홈 폴더와 캐시 파일 위치를 받아 앱 상태를 만든다 (테스트에서도 쓴다).
    #[cfg(test)]
    fn with_home(ctx: &egui::Context, home: PathBuf, cache_file: PathBuf) -> Self {
        Self::build(ctx, home, cache_file, false)
    }

    /// `start_at_my_pc`가 true면 저장된 탭이 없는 패널을 "내 PC"에서 시작한다.
    fn build(ctx: &egui::Context, home: PathBuf, cache_file: PathBuf, start_at_my_pc: bool) -> Self {
        // 지난번 탭이 있으면 복원하고, 없는 패널만 기본 폴더로 연다.
        let tabs_file = cache_file.with_file_name(TABS_FILE_NAME);
        let saved_tabs = std::fs::read_to_string(&tabs_file).unwrap_or_default();
        // 테마: 저장된 선택이 없거나 깨졌으면 시스템 설정을 따른다.
        let theme = match std::fs::read_to_string(cache_file.with_file_name(THEME_FILE_NAME))
            .unwrap_or_default()
            .trim()
        {
            "light" => egui::ThemePreference::Light,
            "dark" => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        };
        apply_style(ctx);
        ctx.set_theme(theme);
        let preview_pos = match std::fs::read_to_string(cache_file.with_file_name(PREVIEW_FILE_NAME))
            .unwrap_or_default()
            .trim()
        {
            "bottom" => PreviewPos::Bottom,
            "off" => PreviewPos::Off,
            _ => PreviewPos::Right,
        };
        // 시작할 때 이전 탭을 되살릴지 (기본: 아니오 — 항상 내 PC에서 시작한다).
        let restore_tabs = std::fs::read_to_string(cache_file.with_file_name(STARTUP_FILE_NAME))
            .map(|t| t.trim() == "restore")
            .unwrap_or(false);
        let use_saved = !start_at_my_pc || restore_tabs;
        let mut restored = tabs::parse(if use_saved { &saved_tabs } else { "" }).into_iter();
        let defaults = [
            home.clone(),
            standard_dir("Documents", &home),
            standard_dir("Downloads", &home),
            standard_dir("Pictures", &home),
        ];
        let tabs = defaults.map(|d| {
            restored.next().flatten().unwrap_or_else(|| {
                Tabs::new(if start_at_my_pc { my_pc() } else { d })
            })
        });
        let win_normal = std::fs::read_to_string(cache_file.with_file_name(WINDOW_FILE_NAME))
            .ok()
            .and_then(|t| winstate::WindowState::parse(&t));
        let pinned_info = std::fs::read_to_string(cache_file.with_file_name(INFO_FILE_NAME))
            .is_ok_and(|t| t.trim() == "pinned");
        let saved_views = views::parse(
            &std::fs::read_to_string(cache_file.with_file_name(VIEWS_FILE_NAME)).unwrap_or_default(),
        );
        let show_hidden = std::fs::read_to_string(cache_file.with_file_name(HIDDEN_FILE_NAME))
            .is_ok_and(|t| t.trim() == "show");
        let panels = std::array::from_fn(|i| {
            let t: &Tabs = &tabs[i];
            let mut p = Panel::new(t.dirs[t.active].clone());
            if saved_views.2[i] != views::DEFAULT_SORTS[i] {
                (p.sort_key, p.sort_asc) = saved_views.2[i];
                p.refresh();
            }
            if show_hidden {
                p.show_hidden = true;
                p.refresh();
            }
            p
        });

        // --- 4단계: 디스크 캐시를 먼저 읽어 검색을 바로 쓸 수 있게 한다. ---
        // 백그라운드 전체 스캔이 끝나면 실제 디스크와 비교해 갱신한다.
        let index_drives = favorites::parse(
            &std::fs::read_to_string(cache_file.with_file_name(DRIVES_FILE_NAME)).unwrap_or_default(),
        );
        let excluded: Vec<String> = favorites::parse(
            &std::fs::read_to_string(cache_file.with_file_name(EXCLUDED_FILE_NAME)).unwrap_or_default(),
        )
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
        let mut index: Vec<PathBuf> = Vec::new();
        let mut index_set: HashSet<PathBuf> = HashSet::new();
        let mut index_meta: HashMap<PathBuf, (u64, u64, u32)> = HashMap::new();
        let mut cache_loaded_count = 0usize;
        if let Some((cached_home, entries)) = load_cache(&cache_file) {
            if cached_home == home {
                for e in entries {
                    // 캐시에 있는 경로는 일단 믿고 넣는다.
                    // 전체 스캔이 끝나면 사라진 항목은 지운다.
                    let root = index_drives.iter().find(|r| e.path.starts_with(r) && !e.path.starts_with(&home)).unwrap_or(&home);
                    if indexer::excluded(&excluded, root, &e.path) {
                        continue;
                    }
                    if index_set.insert(e.path.clone()) {
                        index_meta.insert(e.path.clone(), (e.len, e.mtime_secs, e.mtime_nanos));
                        index.push(e.path);
                    }
                }
                cache_loaded_count = index.len();
            }
        }

        let index_rx = indexer::start_indexing(home.clone(), index_drives.clone(), excluded.clone());

        // --- 4단계: 파일 변경 감시 시작 (실패하면 감시 없이 계속한다). ---
        let mut watch_error = None;
        let mut watch_dirs = 0usize;
        let (watcher, watch_rx) = match indexer::start_watcher(&home, ctx) {
            Ok((w, rx, n, _skipped)) => {
                watch_dirs = n;
                (Some(w), Some(rx))
            }
            Err(e) => {
                watch_error = Some(e);
                (None, None)
            }
        };

        Self {
            home,
            tabs,
            saved_tabs,
            panels,
            search_box_id: None,
            path_box_ids: [None; 4],
            path_text: Default::default(),
            path_popup: None,
            show_about: false,
            favorites: favorites::parse(
                &std::fs::read_to_string(cache_file.with_file_name(FAVORITES_FILE_NAME)).unwrap_or_default(),
            ),
            last_opened: None,
            last_preview_h: 0.0,
            last_preview_overflow: 0.0,
            row_scale: saved_views.0,
            view_memory: saved_views.1.clone(),
            saved_views_text: views::serialize(saved_views.0, &saved_views.1, &saved_views.2),
            last_views_save: Instant::now(),
            seen_dir: [None, None, None, None],
            show_help: false,
            show_history: false,
            panel_count: std::fs::read_to_string(cache_file.with_file_name(LAYOUT_FILE_NAME))
                .ok()
                .and_then(|t| t.trim().parse().ok())
                .filter(|n| (1..=4).contains(n))
                .unwrap_or(DEFAULT_PANEL_COUNT),
            active_panel: 0,
            selected: None,
            preview: PreviewData::default(),
            texture: None,
            texture_for: None,
            zoom: 1.0,
            pdf_page: 0,
            pdf_dpi: DEFAULT_PDF_DPI,
            pdf_effective_dpi: DEFAULT_PDF_DPI,
            compare: false,
            alt: PreviewSlot::new(),
            query: String::new(),
            index,
            index_set,
            index_meta,
            index_rx,
            indexing_done: false,
            indexed_count: 0,
            scan_seen: HashSet::new(),
            cached_query: String::new(),
            cached_results: Vec::new(),
            cached_index_len: 0,
            watcher,
            watch_rx,
            watch_dirs,
            watch_error,
            pending_watch: Vec::new(),
            watch_first_event: None,
            cache_file,
            cache_dirty: false,
            cache_last_saved: Instant::now(),
            cache_loaded_count,
            drag: None,
            panel_rects: [egui::Rect::NOTHING; 4],
            drag_hover_panel: None,
            clipboard: None,
            confirm_delete: Vec::new(),
            pw_prompt: None,
            async_preview: start_at_my_pc,
            preview_job: None,
            restore_tabs,
            scroll_to: [None; 4],
            scroll_off: [0.0; 4],
            view_h: [400.0; 4],
            rename_target: None,
            rename_text: String::new(),
            fileop_msg: None,
            target_panel: 1,
            thumb_cache: ThumbCache::new(),
            slideshow_playing: false,
            slideshow_interval_secs: 3,
            slideshow_last: Instant::now(),
            fit: true,
            shown_scale: 1.0,
            info_open: pinned_info,
            info_pinned: pinned_info,
            info_h: 28.0,
            search_open: false,
            search_sel: 0,
            search_focus: false,
            search_scroll: false,
            find: FindState::default(),
            index_drives,
            show_hidden,
            excluded,
            show_settings: false,
            settings_tab: SettingsTab::default(),
            seen_dirs: Vec::new(),
            exclude_input: String::new(),
            exclude_box_id: None,
            find_box_id: None,
            preview_pos,
            win_normal,
            win_saved: String::new(),
            win_last_write: Instant::now(),
            preview_prev: if preview_pos == PreviewPos::Off { PreviewPos::Right } else { preview_pos },
        }
    }

    /// 창 위치·크기가 바뀌었으면 (1초에 한 번까지만) 저장한다.
    fn save_window_state(&mut self, ctx: &egui::Context) {
        let (inner, outer, maximized, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized, v.minimized)
        });
        if minimized == Some(true) {
            return;
        }
        let maximized = maximized.unwrap_or(false);
        if !maximized {
            if let (Some(inner), Some(outer)) = (inner, outer) {
                self.win_normal = Some(winstate::WindowState {
                    pos: Some((outer.min.x, outer.min.y)),
                    size: (inner.width(), inner.height()),
                    maximized: false,
                });
            }
        }
        // 위치·크기를 한 번도 못 알아냈으면 아무것도 쓰지 않는다.
        let Some(mut state) = self.win_normal else {
            return;
        };
        state.maximized = maximized;
        let text = state.serialize();
        if text == self.win_saved || self.win_last_write.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.win_last_write = Instant::now();
        let file = self.cache_file.with_file_name(WINDOW_FILE_NAME);
        if std::fs::write(&file, &text).is_ok() {
            self.win_saved = text;
        }
    }

    /// 미리보기를 끄거나, 끈 상태면 직전 위치로 다시 켠다.
    fn toggle_preview(&mut self) {
        if self.preview_pos == PreviewPos::Off {
            let back = self.preview_prev;
            self.set_preview_pos(back);
        } else {
            self.preview_prev = self.preview_pos;
            self.set_preview_pos(PreviewPos::Off);
        }
    }

    /// '시작할 때 이전 탭 복원' 선택을 바꾸고 저장한다.
    fn set_restore_tabs(&mut self, on: bool) {
        self.restore_tabs = on;
        let file = self.cache_file.with_file_name(STARTUP_FILE_NAME);
        let _ = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "restore" } else { "mypc" }));
    }

    /// 미리보기 위치를 바꾸고 저장한다.
    fn set_preview_pos(&mut self, pos: PreviewPos) {
        self.preview_pos = pos;
        let text = match pos {
            PreviewPos::Right => "right",
            PreviewPos::Bottom => "bottom",
            PreviewPos::Off => "off",
        };
        let file = self.cache_file.with_file_name(PREVIEW_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("미리보기 설정 저장 실패: {e}"));
        }
    }

    /// 테마를 바꾸고 저장한다.
    fn set_theme(&mut self, ctx: &egui::Context, theme: egui::ThemePreference) {
        ctx.set_theme(theme);
        let text = match theme {
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::System => "system",
        };
        let file = self.cache_file.with_file_name(THEME_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("테마 설정 저장 실패: {e}"));
        }
    }

    /// 보이는 패널 수를 바꾸고 저장한다.
    fn set_panel_count(&mut self, count: usize) {
        self.panel_count = count.clamp(1, 4);
        for i in self.panel_count..4 {
            self.panels[i].clear_selection();
            self.panel_rects[i] = egui::Rect::NOTHING;
        }
        if self.active_panel >= self.panel_count {
            self.active_panel = 0;
        }
        if self.target_panel >= self.panel_count {
            self.target_panel = self.panel_count - 1;
        }
        let file = self.cache_file.with_file_name(LAYOUT_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.panel_count.to_string()));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("분할 설정 저장 실패: {e}"));
        }
    }

    /// 탭 구성이 바뀌었으면 저장한다.
    fn save_tabs_if_changed(&mut self) {
        for (t, p) in self.tabs.iter_mut().zip(&self.panels) {
            t.sync(p);
        }
        let text = tabs::serialize(&self.tabs);
        if text == self.saved_tabs {
            return;
        }
        let file = self.cache_file.with_file_name(TABS_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, &text));
        match written {
            Ok(()) => self.saved_tabs = text,
            Err(e) => self.fileop_msg = Some(format!("탭 저장 실패: {e}")),
        }
    }

    /// 인덱서 채널을 비우고, 검색 캐시를 필요시 갱신한다.
    /// 전체 스캔이 끝나면 캐시와 비교해 사라진 항목을 지우고 캐시를 저장한다.
    fn drain_index(&mut self) {
        let mut changed = false;
        // 한 프레임에 받는 양을 제한한다. 다 받을 때까지 돌면 화면이 멈춘다.
        for _ in 0..BATCHES_PER_FRAME {
            let Ok(msg) = self.index_rx.try_recv() else {
                break;
            };
            match msg {
                IndexMsg::Batch(paths) => {
                    for (p, meta) in paths {
                        self.scan_seen.insert(p.clone());
                        if self.index_set.insert(p.clone()) {
                            self.index_meta.insert(p.clone(), meta);
                            self.index.push(p);
                            changed = true;
                        }
                    }
                    self.indexed_count = self.index.len();
                }
                IndexMsg::Done(total) => {
                    self.indexing_done = true;
                    self.indexed_count = total;
                    // 캐시에는 있는데 스캔에서 안 본 경로(삭제된 파일)는 지운다.
                    let before = self.index.len();
                    self.index.retain(|p| self.scan_seen.contains(p));
                    self.index_set.retain(|p| self.scan_seen.contains(p));
                    self.index_meta.retain(|p, _| self.scan_seen.contains(p));
                    if self.index.len() != before {
                        changed = true;
                    }
                    self.indexed_count = self.index.len();
                    self.save_index_cache(true);
                }
            }
        }
        if changed || self.cached_query != self.query {
            self.recompute_search();
        }
    }

    /// 현재 인덱스를 디스크 캐시에 저장한다.
    /// `force`가 아니면 마지막 저장 후 5초가 지나야 저장한다.
    fn save_index_cache(&mut self, force: bool) {
        if !force && self.cache_last_saved.elapsed() < CACHE_SAVE_INTERVAL {
            self.cache_dirty = true;
            return;
        }
        let entries: Vec<IndexEntry> = self
            .index
            .iter()
            .map(|p| {
                let (len, secs, nanos) = self
                    .index_meta
                    .get(p)
                    .copied()
                    .or_else(|| meta_of(p))
                    .unwrap_or((0, 0, 0));
                IndexEntry {
                    path: p.clone(),
                    len,
                    mtime_secs: secs,
                    mtime_nanos: nanos,
                }
            })
            .collect();
        // 파일이 수십 MB가 될 수 있어 정렬과 쓰기는 백그라운드에서 한다.
        let (file, home) = (self.cache_file.clone(), self.home.clone());
        std::thread::spawn(move || save_cache(&file, &home, &entries));
        self.cache_dirty = false;
        self.cache_last_saved = Instant::now();
    }

    /// 감시 채널을 비워 연산들을 모으고, 700ms가 지났으면 인덱스에 적용한다.
    fn drain_watch(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.watch_rx {
            let mut got_event = false;
            while let Ok(res) = rx.try_recv() {
                if let Ok(ev) = res {
                    for op in event_to_ops(&self.home, &ev) {
                        // 제외한 폴더의 변화는 색인에 넣지 않는다.
                        let op = match op {
                            WatchOp::Add(p) if self.is_excluded(&p) => continue,
                            WatchOp::Rename(from, to) if self.is_excluded(&to) => WatchOp::Remove(from),
                            other => other,
                        };
                        self.pending_watch.push(op);
                    }
                    got_event = true;
                }
            }
            if got_event && self.watch_first_event.is_none() {
                self.watch_first_event = Some(Instant::now());
            }
        }
        if self.pending_watch.is_empty() {
            return;
        }
        let ready = self
            .watch_first_event
            .map(|t| t.elapsed() >= WATCH_DEBOUNCE)
            .unwrap_or(false);
        if ready {
            let ops = std::mem::take(&mut self.pending_watch);
            self.watch_first_event = None;
            if apply_watch_ops(&mut self.index, &mut self.index_set, &mut self.index_meta, &ops)
            {
                self.indexed_count = self.index.len();
                self.recompute_search();
                self.refresh_panels_for(&ops);
                self.save_index_cache(false);
            }
            // 새로 생긴 폴더는 감시 대상에 추가한다.
            for op in &ops {
                let dir = match op {
                    WatchOp::Add(p) => Some(p),
                    WatchOp::Rename(_, p) => Some(p),
                    _ => None,
                };
                if let Some(p) = dir {
                    if p.is_dir() && indexer::is_indexed_path(&self.home, p) {
                        self.watch_dir(p);
                    }
                }
            }
        } else {
            // 아직 묶는 중이면 다시 그려서 타이머가 돌게 한다.
            ctx.request_repaint();
        }
    }

    /// 바뀐 항목이 들어 있는 폴더를 보는 패널만 다시 읽는다 (나머지는 디스크를 건드리지 않는다).
    fn refresh_panels_for(&mut self, ops: &[WatchOp]) {
        let mut dirs: HashSet<PathBuf> = HashSet::new();
        for op in ops {
            let paths: Vec<&PathBuf> = match op {
                WatchOp::Add(p) | WatchOp::Remove(p) => vec![p],
                WatchOp::Rename(a, b) => vec![a, b],
            };
            for p in paths {
                if let Some(parent) = p.parent() {
                    dirs.insert(parent.to_path_buf());
                }
                dirs.insert(p.clone()); // 폴더 자신을 보고 있을 수도 있다
            }
        }
        for panel in self.panels.iter_mut() {
            if !panel.is_archive() && !panel.is_my_pc() && dirs.contains(&panel.current_dir) {
                panel.refresh();
            }
        }
    }

    /// 폴더 하나를 감시 대상에 추가한다 (새로 생긴 폴더용).
    fn watch_dir(&mut self, path: &std::path::Path) {
        use notify::Watcher;
        // Windows는 홈 재귀 감시가 새 폴더까지 본다.
        if cfg!(windows) {
            return;
        }
        if let Some(w) = self.watcher.as_mut() {
            if w.watch(path, notify::RecursiveMode::NonRecursive)
                .is_ok()
            {
                self.watch_dirs += 1;
            }
        }
    }

    fn recompute_search(&mut self) {
        self.cached_query = self.query.clone();
        self.cached_index_len = self.index.len();
        let q = search::Query::new(&self.query);
        if q.is_empty() {
            self.cached_results.clear();
            return;
        }
        let mut out: Vec<PathBuf> = Vec::new();
        for p in &self.index {
            if out.len() >= 200 {
                break;
            }
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if q.matches(name) {
                    out.push(p.clone());
                }
            }
        }
        self.cached_results = out;
    }

    /// 비교 모드가 실제로 적용되는지 (패널이 둘 이상일 때만).
    fn compare_on(&self) -> bool {
        self.compare && self.panel_count >= 2
    }

    /// 주 미리보기와 두 번째 미리보기의 상태를 맞바꾼다.
    /// 오른쪽 미리보기를 그릴 때 기존 미리보기 코드를 그대로 쓰기 위한 방법이다.
    fn swap_slot(&mut self) {
        let a = &mut self.alt;
        std::mem::swap(&mut self.selected, &mut a.selected);
        std::mem::swap(&mut self.preview, &mut a.preview);
        std::mem::swap(&mut self.texture, &mut a.texture);
        std::mem::swap(&mut self.texture_for, &mut a.texture_for);
        std::mem::swap(&mut self.zoom, &mut a.zoom);
        std::mem::swap(&mut self.fit, &mut a.fit);
        std::mem::swap(&mut self.shown_scale, &mut a.shown_scale);
        std::mem::swap(&mut self.pdf_page, &mut a.pdf_page);
        std::mem::swap(&mut self.pdf_dpi, &mut a.pdf_dpi);
        std::mem::swap(&mut self.pdf_effective_dpi, &mut a.pdf_effective_dpi);
    }

    /// 패널 `idx`에서 고른 파일을 미리보기에 올린다.
    /// 비교 모드에서는 짝수 번째 열(패널 2, 4)이 오른쪽 미리보기로 간다.
    fn select_in_panel(&mut self, idx: usize, path: PathBuf) {
        if self.compare_on() && idx % 2 == 1 {
            self.swap_slot();
            self.select_file(path);
            self.swap_slot();
        } else {
            self.select_file(path);
        }
    }

    /// 비교 모드를 켜고 끈다. 켤 때 패널 2에 이미 고른 파일이 있으면 오른쪽에 올린다.
    fn set_compare(&mut self, on: bool) {
        self.compare = on;
        if on && self.alt.selected.is_none() && self.panel_count >= 2 {
            let first = self.panels[1].selection.iter().find(|p| p.is_file()).cloned();
            if let Some(f) = first {
                self.select_in_panel(1, f);
            }
        }
    }

    /// 미리보기를 비운다.
    fn clear_preview(&mut self) {
        self.selected = None;
        self.preview = PreviewData::default();
        self.preview_job = None;
        self.texture = None;
        self.texture_for = None;
    }

    fn clear_preview_in_panel(&mut self, idx: usize) {
        if self.compare_on() && idx % 2 == 1 {
            self.swap_slot();
            self.clear_preview();
            self.swap_slot();
        } else {
            self.clear_preview();
        }
    }

    /// 보던 폴더를 떠나면 그 폴더에서 고른 파일의 미리보기도 비운다.
    fn drop_stale_preview(&mut self) {
        let now: Vec<PathBuf> = self.panels.iter().map(|p| p.current_dir.clone()).collect();
        let before = std::mem::replace(&mut self.seen_dirs, now);
        let left: Vec<&PathBuf> = before.iter().filter(|d| !self.seen_dirs.contains(d)).collect();
        let stale = |sel: &Option<PathBuf>| {
            sel.as_deref().and_then(|p| p.parent()).is_some_and(|dir| left.iter().any(|d| d.as_path() == dir))
        };
        let (main, alt) = (stale(&self.selected), stale(&self.alt.selected));
        if alt {
            self.swap_slot();
            self.clear_preview();
            self.swap_slot();
        }
        if main {
            self.clear_preview();
        }
    }

    fn select_file(&mut self, path: PathBuf) {
        if self.selected.as_deref() == Some(path.as_path()) {
            return;
        }
        self.selected = Some(path.clone());
        self.texture = None;
        self.texture_for = None;
        self.zoom = 1.0;
        self.fit = true;
        self.shown_scale = 1.0;
        self.info_open = self.info_pinned;
        self.pdf_page = 0;
        self.slideshow_last = Instant::now();
        // 큰 이미지·PDF를 읽는 동안 화면이 멈추지 않게 백그라운드에서 불러온다.
        // (비교 모드는 미리보기 두 벌을 맞바꾸므로 바로 불러온다.)
        if self.async_preview && !self.compare_on() {
            let (tx, rx) = std::sync::mpsc::channel();
            let job_path = path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(load_preview(&job_path));
            });
            self.preview = PreviewData { path: Some(path.clone()), loading: true, ..Default::default() };
            self.preview_job = Some((path, rx));
            return;
        }
        self.preview_job = None;
        self.preview = load_preview(&path);
        if self.preview.is_pdf {
            self.render_current_pdf_page();
        }
    }

    /// 백그라운드에서 불러온 미리보기가 도착했으면 적용한다 (이미 다른 파일을 골랐으면 버린다).
    fn poll_preview(&mut self, ctx: &egui::Context) {
        let Some((path, rx)) = &self.preview_job else { return };
        match rx.try_recv() {
            Ok(data) => {
                if self.selected.as_deref() == Some(path.as_path()) {
                    self.preview = data;
                    self.texture = None;
                    self.texture_for = None;
                    if self.preview.is_pdf {
                        self.render_current_pdf_page();
                    }
                }
                self.preview_job = None;
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(30)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.preview_job = None,
        }
    }

    /// 현재 PDF 페이지/DPI로 렌더링해서 미리보기 RGBA에 넣는다.
    /// PDFium 라이브러리가 없으면 에러를 남기고 메타데이터만 보여준다.
    fn render_current_pdf_page(&mut self) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if !self.preview.is_pdf {
            return;
        }
        match render_pdf_page(&path, self.pdf_page, self.pdf_dpi) {
            Ok(render) => {
                self.pdf_effective_dpi = render.effective_dpi;
                self.preview.pdf_render_error = None;
                self.preview.rgba = Some((render.width, render.height, render.rgba));
                self.texture = None;
                self.texture_for = None;
            }
            Err(e) => {
                self.preview.pdf_render_error = Some(e);
                self.preview.rgba = None;
            }
        }
    }

    /// PDF 페이지 이동 (끝에서는 멈춘다).
    fn step_pdf_page(&mut self, dir: i32) {
        let Some(info) = &self.preview.pdf else {
            return;
        };
        if info.pages == 0 {
            return;
        }
        let next = if dir > 0 {
            (self.pdf_page + 1).min(info.pages - 1)
        } else {
            self.pdf_page.saturating_sub(1)
        };
        if next != self.pdf_page {
            self.pdf_page = next;
            self.render_current_pdf_page();
        }
    }

    /// 선택된 파일이 이미지면 텍스처를 만든다 (한 번만).
    fn ensure_texture(&mut self, ctx: &egui::Context) {
        let Some((w, h, rgba)) = &self.preview.rgba else {
            return;
        };
        let path = self.preview.path.clone();
        if self.texture.is_some() && self.texture_for == path {
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([*w, *h], rgba);
        let tex = ctx.load_texture(
            path.as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "preview".to_string()),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.texture = Some(tex);
        self.texture_for = path;
    }

    /// 이미지 미리보기에서 이전/다음 이미지로 이동한다.
    fn step_image(&mut self, dir: i32) {
        let Some(cur) = self.selected.clone() else {
            return;
        };
        let siblings = sibling_images(&cur);
        if siblings.is_empty() {
            return;
        }
        let pos = siblings.iter().position(|p| *p == cur).unwrap_or(0);
        let next = if dir > 0 {
            (pos + 1) % siblings.len()
        } else {
            (pos + siblings.len() - 1) % siblings.len()
        };
        let next_path = siblings[next].clone();
        self.browse_to(next_path);
        self.slideshow_last = Instant::now();
    }

    /// 미리보기 안에서 다른 파일로 넘어간다 (이전/다음, 썸네일).
    fn browse_to(&mut self, path: PathBuf) {
        self.panels[self.active_panel].follow(&path);
        self.select_file(path);
    }

    /// 검색 결과 클릭: 폴더면 0번 패널로 이동, 파일이면 선택 + 부모 폴더를 0번 패널에.
    /// 검색 결과로 간다: 사용 중인 패널이 그 폴더로 이동하고 파일을 고른다.
    /// 검색에 드라이브를 넣거나 빼고 다시 색인한다.
    fn set_index_drive(&mut self, root: PathBuf, on: bool) {
        self.index_drives.retain(|p| *p != root);
        if on {
            self.index_drives.push(root);
        }
        let file = self.cache_file.with_file_name(DRIVES_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&self.index_drives)));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("검색 드라이브 저장 실패: {e}"));
        }
        self.reindex();
    }

    /// 색인을 처음부터 다시 읽는다. 끝날 때까지는 기존 색인으로 검색된다.
    fn reindex(&mut self) {
        self.index_rx = indexer::start_indexing(self.home.clone(), self.index_drives.clone(), self.excluded.clone());
        self.scan_seen.clear();
        self.indexing_done = false;
    }

    fn set_show_hidden(&mut self, on: bool) {
        self.show_hidden = on;
        for p in self.panels.iter_mut() {
            p.show_hidden = on;
            p.refresh();
        }
        let file = self.cache_file.with_file_name(HIDDEN_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "show" } else { "hide" }));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("보기 설정 저장 실패: {e}"));
        }
    }

    /// 목록에서 이 줄을 선택 색으로 칠할지.
    fn row_highlighted(&self, idx: usize, path: &std::path::Path) -> bool {
        let alt = if self.compare_on() { self.alt.selected.as_deref() } else { None };
        let selection = &self.panels[idx].selection;
        if !selection.is_empty() {
            // 고른 것이 있으면 그것만 칠한다. 미리보기에 남은 파일까지 칠하면 두 곳이 선택된 듯 보인다.
            return selection.iter().any(|p| p == path);
        }
        self.selected.as_deref() == Some(path) || alt == Some(path)
    }

    /// 색인에서 이 경로가 빠져야 하는지 (홈과 추가 드라이브 기준).
    fn is_excluded(&self, path: &std::path::Path) -> bool {
        let root = if path.starts_with(&self.home) {
            self.home.as_path()
        } else {
            self.index_drives.iter().find(|r| path.starts_with(r)).map_or(self.home.as_path(), |r| r.as_path())
        };
        indexer::excluded(&self.excluded, root, path)
    }

    /// 지금 색인에서 제외 대상을 바로 걷어낸다.
    fn drop_excluded(&mut self) {
        if self.excluded.is_empty() {
            return;
        }
        let gone: HashSet<PathBuf> = self.index.iter().filter(|p| self.is_excluded(p)).cloned().collect();
        if gone.is_empty() {
            return;
        }
        self.index.retain(|p| !gone.contains(p));
        self.index_set.retain(|p| !gone.contains(p));
        self.index_meta.retain(|p, _| !gone.contains(p));
        self.indexed_count = self.index.len();
        self.recompute_search();
    }

    /// 검색에서 뺄 폴더를 넣거나 뺀다.
    fn set_excluded(&mut self, rule: &str, on: bool) {
        let rule = rule.trim().trim_matches('"').to_string();
        if rule.is_empty() {
            return;
        }
        self.excluded.retain(|r| !r.eq_ignore_ascii_case(&rule));
        if on {
            self.excluded.push(rule);
        }
        let lines: Vec<PathBuf> = self.excluded.iter().map(PathBuf::from).collect();
        let file = self.cache_file.with_file_name(EXCLUDED_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&lines)));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("제외 폴더 저장 실패: {e}"));
        }
        self.drop_excluded();
        self.reindex();
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        egui::Window::new("설정")
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [(SettingsTab::General, "일반"), (SettingsTab::View, "보기"), (SettingsTab::Search, "검색")] {
                        ui.selectable_value(&mut self.settings_tab, tab, label);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .max_height((ctx.screen_rect().height() - 180.0).max(200.0))
                    .show(ui, |ui| match self.settings_tab {
                        SettingsTab::General => self.settings_general(ui),
                        SettingsTab::View => self.settings_view(ui),
                        SettingsTab::Search => self.settings_search(ui),
                    });
            });
        self.show_settings = open;
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.label("테마");
        ui.horizontal(|ui| {
            let current = ctx.options(|o| o.theme_preference);
            for (label, value) in [
                ("시스템", egui::ThemePreference::System),
                ("라이트", egui::ThemePreference::Light),
                ("다크", egui::ThemePreference::Dark),
            ] {
                if ui.selectable_label(current == value, label).clicked() {
                    self.set_theme(&ctx, value);
                }
            }
        });
        ui.add_space(6.0);
        let mut restore = self.restore_tabs;
        if ui
            .checkbox(&mut restore, "시작할 때 이전 탭 복원")
            .on_hover_text("끄면 항상 '내 PC'에서 시작합니다")
            .changed()
        {
            self.set_restore_tabs(restore);
        }
    }

    fn settings_view(&mut self, ui: &mut egui::Ui) {
        ui.label("화면 분할");
        ui.horizontal(|ui| {
            for n in 1..=4 {
                if ui.selectable_label(self.panel_count == n, n.to_string()).clicked() {
                    self.set_panel_count(n);
                }
            }
        });
        ui.label("미리보기 위치");
        ui.horizontal(|ui| {
            for (label, pos) in [("오른쪽", PreviewPos::Right), ("아래", PreviewPos::Bottom), ("끄기", PreviewPos::Off)] {
                if ui.selectable_label(self.preview_pos == pos, label).clicked() {
                    self.set_preview_pos(pos);
                }
            }
        });
        let mut pinned = self.info_pinned;
        if ui.checkbox(&mut pinned, "미리보기 상세 정보를 항상 펼쳐 두기").changed() {
            self.set_info_pinned(pinned);
            if !pinned {
                self.info_open = false;
            }
        }
        let mut hidden = self.show_hidden;
        if ui.checkbox(&mut hidden, "숨김·시스템 파일 보기").changed() {
            self.set_show_hidden(hidden);
        }
        ui.add_space(6.0);
        ui.label(format!("목록 크기 {:.0}%  (Ctrl+휠)", self.row_scale * 100.0));
        ui.add(egui::Slider::new(&mut self.row_scale, views::MIN_SCALE..=views::MAX_SCALE).show_value(false));
    }

    fn settings_search(&mut self, ui: &mut egui::Ui) {
        ui.strong("검색할 곳");
        ui.label("사용자 폴더는 항상 포함합니다. 더 넣을 드라이브를 고르세요.");
        for d in mypc::drives() {
            if !matches!(d.kind, mypc::DriveKind::Local | mypc::DriveKind::Removable) {
                continue;
            }
            let mut on = self.index_drives.contains(&d.root);
            if ui.checkbox(&mut on, d.display_name()).changed() {
                self.set_index_drive(d.root.clone(), on);
            }
        }
        ui.horizontal(|ui| {
            if ui.button("지금 다시 색인").clicked() {
                self.reindex();
            }
            let state = if self.indexing_done { "색인 완료" } else { "색인 중…" };
            ui.label(format!("{state} · {}개", self.indexed_count));
        });
        ui.label(egui::RichText::new("추가한 드라이브의 변경은 다시 색인할 때 반영됩니다.").weak().small());

        ui.separator();
        ui.strong("검색에서 뺄 폴더");
        ui.label("폴더 이름(예: backup)이나 전체 경로를 넣습니다.");
        let mut remove = None;
        for rule in &self.excluded {
            ui.horizontal(|ui| {
                if ui.small_button("×").on_hover_text("다시 검색에 넣기").clicked() {
                    remove = Some(rule.clone());
                }
                ui.label(rule);
            });
        }
        if let Some(rule) = remove {
            self.set_excluded(&rule, false);
        }
        let mut add = None;
        ui.horizontal(|ui| {
            let resp = ui.add(egui::TextEdit::singleline(&mut self.exclude_input).desired_width(260.0));
            self.exclude_box_id = Some(resp.id);
            let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("추가").clicked() || entered {
                add = Some(std::mem::take(&mut self.exclude_input));
            }
            if ui.button("폴더 고르기…").clicked() {
                add = rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
            }
        });
        if let Some(rule) = add {
            self.set_excluded(&rule, true);
        }
        ui.add_space(6.0);
        ui.collapsing("항상 빼는 폴더 (프로그램이 쉬지 않고 쓰는 곳)", |ui| {
            ui.label(egui::RichText::new(indexer::SKIP_DIRS.join(", ")).weak());
            ui.label(egui::RichText::new("추가 드라이브에서는 맨 위의 Windows 폴더도 뺍니다.").weak());
        });
    }

    fn open_find(&mut self) {
        self.find.open = true;
        self.find.focus = true;
        if self.find.view.0 == 0.0 {
            self.find.view = (1.0, 28.0, 0.0);
        }
    }

    /// 검색 창 결과를 다시 만든다. 크기·날짜는 색인에 있는 값을 써서 디스크를 읽지 않는다.
    fn refresh_find(&mut self) {
        self.find.key = (self.find.query.clone(), self.index.len());
        let q = search::Query::new(&self.find.query);
        let mut out = Vec::new();
        if !q.is_empty() {
            for p in &self.index {
                if out.len() >= FIND_LIMIT {
                    break;
                }
                if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| q.matches(n)) {
                    let (len, secs, _) = self.index_meta.get(p).copied().unwrap_or((0, 0, 0));
                    out.push((p.clone(), len, secs));
                }
            }
        }
        self.find.results = out;
        self.sort_find();
        self.find.sel = 0;
    }

    fn sort_find(&mut self) {
        let Some((key, asc)) = self.find.sort else { return };
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        self.find.results.sort_by(|a, b| {
            let o = match key {
                panel::SortKey::Name => name(&a.0).cmp(&name(&b.0)),
                panel::SortKey::Size => a.1.cmp(&b.1),
                panel::SortKey::Date => a.2.cmp(&b.2),
                // 여기서 Kind 자리는 "폴더" 열이다.
                panel::SortKey::Kind => a.0.parent().cmp(&b.0.parent()),
            };
            if asc { o } else { o.reverse() }
        });
    }

    fn set_find_sort(&mut self, key: panel::SortKey) {
        let asc = !matches!(self.find.sort, Some((k, true)) if k == key);
        self.find.sort = Some((key, asc));
        self.sort_find();
    }

    /// 검색 창에서 고른 것을 탐색기에서 연다 (검색 창은 그대로 둔다).
    fn find_jump(&mut self, ctx: &egui::Context, i: usize) {
        if let Some(path) = self.find.results.get(i).map(|r| r.0.clone()) {
            self.open_search_result(path);
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
    }

    fn find_pick(&mut self, i: usize) {
        self.find.sel = i;
        if let Some(p) = self.find.results.get(i).map(|r| r.0.clone()) {
            if p.is_file() {
                self.select_file(p);
            }
        }
    }

    fn show_find_window(&mut self, ctx: &egui::Context) {
        if !self.find.open {
            return;
        }
        let builder = egui::ViewportBuilder::default()
            .with_title("검색 — R.S AllDir")
            .with_inner_size([1040.0, 640.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("find_window"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new("검색")
                    .open(&mut open)
                    .default_size([1000.0, 560.0])
                    .show(ctx, |ui| self.find_ui(ui));
                self.find.open &= open;
            } else {
                egui::CentralPanel::default().show(ctx, |ui| self.find_ui(ui));
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.find.open = false;
                }
            }
        });
    }

    fn find_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let none = egui::Modifiers::NONE;
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::Enter),
                i.consume_key(none, egui::Key::Escape),
            )
        });
        if esc {
            self.find.open = false;
            return;
        }
        let mut jump = None;
        ui.horizontal(|ui| {
            ui.label("🔍");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.find.query)
                    .hint_text("이름, *.pdf, ext:jpg;png")
                    .desired_width(360.0),
            );
            self.find_box_id = Some(resp.id);
            if std::mem::take(&mut self.find.focus) {
                resp.request_focus();
            }
            let n = self.find.results.len();
            let more = if n >= FIND_LIMIT { " 이상" } else { "" };
            ui.label(format!("{n}개{more}"));
            let has = self.find.results.get(self.find.sel).is_some();
            if ui.add_enabled(has, egui::Button::new("폴더로 이동")).clicked() {
                jump = Some(self.find.sel);
            }
            if ui.add_enabled(has, egui::Button::new("열기")).clicked() {
                if let Some(p) = self.find.results.get(self.find.sel).map(|r| r.0.clone()) {
                    self.open_file(p);
                }
            }
        });
        if self.find.key != (self.find.query.clone(), self.index.len()) {
            self.refresh_find();
        }
        if (up || down) && !self.find.results.is_empty() {
            let last = self.find.results.len() - 1;
            let next = if down { (self.find.sel + 1).min(last) } else { self.find.sel.saturating_sub(1) };
            self.find.scroll = true;
            self.find_pick(next);
        }
        if enter && !self.find.results.is_empty() {
            jump = Some(self.find.sel);
        }
        ui.separator();

        egui::SidePanel::right("find_preview")
            .resizable(true)
            .default_width(380.0)
            .width_range(240.0..=640.0)
            .show_inside(ui, |ui| {
                // 내용이 패널 크기를 바꾸지 못하게 자식 영역에 그린다 (preview_panel_body 참고).
                let rect = ui.available_rect_before_wrap();
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                let mut view = self.find.view;
                let swap = |app: &mut App, v: &mut (f32, f32, f32)| {
                    std::mem::swap(&mut app.shown_scale, &mut v.0);
                    std::mem::swap(&mut app.info_h, &mut v.1);
                    std::mem::swap(&mut app.last_preview_h, &mut v.2);
                };
                swap(self, &mut view);
                egui::ScrollArea::vertical()
                    .id_salt("find_preview_scroll")
                    .auto_shrink(false)
                    .show(&mut child, |ui| self.preview_ui(ui, "미리보기"));
                swap(self, &mut view);
                self.find.view = view;
                ui.allocate_rect(rect, egui::Sense::hover());
            });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            if let Some(i) = self.find_table(ui) {
                jump = Some(i);
            }
        });
        if let Some(i) = jump {
            self.find_jump(&ctx, i);
        }
    }

    /// 결과 표. 두 번 누른 줄을 돌려준다.
    fn find_table(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let width = ui.available_width();
        let (size_w, date_w) = (80.0, 130.0);
        let name_w = ((width - size_w - date_w) * 0.4).max(120.0);
        let dir_w = (width - size_w - date_w - name_w - 12.0).max(80.0);
        let columns = [
            (panel::SortKey::Name, "이름", name_w),
            (panel::SortKey::Kind, "폴더", dir_w),
            (panel::SortKey::Size, "크기", size_w),
            (panel::SortKey::Date, "수정일", date_w),
        ];
        let mut sort = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (key, text, w) in columns {
                let mark = match self.find.sort {
                    Some((k, asc)) if k == key => if asc { " ▲" } else { " ▼" },
                    _ => "",
                };
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::click());
                ui.painter_at(rect).text(
                    rect.left_center() + egui::vec2(4.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{text}{mark}"),
                    egui::TextStyle::Small.resolve(ui.style()),
                    ui.visuals().weak_text_color(),
                );
                if resp.clicked() {
                    sort = Some(key);
                }
            }
        });
        if let Some(key) = sort {
            self.set_find_sort(key);
        }
        let row_h = 22.0;
        let step = row_h + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical().id_salt("find_results").auto_shrink(false);
        if std::mem::take(&mut self.find.scroll) {
            // 방향키로 고른 줄이 보이게 한다.
            let view = ui.available_height();
            area = area.vertical_scroll_offset((self.find.sel as f32 * step - view / 2.0).max(0.0));
        }
        let mut picked = None;
        let mut jump = None;
        area.show_rows(ui, row_h, self.find.results.len(), |ui, range| {
            for i in range {
                let (path, len, secs) = &self.find.results[i];
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::click());
                if i == self.find.sel {
                    ui.painter().rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                }
                let color = if i == self.find.sel { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                let date = chrono::DateTime::from_timestamp(*secs as i64, 0)
                    .filter(|_| *secs > 0)
                    .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default();
                let cells = [
                    path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    path.parent().map(display_path).unwrap_or_default(),
                    human_size(*len),
                    date,
                ];
                let mut x = rect.left();
                for ((_, _, w), text) in columns.iter().zip(cells) {
                    let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w - 6.0, row_h));
                    ui.painter_at(cell).text(
                        cell.left_center() + egui::vec2(4.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::TextStyle::Body.resolve(ui.style()),
                        color,
                    );
                    x += *w;
                }
                if resp.double_clicked() {
                    jump = Some(i);
                } else if resp.clicked() {
                    picked = Some(i);
                }
            }
        });
        if let Some(i) = picked {
            self.find_pick(i);
        }
        jump
    }

    fn open_search_result(&mut self, path: PathBuf) {
        let idx = self.active_panel.min(self.panel_count.saturating_sub(1));
        self.active_panel = idx;
        for p in self.panels.iter_mut() {
            p.clear_selection();
        }
        if path.is_dir() {
            self.panels[idx].go_to(&path);
        } else {
            if let Some(parent) = path.parent() {
                self.panels[idx].go_to(parent);
            }
            self.panels[idx].follow(&path);
            self.select_file(path);
        }
    }

    /// 빠른 검색의 키 처리: ↑↓ 고르기(미리보기가 따라온다), Enter 이동, Esc 닫기.
    fn quick_search_keys(&mut self, ctx: &egui::Context) {
        let cmd = egui::Modifiers::COMMAND;
        if ctx.input_mut(|i| i.consume_key(cmd, egui::Key::P)) {
            self.search_open = true;
            self.search_focus = true;
        }
        if !self.search_open {
            return;
        }
        let none = egui::Modifiers::NONE;
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::Enter),
                i.consume_key(none, egui::Key::Escape),
            )
        });
        let last = self.cached_results.len().saturating_sub(1);
        if up || down {
            self.search_sel = if down { (self.search_sel + 1).min(last) } else { self.search_sel.saturating_sub(1) };
            self.search_scroll = true;
            if let Some(p) = self.cached_results.get(self.search_sel).cloned() {
                if p.is_file() {
                    self.select_file(p);
                }
            }
        }
        if enter {
            if let Some(p) = self.cached_results.get(self.search_sel).cloned() {
                self.close_quick_search(ctx);
                self.open_search_result(p);
            }
        }
        if esc {
            self.close_quick_search(ctx);
        }
    }

    fn close_quick_search(&mut self, ctx: &egui::Context) {
        self.search_open = false;
        if let Some(id) = self.search_box_id {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// 검색창 아래에 겹쳐 뜨는 결과 목록 (패널을 밀지 않는다).
    fn quick_search_ui(&mut self, ctx: &egui::Context, anchor: egui::Rect) {
        if !self.search_open || self.query.trim().is_empty() {
            return;
        }
        let mut picked: Option<PathBuf> = None;
        let width = anchor.width().max(620.0).min(ctx.screen_rect().width() - anchor.left() - 12.0);
        let area = egui::Area::new(egui::Id::new("quick_search"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    let n = self.cached_results.len();
                    ui.label(egui::RichText::new(format!("{n}개 (최대 200개) · ↑↓ 고르기 · Enter 이동 · Esc 닫기")).weak().small());
                    egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (i, p) in self.cached_results.iter().enumerate() {
                            let name = p.file_name().unwrap_or_default().to_string_lossy();
                            let dir = p.parent().map(display_path).unwrap_or_default();
                            let resp = ui
                                .horizontal(|ui| {
                                    let r = ui.selectable_label(i == self.search_sel, name);
                                    ui.add(egui::Label::new(egui::RichText::new(dir).weak().small()).truncate());
                                    r
                                })
                                .inner;
                            if i == self.search_sel && self.search_scroll {
                                resp.scroll_to_me(None);
                            }
                            if resp.clicked() {
                                picked = Some(p.clone());
                            }
                        }
                    });
                });
            });
        self.search_scroll = false;
        if let Some(p) = picked {
            self.close_quick_search(ctx);
            self.open_search_result(p);
            return;
        }
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
        if outside {
            self.search_open = false;
        }
    }

    // --- 3단계: 파일 작업 후 패널/인덱스 갱신 ---

    fn refresh_all_panels(&mut self) {
        for p in self.panels.iter_mut() {
            p.refresh();
        }
    }

    /// 인덱스에서 경로(폴더면 하위 포함)를 제거한다.
    fn update_index_remove(&mut self, path: &std::path::Path) {
        self.index.retain(|p| p != path && !p.starts_with(path));
        self.index_set.retain(|p| p != path && !p.starts_with(path));
        self.index_meta.retain(|p, _| p != path && !p.starts_with(path));
        self.indexed_count = self.index.len();
        self.cached_query.clear(); // 다음 drain/recompute에서 다시 계산
        self.recompute_search();
    }

    /// 인덱스에 경로를 추가한다. 폴더면 안의 파일까지 다시 스캔한다.
    fn update_index_add(&mut self, path: &std::path::Path) {
        if path.is_dir() {
            let walker = walkdir::WalkDir::new(path)
                .follow_links(false)
                .max_depth(8)
                .into_iter();
            for entry in walker.flatten() {
                let p = entry.path().to_path_buf();
                if self.index_set.insert(p.clone()) {
                    if let Some(m) = meta_of(&p) {
                        self.index_meta.insert(p.clone(), m);
                    }
                    self.index.push(p);
                }
            }
        } else if path.exists() && self.index_set.insert(path.to_path_buf()) {
            if let Some(m) = meta_of(path) {
                self.index_meta.insert(path.to_path_buf(), m);
            }
            self.index.push(path.to_path_buf());
        }
        self.indexed_count = self.index.len();
        self.cached_query.clear();
        self.recompute_search();
    }

    /// 현재 파일 작업 대상: 활성 패널에서 선택해 보이는 항목들.
    /// 메뉴·우클릭 메뉴·단축키가 함께 쓰는 편집 명령이 지금 가능한지.
    fn edit_enabled(&self, cmd: EditCmd) -> bool {
        let n = self.selection_paths().len();
        match cmd {
            EditCmd::Copy | EditCmd::Cut | EditCmd::Delete => n > 0,
            EditCmd::Rename => n == 1,
            EditCmd::Paste | EditCmd::SelectAll => true,
        }
    }

    fn run_edit(&mut self, ctx: &egui::Context, cmd: EditCmd) {
        match cmd {
            EditCmd::Copy => self.set_clipboard(ctx, ClipboardKind::Copy),
            EditCmd::Cut => self.set_clipboard(ctx, ClipboardKind::Cut),
            EditCmd::Paste => self.do_paste(),
            EditCmd::Delete => {
                let targets = self.selection_paths();
                if !targets.is_empty() {
                    self.confirm_delete = targets;
                }
            }
            EditCmd::Rename => {
                let targets = self.selection_paths();
                if targets.len() > 1 {
                    self.fileop_msg = Some(
                        "여러 개를 선택했을 때는 이름 변경을 할 수 없습니다. 하나만 선택하세요.".to_string(),
                    );
                } else if let Some(sel) = targets.into_iter().next() {
                    self.rename_text = sel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.rename_target = Some(sel);
                }
            }
            EditCmd::SelectAll => {
                let i = self.active_panel;
                self.panels[i].select_all();
                if let Some(first) = self.panels[i].selection.first().cloned() {
                    if !first.is_dir() {
                        self.select_in_panel(i, first);
                    }
                }
            }
        }
    }

    /// 파일을 Windows에 연결된 기본 프로그램으로 연다. 압축 파일 안의 파일은 임시 폴더에 풀어서 연다.
    fn open_file(&mut self, path: PathBuf) {
        let target = if let Some((zip, inner)) = archive::split(&path) {
            let dir = std::env::temp_dir().join(format!("rs-alldir-open-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.fileop_msg = Some(format!("임시 폴더를 만들 수 없습니다: {e}"));
                return;
            }
            match archive::extract_to(&zip, &inner, &dir) {
                Ok(p) => p,
                Err(e) => {
                    self.fileop_msg = Some(format!("열 수 없습니다: {e}"));
                    return;
                }
            }
        } else {
            path
        };
        self.last_opened = Some(target.clone());
        #[cfg(not(test))]
        if let Err(e) = std::process::Command::new("explorer.exe").arg(&target).spawn() {
            self.fileop_msg = Some(format!("열 수 없습니다: {e}"));
        }
    }

    /// 주소창 아래 빠른 이동 목록을 연다.
    fn open_path_popup(&mut self, idx: usize) {
        self.path_popup = Some((idx, quick_places()));
    }

    /// ▼ 버튼: 목록이 열려 있으면 닫고, 아니면 연다.
    fn toggle_path_popup(&mut self, idx: usize) {
        if self.path_popup.as_ref().is_some_and(|(o, _)| *o == idx) {
            self.path_popup = None;
        } else {
            self.open_path_popup(idx);
        }
    }

    fn add_favorite(&mut self, path: PathBuf) {
        if is_my_pc(&path) || self.favorites.contains(&path) {
            return;
        }
        self.favorites.push(path);
        self.save_favorites();
    }

    fn remove_favorite(&mut self, path: &std::path::Path) {
        self.favorites.retain(|p| p != path);
        self.save_favorites();
    }

    fn save_favorites(&mut self) {
        let file = self.cache_file.with_file_name(FAVORITES_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&self.favorites)));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("즐겨찾기 저장 실패: {e}"));
        }
    }

    fn choose_place(&mut self, idx: usize, path: PathBuf) {
        self.active_panel = idx;
        self.panels[idx].go_to(&path);
        self.path_popup = None;
    }

    fn path_popup_ui(&mut self, ctx: &egui::Context, idx: usize, anchor: egui::Rect) {
        let Some((owner, places)) = self.path_popup.clone() else { return };
        if owner != idx {
            return;
        }
        let here = self.panels[idx].current_dir.clone();
        let favorites = self.favorites.clone();
        let mut chosen: Option<PathBuf> = None;
        let mut add = false;
        let mut remove: Option<PathBuf> = None;
        let area = egui::Area::new(egui::Id::new(("path_popup", idx)))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 2.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(anchor.width().max(240.0));
                    let max_h = (ctx.screen_rect().bottom() - anchor.bottom() - 40.0).max(160.0);
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                        ui.label(egui::RichText::new("즐겨찾기").weak().small());
                        for path in &favorites {
                            ui.horizontal(|ui| {
                                if ui.small_button("×").on_hover_text("즐겨찾기에서 빼기").clicked() {
                                    remove = Some(path.clone());
                                }
                                let name = path.file_name().map_or_else(|| display_path(path), |n| n.to_string_lossy().into_owned());
                                if ui.selectable_label(*path == here, name).on_hover_text(display_path(path)).clicked() {
                                    chosen = Some(path.clone());
                                }
                            });
                        }
                        if !is_my_pc(&here) && !favorites.contains(&here) && ui.button("★ 현재 폴더를 즐겨찾기에 추가").clicked() {
                            add = true;
                        }
                        ui.separator();
                        for (name, path) in &places {
                            if ui.selectable_label(*path == here, name).clicked() {
                                chosen = Some(path.clone());
                            }
                        }
                    });
                });
            });
        if add {
            self.add_favorite(here);
        }
        if let Some(p) = remove {
            self.remove_favorite(&p);
        }
        if let Some(p) = chosen {
            self.choose_place(idx, p);
            return;
        }
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
        if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.path_popup = None;
        }
    }

    fn selection_paths(&self) -> Vec<PathBuf> {
        // 내 PC의 드라이브는 복사·삭제 같은 파일 작업의 대상이 될 수 없다.
        if self.panels[self.active_panel].is_my_pc() {
            return Vec::new();
        }
        self.panels[self.active_panel].selection.clone()
    }

    /// 보기 설정이 바뀌었으면 저장한다 (휠로 계속 돌리는 동안은 0.5초에 한 번만).
    fn save_views_if_changed(&mut self, ctx: &egui::Context) {
        let sorts = std::array::from_fn(|i| (self.panels[i].sort_key, self.panels[i].sort_asc));
        let text = views::serialize(self.row_scale, &self.view_memory, &sorts);
        if text == self.saved_views_text {
            return;
        }
        if self.last_views_save.elapsed() < Duration::from_millis(500) {
            ctx.request_repaint_after(Duration::from_millis(550));
            return;
        }
        let file = self.cache_file.with_file_name(VIEWS_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, &text));
        match written {
            Ok(()) => self.saved_views_text = text,
            Err(e) => self.fileop_msg = Some(format!("보기 설정 저장 실패: {e}")),
        }
        self.last_views_save = Instant::now();
    }

    /// 사용자가 직접 썸네일 보기를 켜고 끈다 (그 폴더에서는 계속 기억한다).
    fn set_thumbs(&mut self, idx: usize, on: bool) {
        self.panels[idx].thumbs = on;
        self.view_memory.insert(self.panels[idx].current_dir.clone(), on);
    }

    /// 폴더가 바뀐 패널의 보기 방식을 정한다: 기억해 둔 값 > 사진 폴더 여부.
    fn sync_views(&mut self) {
        for idx in 0..self.panels.len().min(4) {
            let dir = self.panels[idx].current_dir.clone();
            if self.seen_dir[idx].as_ref() == Some(&dir) {
                continue;
            }
            self.seen_dir[idx] = Some(dir.clone());
            self.panels[idx].thumbs = match self.view_memory.get(&dir) {
                Some(v) => *v,
                None => !self.panels[idx].is_my_pc() && panel::looks_like_photo_folder(&self.panels[idx].entries),
            };
        }
    }

    /// 썸네일 보기에서 한 줄의 높이.
    fn row_h_for(&self, idx: usize) -> f32 {
        let base = ROW_HEIGHT * self.row_scale;
        if self.panels[idx].thumbs {
            base.max(THUMB_ROW_H * self.row_scale.max(1.0))
        } else {
            base
        }
    }

    /// PageUp/PageDown으로 넘길 행 수 (마지막으로 그린 목록 높이 기준).
    fn page_rows(&self) -> usize {
        let h = self.view_h[self.active_panel.min(3)];
        ((h / (self.row_h_for(self.active_panel.min(3)) + 6.0)) as usize).saturating_sub(1).max(1)
    }

    /// 암호가 필요한 압축 파일을 보고 있는 패널이 있으면 암호 창을 연다.
    fn check_password_prompt(&mut self) {
        if self.pw_prompt.is_some() {
            return;
        }
        for i in 0..self.panel_count {
            let Some(err) = self.panels[i].archive_error.clone() else { continue };
            if !archive::is_password_error(&err) {
                continue;
            }
            if let Some((zip, _)) = archive::split(&self.panels[i].current_dir) {
                self.pw_prompt = Some(PwPrompt { zip, input: String::new(), wrong: err == archive::PW_WRONG, retry: None });
                return;
            }
        }
    }

    /// 입력한 암호를 적용하고 목록을 다시 읽는다.
    fn submit_password(&mut self) {
        let Some(p) = self.pw_prompt.take() else { return };
        archive::set_password(&p.zip, &p.input);
        self.refresh_all_panels();
        if let Some((srcs, dest)) = p.retry {
            self.extract_paths(srcs, dest);
        }
    }

    /// 암호 입력을 취소한다: 그 압축 파일을 보던 패널은 압축 파일이 있는 폴더로 나온다.
    fn cancel_password(&mut self) {
        let Some(p) = self.pw_prompt.take() else { return };
        archive::clear_password(&p.zip);
        let up = p.zip.parent().map(|d| d.to_path_buf());
        for panel in self.panels.iter_mut() {
            if archive::split(&panel.current_dir).is_some_and(|(z, _)| z == p.zip) {
                if let Some(up) = &up {
                    panel.go_to(up);
                }
            }
        }
    }

    /// 압축 풀기 목적지 폴더. `src`는 압축 파일 자신이거나 그 안의 항목이다.
    fn extract_dest(&self, idx: usize, to: ExtractTo, src: &std::path::Path) -> Option<PathBuf> {
        match to {
            ExtractTo::Here => match archive::split(src) {
                Some((zip, _)) => zip.parent().map(|d| d.to_path_buf()),
                None => src.parent().map(|d| d.to_path_buf()),
            },
            ExtractTo::OtherPanel => {
                if self.panel_count < 2 {
                    return None;
                }
                let dir = &self.panels[(idx + 1) % self.panel_count].current_dir;
                dir.is_dir().then(|| dir.clone())
            }
            ExtractTo::Pick => rfd::FileDialog::new().pick_folder(),
        }
    }

    /// 압축 파일 안의 항목(또는 압축 파일 전체)을 `dest`에 푼다. 암호가 필요하면 먼저 묻고 이어서 푼다.
    fn extract_paths(&mut self, srcs: Vec<PathBuf>, dest: PathBuf) {
        if self.refuse_my_pc(&dest) {
            return;
        }
        let mut ok = 0usize;
        for src in &srcs {
            match copy_to(src, &dest) {
                Ok(new_path) => {
                    ok += 1;
                    self.update_index_add(&new_path);
                }
                Err(e) if archive::is_password_error(&e) => {
                    if let Some((zip, _)) = archive::split(src) {
                        self.pw_prompt = Some(PwPrompt {
                            zip,
                            input: String::new(),
                            wrong: e == archive::PW_WRONG,
                            retry: Some((srcs.clone(), dest.clone())),
                        });
                    }
                    self.fileop_msg = Some(e);
                    self.refresh_all_panels();
                    return;
                }
                Err(e) => {
                    self.fileop_msg = Some(format!("압축 풀기 실패: {e}"));
                    self.refresh_all_panels();
                    return;
                }
            }
        }
        self.fileop_msg = Some(format!("압축 풀기 완료: {ok}개 → {}", dest.display()));
        self.refresh_all_panels();
    }

    /// 붙여넣기·복사·이동의 목적지가 "내 PC"이면 안내만 하고 true를 돌려준다.
    fn refuse_my_pc(&mut self, dest: &std::path::Path) -> bool {
        if archive::split(dest).is_some() {
            self.fileop_msg = Some("압축 파일 안에는 파일을 둘 수 없습니다 (읽기 전용).".to_string());
            return true;
        }
        if is_my_pc(dest) {
            self.fileop_msg = Some("내 PC에는 파일을 둘 수 없습니다. 드라이브나 폴더를 먼저 여세요.".to_string());
            true
        } else {
            false
        }
    }

    /// 붙여넣기 위치: 활성 패널이 보고 있는 폴더.
    fn paste_dest_dir(&self) -> PathBuf {
        self.panels[self.active_panel].current_dir.clone()
    }

    /// 앱 클립보드에 담는다. OS 클립보드에도 경로 글자를 넣어야
    /// Ctrl+V 때 egui가 Paste 이벤트를 보낸다.
    fn set_clipboard(&mut self, ctx: &egui::Context, kind: ClipboardKind) {
        let srcs = self.selection_paths();
        if srcs.is_empty() {
            return;
        }
        ctx.copy_text(
            srcs.iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\n"),
        );
        let verb = if kind == ClipboardKind::Copy { "복사" } else { "잘라냈" };
        self.fileop_msg = Some(if kind == ClipboardKind::Copy {
            format!("{verb}했습니다: {}개", srcs.len())
        } else {
            format!("{verb}습니다: {}개", srcs.len())
        });
        self.clipboard = Some(ClipboardItem { kind, srcs });
    }

    /// 선택한 파일들(하나 또는 여러 개)을 대상 폴더로 복사한다.
    fn do_copy_to(&mut self, dest_dir: PathBuf) {
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let targets = self.selection_paths();
        if targets.is_empty() {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        for src in &targets {
            match copy_to(src, &dest_dir) {
                Ok(new_path) => {
                    ok += 1;
                    self.update_index_add(&new_path);
                }
                Err(e) => errs.push(e),
            }
        }
        self.fileop_msg = Some(if errs.is_empty() {
            format!("복사 완료: {}개 → {}", ok, dest_dir.display())
        } else {
            format!("복사 완료: {}개, 실패 {}개 — {}", ok, errs.len(), errs[0])
        });
        self.refresh_all_panels();
    }

    /// 선택한 파일들(하나 또는 여러 개)을 대상 폴더로 이동한다.
    fn do_move_to(&mut self, dest_dir: PathBuf) {
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let targets = self.selection_paths();
        if targets.is_empty() {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for src in &targets {
            if src.parent() == Some(dest_dir.as_path()) {
                errs.push(format!("같은 폴더: {}", src.display()));
                continue;
            }
            match move_to(src, &dest_dir) {
                Ok(new_path) => {
                    ok += 1;
                    moved.push((src.clone(), new_path));
                }
                Err(e) => errs.push(e),
            }
        }
        for (src, new_path) in &moved {
            self.update_index_remove(src);
            self.update_index_add(new_path);
        }
        self.fileop_msg = Some(if errs.is_empty() {
            format!("이동 완료: {}개 → {}", ok, dest_dir.display())
        } else {
            format!("이동 완료: {}개, 실패 {}개 — {}", ok, errs.len(), errs[0])
        });
        self.clear_selection_paths(&targets);
        self.refresh_all_panels();
        if moved.len() == 1 {
            let new_path = moved[0].1.clone();
            self.select_file(new_path);
        }
    }

    /// 선택 목록에서 지정한 경로들을 빼고, 미리보기 선택도 정리한다.
    fn clear_selection_paths(&mut self, paths: &[PathBuf]) {
        for p in self.panels.iter_mut() {
            p.selection.retain(|s| !paths.contains(s));
        }
        if let Some(sel) = &self.selected {
            if paths.contains(sel) {
                self.selected = None;
                self.preview = PreviewData::default();
                self.texture = None;
                self.texture_for = None;
            }
        }
    }

    /// 클립보드 붙여넣기: 복사면 복사, 잘라내기면 이동. 대상은 선택 파일의 부모 폴더.
    /// 클립보드에 여러 개가 있으면 전부 붙여넣는다.
    fn do_paste(&mut self) {
        let Some(cb) = self.clipboard.clone() else {
            self.fileop_msg = Some("붙여넣을 파일이 없습니다 (먼저 Ctrl+C / Ctrl+X).".to_string());
            return;
        };
        let dest_dir = self.paste_dest_dir();
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        match cb.kind {
            ClipboardKind::Copy => {
                for src in &cb.srcs {
                    match copy_to(src, &dest_dir) {
                        Ok(new_path) => {
                            ok += 1;
                            self.update_index_add(&new_path);
                        }
                        Err(e) => errs.push(e),
                    }
                }
                self.fileop_msg = Some(if errs.is_empty() {
                    format!("붙여넣기(복사) 완료: {}개", ok)
                } else {
                    format!("붙여넣기(복사) 완료: {}개, 실패 {}개 — {}", ok, errs.len(), errs[0])
                });
                self.refresh_all_panels();
            }
            ClipboardKind::Cut => {
                let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
                for src in &cb.srcs {
                    if src.parent() == Some(dest_dir.as_path()) {
                        errs.push(format!("같은 폴더: {}", src.display()));
                        continue;
                    }
                    match move_to(src, &dest_dir) {
                        Ok(new_path) => {
                            ok += 1;
                            moved.push((src.clone(), new_path));
                        }
                        Err(e) => errs.push(e),
                    }
                }
                for (src, new_path) in &moved {
                    self.update_index_remove(src);
                    self.update_index_add(new_path);
                }
                self.fileop_msg = Some(if errs.is_empty() {
                    format!("붙여넣기(이동) 완료: {}개", ok)
                } else {
                    format!("붙여넣기(이동) 완료: {}개, 실패 {}개 — {}", ok, errs.len(), errs[0])
                });
                if errs.is_empty() {
                    self.clipboard = None;
                }
                self.clear_selection_paths(
                    &moved.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
                );
                self.refresh_all_panels();
                if moved.len() == 1 {
                    let new_path = moved[0].1.clone();
                    if self.selected.as_deref() == Some(moved[0].0.as_path()) {
                        self.select_file(new_path);
                    }
                }
            }
        }
    }

    fn do_rename(&mut self) {
        let Some(target) = self.rename_target.clone() else {
            return;
        };
        let new_name = self.rename_text.clone();
        match rename_path(&target, &new_name) {
            Ok(new_path) => {
                self.fileop_msg = Some(format!(
                    "이름 변경 완료: {} → {}",
                    target.display(),
                    new_path.display()
                ));
                self.rename_target = None;
                self.rename_text.clear();
                self.update_index_remove(&target);
                self.update_index_add(&new_path);
                self.refresh_all_panels();
                if self.selected.as_deref() == Some(target.as_path()) {
                    self.select_file(new_path);
                }
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

    /// 삭제 확인 창의 대상에 `delete`를 적용한다.
    /// 성공한 것은 바로 목록에서 빼고, 실패한 것만 확인 창에 남긴다.
    fn delete_confirmed(&mut self, delete: fn(&std::path::Path) -> Result<(), String>) {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        let mut first_err = None;
        for t in std::mem::take(&mut self.confirm_delete) {
            match delete(&t) {
                Ok(()) => done.push(t),
                Err(e) => {
                    first_err.get_or_insert(e);
                    failed.push(t);
                }
            }
        }
        self.fileop_msg = Some(match first_err {
            None => format!("삭제했습니다: {}개", done.len()),
            Some(e) => format!("삭제 {}개, 실패 {}개 — {e}", done.len(), failed.len()),
        });
        self.after_delete(&done);
        self.confirm_delete = failed;
    }

    /// 삭제 완료 후 공통 정리 (패널/인덱스 갱신, 선택 해제).
    fn after_delete(&mut self, paths: &[PathBuf]) {
        for p in paths {
            self.update_index_remove(p);
        }
        self.refresh_all_panels();
        self.clear_selection_paths(paths);
    }

    /// 단축키 처리. 검색창 등 텍스트 입력에 포커스가 있으면 건드리지 않는다.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // 입력칸이나 대화창이 열려 있으면 파일 작업 단축키를 쓰지 않는다.
        // 진단용: 환경변수 RS_ALLDIR_KEYLOG가 있으면 키 입력과 단축키 차단 여부를 기록한다.
        if std::env::var_os("RS_ALLDIR_KEYLOG").is_some() {
            let blocked = (
                ctx.memory(|m| m.focused()),
                self.search_box_id,
                self.rename_target.is_some(),
                !self.confirm_delete.is_empty(),
            );
            let keys: Vec<String> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)))
                    .map(|e| format!("{e:?}"))
                    .collect()
            });
            if !keys.is_empty() {
                use std::io::Write;
                let file = self.cache_file.with_file_name("keys.log");
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
                    let _ = writeln!(f, "{keys:?} focused/search/rename/delete={blocked:?}");
                }
            }
        }
        // 버튼을 클릭해도 포커스가 잡히므로, 검색창·주소창에 글자를 입력 중일 때만 막는다.
        if ctx.memory(|m| m.focused()).is_some_and(|f| {
            self.search_box_id == Some(f) || self.exclude_box_id == Some(f) || self.find_box_id == Some(f) || self.path_box_ids.contains(&Some(f))
        })
            || self.rename_target.is_some()
            || self.pw_prompt.is_some()
            || !self.confirm_delete.is_empty()
        {
            return;
        }
        #[derive(Debug)]
        enum Act {
            Delete,
            Rename,
            Copy,
            Cut,
            Paste,
            SelectAll,
            NewTab,
            CloseTab,
            NextTab,
            PrevTab,
            /// 방향키 등으로 행 이동: (칸 수, Shift)
            Move(isize, bool),
            OpenCursor,
            GoUpDir,
        }
        // egui-winit은 Ctrl+C/X/V를 Key가 아니라 Copy/Cut/Paste 이벤트로 보낸다.
        // Windows의 Shift+Delete도 Cut으로 오므로 삭제로 돌린다.
        let act = ctx.input(|i| {
            let clip = i.events.iter().find_map(|e| match e {
                egui::Event::Copy => Some(Act::Copy),
                egui::Event::Cut if i.modifiers.shift && !i.modifiers.command => Some(Act::Delete),
                egui::Event::Cut => Some(Act::Cut),
                egui::Event::Paste(_) => Some(Act::Paste),
                _ => None,
            });
            clip.or_else(|| {
                // 방향키·Home/End·PageUp/Down: 행 이동 (Ctrl/Alt와 함께면 다른 단축키)
                if !i.modifiers.command && !i.modifiers.alt {
                    let page = self.page_rows() as isize;
                    let mut delta = 0isize;
                    let mut any = false;
                    for e in &i.events {
                        if let egui::Event::Key { key, pressed: true, .. } = e {
                            let d = match key {
                                egui::Key::ArrowDown => 1,
                                egui::Key::ArrowUp => -1,
                                egui::Key::PageDown => page,
                                egui::Key::PageUp => -page,
                                egui::Key::End => isize::MAX / 2,
                                egui::Key::Home => isize::MIN / 2,
                                _ => continue,
                            };
                            any = true;
                            delta = delta.saturating_add(d);
                        }
                    }
                    if any {
                        return Some(Act::Move(delta, i.modifiers.shift));
                    }
                    if i.key_pressed(egui::Key::Enter) {
                        return Some(Act::OpenCursor);
                    }
                    if i.key_pressed(egui::Key::Backspace) {
                        return Some(Act::GoUpDir);
                    }
                }
                if i.key_pressed(egui::Key::Delete) {
                    Some(Act::Delete)
                } else if i.key_pressed(egui::Key::F2) {
                    Some(Act::Rename)
                } else if i.modifiers.command && i.key_pressed(egui::Key::A) {
                    Some(Act::SelectAll)
                } else if i.modifiers.command && i.key_pressed(egui::Key::T) {
                    Some(Act::NewTab)
                } else if i.modifiers.command && i.key_pressed(egui::Key::W) {
                    Some(Act::CloseTab)
                } else if i.modifiers.command
                    && (i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::PageDown))
                {
                    Some(if i.modifiers.shift && i.key_pressed(egui::Key::Tab) { Act::PrevTab } else { Act::NextTab })
                } else if i.modifiers.command && i.key_pressed(egui::Key::PageUp) {
                    Some(Act::PrevTab)
                } else {
                    None
                }
            })
        });
        if std::env::var_os("RS_ALLDIR_KEYLOG").is_some() && ctx.input(|i| !i.events.is_empty()) {
            use std::io::Write;
            let (cmd, t_down) = ctx.input(|i| (i.modifiers.command, i.key_pressed(egui::Key::T)));
            let line = format!(
                "  -> act={act:?} command={cmd} key_pressed(T)={t_down} active_panel={} tabs={:?}",
                self.active_panel,
                self.tabs.iter().map(|t| t.dirs.len()).collect::<Vec<_>>()
            );
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.cache_file.with_file_name("keys.log"))
            {
                let _ = writeln!(f, "{line}");
            }
        }
        match act {
            Some(Act::SelectAll) => {
                // 활성 패널의 모든 항목을 선택한다.
                self.panels[self.active_panel].select_all();
                if let Some(first) = self.panels[self.active_panel]
                    .selection
                    .first()
                    .cloned()
                {
                    if !first.is_dir() {
                        self.select_file(first);
                    }
                }
            }
            Some(Act::Delete) => {
                let targets = self.selection_paths();
                if !targets.is_empty() {
                    self.confirm_delete = targets;
                }
            }
            Some(Act::Rename) => self.run_edit(ctx, EditCmd::Rename),
            Some(Act::Copy) => self.set_clipboard(ctx, ClipboardKind::Copy),
            Some(Act::Cut) => self.set_clipboard(ctx, ClipboardKind::Cut),
            Some(Act::Paste) => self.do_paste(),
            Some(Act::NewTab) => {
                let i = self.active_panel;
                self.tabs[i].open(&mut self.panels[i], my_pc());
            }
            Some(Act::CloseTab) => {
                let i = self.active_panel;
                let current = self.tabs[i].active;
                self.tabs[i].close(&mut self.panels[i], current);
            }
            Some(Act::Move(delta, extend)) => {
                let i = self.active_panel;
                if let Some(row) = self.panels[i].move_cursor(delta, extend) {
                    self.scroll_to[i] = Some(row);
                    for (k, p) in self.panels.iter_mut().enumerate() {
                        if k != i {
                            p.clear_selection();
                        }
                    }
                    let entry = self.panels[i].entries[row].clone();
                    if !extend {
                        if entry.is_dir {
                            self.clear_preview_in_panel(i);
                        } else {
                            self.select_in_panel(i, entry.path);
                        }
                    }
                }
            }
            Some(Act::OpenCursor) => {
                let i = self.active_panel;
                if let Some(e) = self.panels[i].cursor_entry().cloned() {
                    if let Some(target) = open_target(&e.path, e.is_dir) {
                        self.panels[i].go_to(&target);
                    } else {
                        self.open_file(e.path.clone());
                    }
                }
            }
            Some(Act::GoUpDir) => {
                let i = self.active_panel;
                self.panels[i].go_up();
            }
            Some(Act::NextTab) => {
                let i = self.active_panel;
                self.tabs[i].cycle(&mut self.panels[i], 1);
            }
            Some(Act::PrevTab) => {
                let i = self.active_panel;
                self.tabs[i].cycle(&mut self.panels[i], -1);
            }
            None => {}
        }
    }

    /// 패널 위의 탭 줄: 클릭 전환, `×`/휠 클릭 닫기, `+` 새 탭.
    fn tab_bar(&mut self, ui: &mut egui::Ui, idx: usize) {
        self.tabs[idx].sync(&self.panels[idx]);
        let (mut switch, mut close, mut add) = (None, None, false);
        egui::ScrollArea::horizontal()
            .id_salt(("tab_bar", idx))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    panel_badge(ui, idx + 1, self.active_panel == idx);
                    let tabs = &self.tabs[idx];
                    for (i, dir) in tabs.dirs.iter().enumerate() {
                        let name = if is_my_pc(dir) {
                            "내 PC".into()
                        } else if let Some((zip, inner)) = archive::split(dir) {
                            let last = inner.rsplit('/').next().filter(|n| !n.is_empty());
                            match last {
                                Some(n) => n.to_string().into(),
                                None => zip.file_name().unwrap_or(zip.as_os_str()).to_string_lossy().into_owned().into(),
                            }
                        } else {
                            dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy()
                        };
                        let short: String = name.chars().take(14).collect();
                        let resp = ui
                            .selectable_label(i == tabs.active, short)
                            .on_hover_text(display_path(dir));
                        if resp.clicked() {
                            switch = Some(i);
                        }
                        if resp.middle_clicked() {
                            close = Some(i);
                        }
                        if tabs.dirs.len() > 1 && ui.small_button("×").clicked() {
                            close = Some(i);
                        }
                    }
                    add = ui.small_button("+").on_hover_text("새 탭 (Ctrl+T)").clicked();
                });
            });
        if switch.is_some() || close.is_some() || add {
            self.active_panel = idx;
        }
        let (tabs, panel) = (&mut self.tabs[idx], &mut self.panels[idx]);
        if let Some(i) = close {
            tabs.close(panel, i);
        } else if let Some(i) = switch {
            tabs.switch(panel, i);
        } else if add {
            tabs.open(panel, my_pc()); // 새 탭은 내 PC에서 시작한다
        }
    }

    /// 4단계: Ctrl/Shift 다중 선택 + 드래그 시작 + 드롭 대상 하이라이트.
    fn panel_ui(&mut self, ui: &mut egui::Ui, idx: usize) -> Option<PanelAction> {
        let mut action: Option<PanelAction> = None;
        let hover_drop = self.drag_hover_panel == Some(idx) && self.drag.is_some();
        let active = self.active_panel == idx;
        let mut frame = egui::Frame::group(ui.style())
            .corner_radius(8.0_f32)
            .inner_margin(egui::Margin::same(8));
        if active {
            frame = frame.stroke(egui::Stroke::new(1.5_f32, ui.visuals().selection.bg_fill));
        }
        let group_resp = frame.show(ui, |ui| {
            self.tab_bar(ui, idx);
            // 한 줄: 주소창, ▼(즐겨찾기·드라이브 목록), 상위, 새로고침
            ui.horizontal(|ui| {
                // 버튼을 오른쪽부터 놓고 남는 폭을 모두 주소창에 준다.
                let resp = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("⟳").on_hover_text("새로고침").clicked() {
                            self.panels[idx].refresh();
                        }
                        if ui.small_button("▲").on_hover_text("상위 폴더").clicked() {
                            action = Some(PanelAction::GoUp(idx));
                        }
                        let drop = ui.small_button("▼").on_hover_text("즐겨찾기 · 폴더 · 드라이브");
                        if drop.clicked() {
                            self.toggle_path_popup(idx);
                        }
                        let editing = self.path_box_ids[idx]
                            .is_some_and(|id| ui.memory(|m| m.has_focus(id)));
                        if !editing {
                            self.path_text[idx] = display_path(&self.panels[idx].current_dir);
                        }
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.path_text[idx])
                                .desired_width(f32::INFINITY),
                        );
                        self.path_popup_ui(ui.ctx(), idx, resp.rect.union(drop.rect));
                        resp
                    })
                    .inner;
                self.path_box_ids[idx] = Some(resp.id);
                if resp.gained_focus() {
                    // 주소창은 눌렀을 때 전체가 선택돼야 바로 덮어쓸 수 있다.
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                        let end = self.path_text[idx].chars().count();
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(end),
                        )));
                        state.store(ui.ctx(), resp.id);
                    }
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    match resolve_dir_input(&self.path_text[idx]) {
                        Some(dir) => {
                            self.active_panel = idx;
                            self.panels[idx].go_to(&dir);
                        }
                        None => {
                            self.fileop_msg =
                                Some(format!("폴더를 찾을 수 없습니다: {}", self.path_text[idx].trim()));
                        }
                    }
                    self.path_text[idx] = display_path(&self.panels[idx].current_dir);
                }
            });
            ui.separator();
            if self.panels[idx].is_my_pc() {
                // 내 PC의 드라이브 용량 두 칸이 무엇인지 알려 준다.
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
                let font = egui::TextStyle::Small.resolve(ui.style());
                let weak = ui.visuals().weak_text_color();
                let y = rect.center().y;
                let right = rect.right() - 8.0;
                let p = ui.painter();
                p.text(egui::pos2(rect.left() + 8.0, y), egui::Align2::LEFT_CENTER, "이름", font.clone(), weak);
                p.text(egui::pos2(rect.right() - PC_COLS + 8.0, y), egui::Align2::LEFT_CENTER, "종류", font.clone(), weak);
                p.text(egui::pos2(right - 90.0, y), egui::Align2::RIGHT_CENTER, "전체 크기", font.clone(), weak);
                p.text(egui::pos2(right, y), egui::Align2::RIGHT_CENTER, "사용 가능", font, weak);
            }
            if !self.panels[idx].is_my_pc() {
                // 열 머리글: 누르면 그 기준으로 정렬, 다시 누르면 내림차순.
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
                let (key, asc) = (self.panels[idx].sort_key, self.panels[idx].sort_asc);
                let arrow = |k: panel::SortKey| if key == k { if asc { " ▲" } else { " ▼" } } else { "" };
                let cols = [
                    (panel::SortKey::Name, "이름", egui::Align2::LEFT_CENTER, rect.left() + 8.0),
                    (panel::SortKey::Size, "크기", egui::Align2::RIGHT_CENTER, rect.right() - 8.0 - DATE_COL),
                    (panel::SortKey::Date, "수정일", egui::Align2::RIGHT_CENTER, rect.right() - 8.0),
                ];
                for (k, text, align, x) in cols {
                    let label = format!("{text}{}", arrow(k));
                    let font = egui::TextStyle::Small.resolve(ui.style());
                    let color = if key == k { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                    let galley = ui.painter().layout_no_wrap(label, font, color);
                    let size = galley.size();
                    let pos = align.align_size_within_rect(size, egui::Rect::from_center_size(egui::pos2(x, rect.center().y), egui::Vec2::ZERO)
                        .expand2(egui::vec2(0.0, 0.0)));
                    let hit = egui::Rect::from_min_size(pos.min, size).expand(3.0);
                    let r = ui.interact(hit, ui.id().with(("sort", idx, text)), egui::Sense::click());
                    ui.painter().galley(pos.min, galley, color);
                    if r.clicked() {
                        self.active_panel = idx;
                        self.panels[idx].set_sort(k);
                    }
                    r.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
            }
            // 보이는 행만 그린다 (수천 개짜리 폴더에서도 가볍게).
            let row_total = self.panels[idx].entries.len();
            let row_h = self.row_h_for(idx);
            let thumbs_on = self.panels[idx].thumbs && !self.panels[idx].is_my_pc();
            let row_h = if thumbs_on { row_h } else { ROW_HEIGHT * self.row_scale };
            let step = row_h + ui.spacing().item_spacing.y;
            self.view_h[idx] = ui.available_height();
            let mut area = egui::ScrollArea::vertical()
                .id_salt(("panel_list", idx))
                // 창 높이가 남는 만큼 목록을 늘린다.
                .max_height(ui.available_height())
                .auto_shrink([false, false]);
            if let Some(row) = self.scroll_to[idx].take() {
                // 방향키로 옮긴 행이 화면 밖이면 보이는 곳까지만 스크롤한다.
                let (top, off, h) = (row as f32 * step, self.scroll_off[idx], self.view_h[idx]);
                let want = if top < off {
                    top
                } else if top + row_h > off + h {
                    top + row_h - h
                } else {
                    off
                };
                area = area.vertical_scroll_offset(want.max(0.0));
            }
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("thumb_row_h"), if thumbs_on { row_h } else { 0.0_f32 }));
            let scrolled = area
                .show_rows(ui, row_h, row_total, |ui, range| {
                    for row_no in range {
                        let Some(entry) = self.panels[idx].entries.get(row_no).cloned() else {
                            continue;
                        };
                        let label = entry.name.clone();
                        let is_sel = self.row_highlighted(idx, &entry.path);
                        if entry.is_header() {
                            paint_section_header(ui, &entry.name);
                            continue;
                        }
                        let reserved = if matches!(entry.pc, Some(panel::PcRow::Item { .. })) {
                            PC_COLS
                        } else {
                            SIZE_COL + DATE_COL
                        };
                        let resp = entry_row(ui, is_sel, label, reserved);
                        paint_row_columns(ui, &resp, row_no, is_sel, &entry);
                        if thumbs_on && !entry.is_dir && is_image_path(&entry.path) && ui.is_rect_visible(resp.rect) {
                            // 화면에 보이는 줄만 썸네일을 만든다.
                            self.thumb_cache.request(&entry.path);
                            let box_rect = egui::Rect::from_min_size(
                                resp.rect.left_top() + egui::vec2(4.0, 3.0),
                                egui::vec2(row_h - 6.0, row_h - 6.0),
                            );
                            match self.thumb_cache.textures.get(&entry.path) {
                                Some(tex) => {
                                    let ts = tex.size_vec2();
                                    let k = (box_rect.width() / ts.x).min(box_rect.height() / ts.y);
                                    let r = egui::Rect::from_center_size(box_rect.center(), ts * k);
                                    ui.painter().image(
                                        tex.id(),
                                        r,
                                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                        egui::Color32::WHITE,
                                    );
                                }
                                None => {
                                    ui.painter().rect_filled(box_rect, 3.0, ui.visuals().faint_bg_color);
                                }
                            }
                        }
                        // 우클릭: 압축 파일 풀기 / 압축 파일 안에서 꺼내기
                        if resp.secondary_clicked() && !self.panels[idx].selection.contains(&entry.path) {
                            self.active_panel = idx;
                            self.panels[idx].click_select(&entry.path, false, false);
                        }
                        let is_arc_file = !entry.is_dir && archive::is_archive_file(&entry.path);
                        let inside_arc = self.panels[idx].is_archive();
                        let can_other = self.panel_count >= 2;
                        let mut picked: Option<ExtractTo> = None;
                        let mut edit: Option<EditCmd> = None;
                        let enabled = |c| {
                            if c == EditCmd::Paste || c == EditCmd::SelectAll {
                                true
                            } else {
                                self.panels[idx].selection.iter().any(|_| true)
                                    && (c != EditCmd::Rename || self.panels[idx].selection.len() == 1)
                                    && !self.panels[idx].is_my_pc()
                            }
                        };
                        let on: Vec<bool> = [EditCmd::Copy, EditCmd::Cut, EditCmd::Paste, EditCmd::Rename, EditCmd::Delete, EditCmd::SelectAll]
                            .into_iter()
                            .map(enabled)
                            .collect();
                        resp.context_menu(|ui| {
                            if is_arc_file || inside_arc {
                                let (here, other, pick) = if is_arc_file {
                                    ("여기에 압축 풀기", "다른 패널에 압축 풀기", "폴더를 골라 압축 풀기…")
                                } else {
                                    ("압축 파일 옆 폴더로 꺼내기", "다른 패널로 꺼내기", "폴더를 골라 꺼내기…")
                                };
                                if ui.button(here).clicked() {
                                    picked = Some(ExtractTo::Here);
                                }
                                if ui.add_enabled(can_other, egui::Button::new(other)).clicked() {
                                    picked = Some(ExtractTo::OtherPanel);
                                }
                                if ui.button(pick).clicked() {
                                    picked = Some(ExtractTo::Pick);
                                }
                                ui.separator();
                            }
                            for (i, (cmd, label)) in [
                                (EditCmd::Copy, "복사"),
                                (EditCmd::Cut, "잘라내기"),
                                (EditCmd::Paste, "붙여넣기"),
                                (EditCmd::Rename, "이름 변경"),
                                (EditCmd::Delete, "삭제"),
                                (EditCmd::SelectAll, "모두 선택"),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                if i == 3 || i == 5 {
                                    ui.separator();
                                }
                                if ui.add_enabled(on[i], egui::Button::new(label)).clicked() {
                                    edit = Some(cmd);
                                }
                            }
                            if picked.is_some() || edit.is_some() {
                                ui.close();
                            }
                        });
                        if let Some(cmd) = edit {
                            self.active_panel = idx;
                            self.run_edit(ui.ctx(), cmd);
                        }
                        if let Some(to) = picked {
                            let srcs: Vec<PathBuf> = if is_arc_file {
                                vec![archive::join(&entry.path, "")]
                            } else if self.panels[idx].selection.contains(&entry.path) {
                                self.panels[idx].selection.clone()
                            } else {
                                vec![entry.path.clone()]
                            };
                            action = Some(PanelAction::Extract(idx, srcs, to, entry.path.clone()));
                        }
                        if resp.clicked() {
                            self.active_panel = idx;
                            // 다른 패널의 선택은 비운다 (작업 대상이 헷갈리지 않게).
                            for (i, p) in self.panels.iter_mut().enumerate() {
                                if i != idx {
                                    p.clear_selection();
                                }
                            }
                            let mods = ui.input(|i| i.modifiers);
                            self.panels[idx]
                                .click_select(&entry.path, mods.ctrl, mods.shift);
                            if !entry.is_dir {
                                action = Some(PanelAction::Select(idx, entry.path.clone()));
                            } else if !mods.ctrl && !mods.shift {
                                action = Some(PanelAction::ClearPreview(idx));
                            }
                        }
                        if entry.is_dir && resp.middle_clicked() {
                            self.active_panel = idx;
                            action = Some(PanelAction::OpenTab(idx, entry.path.clone()));
                        }
                        if resp.double_clicked() {
                            if let Some(target) = open_target(&entry.path, entry.is_dir) {
                                action = Some(PanelAction::EnterDir(idx, target));
                            } else {
                                action = Some(PanelAction::OpenFile(idx, entry.path.clone()));
                            }
                        }
                        if resp.drag_started() && self.drag.is_none() && !self.panels[idx].is_my_pc() {
                            self.active_panel = idx;
                            let mods = ui.input(|i| i.modifiers);
                            let paths = if self.panels[idx].selection.contains(&entry.path) {
                                self.panels[idx].selection.clone()
                            } else {
                                self.panels[idx].click_select(&entry.path, false, false);
                                vec![entry.path.clone()]
                            };
                            self.drag = Some(DragState {
                                paths,
                                from_panel: idx,
                                copy: mods.ctrl,
                            });
                        }
                    }
                });
            self.scroll_off[idx] = scrolled.state.offset.y;
        });
        self.panel_rects[idx] = group_resp.response.rect;
        if hover_drop {
            ui.painter().rect_stroke(
                group_resp.response.rect,
                4.0,
                egui::Stroke::new(2.0_f32, ui.visuals().warn_fg_color),
                egui::StrokeKind::Middle,
            );
        }
        action
    }

    /// 4단계: 드래그 중이면 대상 패널을 찾고, 놓으면 이동/복사한다.
    fn handle_drag_drop(&mut self, ctx: &egui::Context) {
        let Some(drag) = &mut self.drag else {
            self.drag_hover_panel = None;
            return;
        };
        // Ctrl을 누른 채 끌면 복사로 바꾼다 (놓기 직전까지 바꿀 수 있다).
        drag.copy = ctx.input(|i| i.modifiers.ctrl);
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let Some(pos) = pointer else {
            return;
        };
        let hover = (0..4).find(|&i| self.panel_rects[i].contains(pos));
        self.drag_hover_panel = hover;
        if !ctx.input(|i| i.pointer.any_released()) {
            ctx.request_repaint();
            return;
        }
        // 포인터를 뗐다: 드래그를 끝낸다.
        let finished = self.drag.take();
        self.drag_hover_panel = None;
        let Some(drag) = finished else {
            return;
        };
        let Some(target) = hover else {
            return; // 패널 밖에서 놓음: 취소
        };
        self.finish_drag(drag, target);
    }

    /// 드래그를 `target` 패널에 놓았을 때의 처리.
    fn finish_drag(&mut self, drag: DragState, target: usize) {
        if target == drag.from_panel {
            return; // 같은 패널: 아무것도 안 한다
        }
        let dest = self.panels[target].current_dir.clone();
        if self.refuse_my_pc(&dest) {
            return;
        }
        // 압축 파일 안의 항목은 옮길 수 없으니, 끌면 항상 복사(꺼내기)다.
        let drag = DragState {
            copy: drag.copy || drag.paths.iter().any(|p| archive::split(p).is_some()),
            ..drag
        };
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        for src in &drag.paths {
            if !drag.copy && src.parent() == Some(dest.as_path()) {
                continue; // 이미 그 폴더에 있다
            }
            let res = if drag.copy {
                copy_to(src, &dest)
            } else {
                move_to(src, &dest)
            };
            match res {
                Ok(new_path) => {
                    ok += 1;
                    if drag.copy {
                        self.update_index_add(&new_path);
                    } else {
                        self.update_index_remove(src);
                        self.update_index_add(&new_path);
                    }
                }
                Err(e) => errs.push(e),
            }
        }
        let verb = if drag.copy { "복사" } else { "이동" };
        self.fileop_msg = Some(if errs.is_empty() {
            format!("드래그 {verb} 완료: {ok}개 → 패널 {}", target + 1)
        } else {
            format!("드래그 {verb} 완료: {ok}개, 실패 {}개 — {}", errs.len(), errs[0])
        });
        self.clear_selection_paths(&drag.paths);
        self.refresh_all_panels();
    }

    /// 4단계: OS 탐색기에서 끌어온 파일을 활성 패널 폴더에 복사한다.
    fn handle_os_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let dest = self.panels[self.active_panel].current_dir.clone();
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        for f in &dropped {
            let Some(src) = &f.path else {
                continue;
            };
            match copy_to(src, &dest) {
                Ok(new_path) => {
                    ok += 1;
                    self.update_index_add(&new_path);
                }
                Err(e) => errs.push(e),
            }
        }
        self.fileop_msg = Some(if errs.is_empty() {
            format!("외부에서 {}개를 가져왔습니다 → 패널 {}", ok, self.active_panel + 1)
        } else {
            format!("외부에서 가져오기: {}개 완료, 실패 {}개 — {}", ok, errs.len(), errs[0])
        });
        self.refresh_all_panels();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.run_frame(ctx);
    }
}

impl App {
    /// 아래쪽 파일 작업 줄: 자주 쓰는 것만 보이고 나머지는 `더 보기`에 둔다.
    /// 맨 위 메뉴 막대: 파일·편집·보기·설정·도움말.
    fn menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("파일", |ui| {
                if ui.add(egui::Button::new("검색 창…").shortcut_text("Ctrl+Shift+F")).clicked() {
                    self.open_find();
                    ui.close();
                }
                if ui.add(egui::Button::new("새 탭").shortcut_text("Ctrl+T")).clicked() {
                    let i = self.active_panel;
                    self.tabs[i].open(&mut self.panels[i], my_pc());
                    ui.close();
                }
                if ui.add(egui::Button::new("탭 닫기").shortcut_text("Ctrl+W")).clicked() {
                    let i = self.active_panel;
                    let current = self.tabs[i].active;
                    self.tabs[i].close(&mut self.panels[i], current);
                    ui.close();
                }
                ui.separator();
                if ui.button("내 PC로 이동").clicked() {
                    let i = self.active_panel;
                    self.panels[i].go_to(&my_pc());
                    ui.close();
                }
                if ui.button("새로고침").clicked() {
                    let i = self.active_panel;
                    self.panels[i].refresh();
                    ui.close();
                }
                ui.separator();
                if ui.button("끝내기").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("편집", |ui| {
                for (cmd, label, key) in [
                    (EditCmd::Copy, "복사", "Ctrl+C"),
                    (EditCmd::Cut, "잘라내기", "Ctrl+X"),
                    (EditCmd::Paste, "붙여넣기", "Ctrl+V"),
                ] {
                    let on = self.edit_enabled(cmd);
                    if ui.add_enabled(on, egui::Button::new(label).shortcut_text(key)).clicked() {
                        self.run_edit(ctx, cmd);
                        ui.close();
                    }
                }
                ui.separator();
                for (cmd, label, key) in [
                    (EditCmd::Rename, "이름 변경", "F2"),
                    (EditCmd::Delete, "삭제", "Delete"),
                    (EditCmd::SelectAll, "모두 선택", "Ctrl+A"),
                ] {
                    let on = self.edit_enabled(cmd);
                    if ui.add_enabled(on, egui::Button::new(label).shortcut_text(key)).clicked() {
                        self.run_edit(ctx, cmd);
                        ui.close();
                    }
                }
                ui.separator();
                let targets = self.selection_paths();
                let to_panel = !targets.is_empty() && self.panel_count > 1;
                ui.horizontal(|ui| {
                    ui.label("대상 패널");
                    egui::ComboBox::from_id_salt("target_panel")
                        .selected_text(format!("패널 {}", self.target_panel + 1))
                        .show_ui(ui, |ui| {
                            for i in 0..self.panel_count {
                                ui.selectable_value(&mut self.target_panel, i, format!("패널 {}", i + 1));
                            }
                        });
                });
                if ui.add_enabled(to_panel, egui::Button::new("대상 패널로 복사")).clicked() {
                    let dest = self.panels[self.target_panel].current_dir.clone();
                    self.do_copy_to(dest);
                    ui.close();
                }
                if ui.add_enabled(to_panel, egui::Button::new("대상 패널로 이동")).clicked() {
                    let dest = self.panels[self.target_panel].current_dir.clone();
                    self.do_move_to(dest);
                    ui.close();
                }
                if ui.add_enabled(!targets.is_empty(), egui::Button::new("폴더를 골라 복사…")).clicked() {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.do_copy_to(folder);
                    }
                }
                if ui.add_enabled(!targets.is_empty(), egui::Button::new("폴더를 골라 이동…")).clicked() {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.do_move_to(folder);
                    }
                }
            });
            ui.menu_button("보기", |ui| {
                ui.label("미리보기");
                ui.horizontal(|ui| {
                    for (label, value) in [("오른쪽", PreviewPos::Right), ("아래", PreviewPos::Bottom), ("끔", PreviewPos::Off)] {
                        if ui.selectable_label(self.preview_pos == value, label).clicked() {
                            self.set_preview_pos(value);
                        }
                    }
                });
                if self.panel_count >= 2 {
                    let mut on = self.compare;
                    if ui.checkbox(&mut on, "좌우 비교").changed() {
                        self.set_compare(on);
                    }
                }
                ui.separator();
                ui.label("정렬 (사용 중인 패널)");
                let ap = self.active_panel.min(self.panels.len() - 1);
                for (k, name) in [
                    (panel::SortKey::Name, "이름"),
                    (panel::SortKey::Size, "크기"),
                    (panel::SortKey::Date, "수정일"),
                    (panel::SortKey::Kind, "종류"),
                ] {
                    let cur = self.panels[ap].sort_key == k;
                    let text = if cur { format!("{name} {}", if self.panels[ap].sort_asc { "▲" } else { "▼" }) } else { name.to_string() };
                    if ui.selectable_label(cur, text).clicked() {
                        self.panels[ap].set_sort(k);
                    }
                }
                ui.separator();
                let mut th = self.panels[ap].thumbs;
                if ui.checkbox(&mut th, "썸네일 보기 (이 폴더는 기억)").changed() {
                    self.set_thumbs(ap, th);
                }
                let mut hidden = self.show_hidden;
                if ui.checkbox(&mut hidden, "숨김·시스템 파일 보기").changed() {
                    self.set_show_hidden(hidden);
                }
                ui.label(format!("목록 크기 {:.0}%  (Ctrl+휠)", self.row_scale * 100.0));
                ui.horizontal(|ui| {
                    for (label, v) in [("작게", 0.85_f32), ("보통", 1.0), ("크게", 1.5), ("아주 크게", 2.1)] {
                        if ui.selectable_label((self.row_scale - v).abs() < 0.01, label).clicked() {
                            self.row_scale = v;
                        }
                    }
                });
                ui.separator();
                ui.label("화면 분할");
                ui.horizontal(|ui| {
                    for n in 1..=4 {
                        if ui.selectable_label(self.panel_count == n, n.to_string()).clicked() {
                            self.set_panel_count(n);
                        }
                    }
                });
            });
            ui.menu_button("설정", |ui| {
                if ui.add(egui::Button::new("설정 열기…").shortcut_text("Ctrl+,")).clicked() {
                    self.show_settings = true;
                    ui.close();
                }
                if ui.button("검색 범위·제외 폴더…").clicked() {
                    self.show_settings = true;
                    self.settings_tab = SettingsTab::Search;
                    ui.close();
                }
            });
            ui.menu_button("도움말", |ui| {
                if ui.button("사용 방법").clicked() {
                    self.show_help = true;
                    ui.close();
                }
                if ui.button("프로그램 정보").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
            if let Some(cb) = &self.clipboard {
                let kind = match cb.kind {
                    ClipboardKind::Copy => "복사",
                    ClipboardKind::Cut => "잘라내기",
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("클립보드({kind}) {}개", cb.srcs.len())).weak());
                });
            }
        });
    }

    /// 도움말·프로그램 정보 창.
    fn info_windows(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new("사용 방법").open(&mut open).collapsible(false).resizable(true).default_width(420.0).show(ctx, |ui| {
            ui.label(egui::RichText::new("선택").strong());
            ui.label("Ctrl+클릭: 하나씩 추가·해제 / Shift+클릭: 범위 선택 / Ctrl+A: 모두 선택");
            ui.label("↑ ↓: 이동 (Shift와 함께면 범위 선택) / Home·End·PageUp·PageDown / Enter: 열기 / Backspace: 상위 폴더");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("파일 작업").strong());
            ui.label("Ctrl+C·X·V: 복사·잘라내기·붙여넣기 / F2: 이름 변경 / Delete: 삭제 / 우클릭: 같은 명령 메뉴");
            ui.label("다른 패널로 끌어놓으면 이동, Ctrl을 누르고 끌면 복사합니다.");
            ui.label("탐색기 등 다른 프로그램에서 파일을 끌어다 놓으면 활성 패널에 복사됩니다.");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("탭과 패널").strong());
            ui.label("Ctrl+T: 새 탭 / Ctrl+W: 탭 닫기 / Ctrl+Tab: 다음 탭 / 폴더를 휠 클릭: 새 탭으로 열기");
            ui.label("보기 메뉴에서 화면 분할(1~4)·미리보기 위치·좌우 비교를 바꿉니다.");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("주소창과 압축 파일").strong());
            ui.label("주소줄 오른쪽 ▼에서 즐겨찾기·내 PC·드라이브를 고르고, 주소줄에는 경로를 직접 입력할 수 있습니다.");
            ui.label("Ctrl+P: 빠른 검색 / Ctrl+Shift+F: 검색 창 / Ctrl+,: 설정");
            ui.label("zip·cbz·7z 파일은 더블클릭으로 열고, 우클릭으로 풀고, 다른 패널로 끌어 꺼냅니다.");
        });
        self.show_help = open;
        let mut open = self.show_about;
        egui::Window::new("프로그램 정보").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading("R.S AllDir");
            ui.label(format!("버전 {}", env!("CARGO_PKG_VERSION")));
            let label = if self.show_history { "버전 기록 닫기" } else { "버전 기록 보기" };
            if ui.button(label).clicked() {
                self.show_history = !self.show_history;
            }
            if self.show_history {
                version_history(ui);
            }
            ui.add_space(4.0);
            ui.label("멀티 패널·탭 파일 탐색기 + 이미지/PDF 미리보기 + 즉시 파일 검색");
            ui.add_space(4.0);
            ui.label("라이선스: MIT + Commons Clause (무료 사용, 판매 금지)");
            ui.label("PDF 표시: PDFium  ·  화면: egui/eframe  ·  압축: zip, 7z");
            ui.label(egui::RichText::new("설정은 사용자 폴더의 앱 데이터에 저장됩니다.").weak());
        });
        self.show_about = open;
    }

    /// 미리보기 영역 (오른쪽 패널 또는 아래쪽에서 그린다).
    /// 확대·축소 버튼: 지금 보이는 배율에서 시작해 맞춤을 끈다.
    fn zoom_step(&mut self, factor: f32) {
        let base = if self.fit { self.shown_scale } else { self.zoom };
        self.zoom = (base * factor).clamp(0.05, 8.0);
        self.fit = false;
    }

    fn toggle_info(&mut self) {
        self.info_open = !self.info_open;
        if !self.info_open && self.info_pinned {
            self.set_info_pinned(false);
        }
    }

    fn set_info_pinned(&mut self, on: bool) {
        self.info_pinned = on;
        if on {
            self.info_open = true;
        }
        let file = self.cache_file.with_file_name(INFO_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "pinned" } else { "folded" }));
        if let Err(e) = written {
            self.fileop_msg = Some(format!("미리보기 설정 저장 실패: {e}"));
        }
    }

    fn preview_area(&mut self, ui: &mut egui::Ui) {
        if self.panel_count >= 2 {
            let mut on = self.compare;
            if ui.checkbox(&mut on, "좌우 비교 (패널 1 ↔ 패널 2)").changed() {
                self.set_compare(on);
            }
        }
        if self.compare_on() {
            ui.columns(2, |cols| {
                self.preview_ui(&mut cols[0], "미리보기 · 왼쪽");
                self.swap_slot();
                self.preview_ui(&mut cols[1], "미리보기 · 오른쪽");
                self.swap_slot();
            });
        } else {
            self.preview_ui(ui, "미리보기");
        }
    }

    /// 미리보기 패널의 안쪽. egui 패널은 내용이 차지한 크기를 그대로 패널 크기로 저장하므로,
    /// 내용은 따로 만든 자식 영역에 그리고 패널에는 받은 영역만 돌려준다.
    /// 그래서 패널 크기는 사용자가 경계를 끌 때(또는 창이 작아질 때)만 바뀐다.
    fn preview_panel_body(&mut self, ui: &mut egui::Ui, scroll_id: &str) {
        let rect = ui.available_rect_before_wrap();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink(false)
            .show(&mut child, |ui| self.preview_area(ui));
        self.last_preview_overflow = (child.min_rect().right() - rect.right()).max(0.0);
        ui.allocate_rect(rect, egui::Sense::hover());
    }

    fn preview_ui(&mut self, ui: &mut egui::Ui, title: &str) {
        let top = ui.cursor().top();
        let prev = self.last_preview_h;
        self.preview_ui_inner(ui, title);
        let mut h = ui.cursor().top() - top;
        // 불러오는 중에는 직전 높이를 유지해 화면이 위아래로 출렁이지 않게 한다.
        if self.preview.loading && h < prev {
            ui.allocate_space(egui::vec2(1.0, prev - h));
            h = prev;
        }
        self.last_preview_h = h;
    }

    fn preview_ui_inner(&mut self, ui: &mut egui::Ui, title: &str) {
        ui.strong(title);
        let Some(sel) = self.selected.clone() else {
            ui.label("파일을 선택하면 여기에 미리보기가 표시됩니다.");
            return;
        };
        let name = sel.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if self.preview.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("불러오는 중… {name}"));
            });
            return;
        }
        ui.add(egui::Label::new(&name).truncate()).on_hover_text(sel.to_string_lossy());
        if is_image_path(&sel) || self.preview.is_pdf {
            self.preview_toolbar(ui);
        }
        if let Some(err) = &self.preview.error {
            ui.colored_label(ui.visuals().error_fg_color, err.clone());
        }

        if !(self.preview.is_image || self.preview.is_pdf) {
            // 일반 파일은 정보가 곧 미리보기라서 접지 않는다.
            if let Ok(md) = std::fs::metadata(&sel) {
                ui.label(format!("크기: {}", human_size(md.len())));
                if let Ok(m) = md.modified() {
                    let dt: chrono::DateTime<chrono::Local> = m.into();
                    ui.label(format!("수정일: {}", dt.format("%Y-%m-%d %H:%M:%S")));
                }
                ui.label(format!("경로: {}", sel.to_string_lossy()));
            }
            return;
        }

        if let Some(err) = &self.preview.pdf_render_error {
            ui.colored_label(ui.visuals().error_fg_color, err.clone());
        }
        // 그림이 남는 높이를 모두 쓰고, 아래에는 접힌 정보 줄(또는 펼친 정보)만 남긴다.
        let area_h = (ui.available_height() - self.info_h - 6.0).max(120.0);
        let dims = self.preview.rgba.as_ref().map(|(w, h, _)| (*w, *h));
        if let (Some(tex), Some((w, h))) = (self.texture.clone(), dims) {
            if self.fit {
                // 세로 스크롤바 자리를 빼고 맞춘다. 작은 그림은 키우지 않는다.
                let avail_w = (ui.available_width() - 14.0).max(40.0);
                let mut s = (avail_w / w as f32).min(1.0);
                // 문서(PDF)는 폭에만 맞춰야 글자가 읽힌다. 그림은 전체가 보이게 맞춘다.
                if self.preview.is_image {
                    s = s.min(area_h / h as f32);
                }
                self.shown_scale = s;
            } else {
                self.shown_scale = self.zoom;
            }
            let size = egui::vec2(w as f32, h as f32) * self.shown_scale;
            let resp = egui::ScrollArea::both()
                .auto_shrink([false, true])
                .max_height(area_h)
                .show(ui, |ui| ui.add(egui::Image::new(&tex).fit_to_exact_size(size).sense(egui::Sense::click())))
                .inner;
            let mut open_it = false;
            let mut toggle = false;
            resp.context_menu(|ui| {
                if ui.button(if self.info_open { "상세 정보 접기" } else { "상세 정보 보기" }).clicked() {
                    toggle = true;
                    ui.close();
                }
                if ui.button("기본 프로그램으로 열기").clicked() {
                    open_it = true;
                    ui.close();
                }
            });
            if toggle {
                self.toggle_info();
            }
            if open_it {
                self.open_file(sel.clone());
            }
        } else if self.preview.pdf_render_error.is_none() && self.preview.error.is_none() {
            ui.label(if self.preview.is_pdf { "PDF 페이지를 렌더링하는 중입니다…" } else { "이미지를 불러오는 중입니다…" });
        }

        let top = ui.cursor().top();
        self.preview_info(ui, &sel, dims);
        self.info_h = ui.cursor().top() - top;
    }

    /// 그림·PDF 위의 도구 한 줄 (좁으면 버튼 단위로 줄이 바뀐다).
    fn preview_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.preview.is_pdf {
                let total = self.preview.pdf.as_ref().map(|i| i.pages).unwrap_or(0);
                if ui.add_enabled(self.pdf_page > 0, egui::Button::new("◀")).on_hover_text("이전 페이지").clicked() {
                    self.step_pdf_page(-1);
                }
                ui.label(format!("{}/{}", self.pdf_page + 1, total));
                let more = total > 0 && self.pdf_page + 1 < total;
                if ui.add_enabled(more, egui::Button::new("▶")).on_hover_text("다음 페이지").clicked() {
                    self.step_pdf_page(1);
                }
            } else {
                if ui.button("◀").on_hover_text("이전 이미지").clicked() {
                    self.step_image(-1);
                }
                if ui.button("▶").on_hover_text("다음 이미지").clicked() {
                    self.step_image(1);
                }
                if ui.button(if self.slideshow_playing { "정지" } else { "슬라이드쇼" }).clicked() {
                    self.slideshow_playing = !self.slideshow_playing;
                    self.slideshow_last = Instant::now();
                }
            }
            if ui.button("−").on_hover_text("축소").clicked() {
                self.zoom_step(0.8);
            }
            ui.label(format!("{:.0}%", self.shown_scale * 100.0));
            if ui.button("+").on_hover_text("확대").clicked() {
                self.zoom_step(1.25);
            }
            if ui.selectable_label(self.fit, "맞춤").on_hover_text("창에 맞춤").clicked() {
                self.fit = true;
            }
            if self.preview.is_pdf {
                let old = self.pdf_dpi;
                ui.menu_button("DPI", |ui| {
                    for dpi in PDF_DPI_OPTIONS {
                        ui.selectable_value(&mut self.pdf_dpi, dpi, format!("{dpi}"));
                    }
                });
                // DPI를 바꾸면 현재 페이지를 다시 렌더링한다.
                if self.pdf_dpi != old {
                    self.render_current_pdf_page();
                }
            } else {
                ui.menu_button(format!("{}초", self.slideshow_interval_secs), |ui| {
                    for s in [1u64, 3, 5, 10] {
                        ui.selectable_value(&mut self.slideshow_interval_secs, s, format!("{s}초"));
                    }
                })
                .response
                .on_hover_text("슬라이드쇼 간격");
            }
        });
    }

    /// 상세 정보: 평소에는 한 줄로 접혀 있고, 고정하면 다음 파일에서도 펼쳐 둔다.
    fn preview_info(&mut self, ui: &mut egui::Ui, sel: &std::path::Path, dims: Option<(usize, usize)>) {
        let summary = match (&self.preview.pdf, dims) {
            (Some(info), _) if self.preview.is_pdf => format!("{}쪽", info.pages),
            (_, Some((w, h))) => format!("{w} × {h}"),
            _ => String::new(),
        };
        ui.horizontal(|ui| {
            let mark = if self.info_open { "▼" } else { "▶" };
            if ui.selectable_label(false, format!("{mark} 상세 정보  {summary}")).clicked() {
                self.toggle_info();
            }
            if self.info_open {
                let mut pinned = self.info_pinned;
                if ui.checkbox(&mut pinned, "고정").on_hover_text("다음 파일에서도 펼쳐 둡니다").changed() {
                    self.set_info_pinned(pinned);
                }
            }
        });
        if !self.info_open {
            return;
        }
        egui::ScrollArea::vertical().id_salt("preview_info").max_height(160.0).show(ui, |ui| {
            ui.label(format!("경로: {}", sel.to_string_lossy()));
            if let Ok(md) = std::fs::metadata(sel) {
                ui.label(format!("크기: {}", human_size(md.len())));
            }
            if let Some((w, h)) = dims {
                if self.preview.is_pdf {
                    ui.label(format!("페이지 이미지: {w} × {h} px ({} DPI)", self.pdf_effective_dpi));
                } else {
                    ui.label(format!("이미지: {w} × {h} px"));
                }
            }
            if let Some(info) = &self.preview.pdf {
                if let Some(t) = &info.title {
                    ui.label(format!("제목: {t}"));
                }
                if let Some(a) = &info.author {
                    ui.label(format!("저자: {a}"));
                }
                ui.label("첫 페이지 텍스트 (일부):");
                if info.first_page_text.trim().is_empty() {
                    ui.label("(텍스트를 추출할 수 없습니다 — 스캔본 PDF일 수 있습니다)");
                } else {
                    ui.label(&info.first_page_text);
                }
            }
        });
    }

    /// 한 프레임 전체 (테스트에서도 같은 경로를 쓰기 위해 `update`에서 분리했다).
    fn run_frame(&mut self, ctx: &egui::Context) {
        // Ctrl+휠: 파일 목록 크기 (이 프로그램은 화면 전체 확대를 쓰지 않는다).
        let z = ctx.input(|i| i.zoom_delta());
        if (z - 1.0).abs() > 1e-4 {
            self.row_scale = (self.row_scale * z).clamp(views::MIN_SCALE, views::MAX_SCALE);
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("row_scale"), self.row_scale));
        self.drain_index();
        self.drain_watch(ctx);
        self.poll_preview(ctx);
        if !self.indexing_done {
            // 인덱싱이 끝날 때까지 계속 다시 그린다.
            ctx.request_repaint();
        }
        self.ensure_texture(ctx);
        if self.compare_on() {
            self.swap_slot();
            self.ensure_texture(ctx);
            self.swap_slot();
        }
        self.thumb_cache.drain(ctx);
        self.thumb_cache.prune(self.panels.iter().flat_map(|p| p.entries.iter().map(|e| &e.path)));
        if self.thumb_cache.has_pending() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        self.sync_views();
        self.save_views_if_changed(ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.show_settings = true;
        }
        let find_keys = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(find_keys, egui::Key::F)) {
            self.open_find();
        }
        self.quick_search_keys(ctx);
        self.handle_shortcuts(ctx);
        self.handle_drag_drop(ctx);
        self.handle_os_dropped_files(ctx);

        // 슬라이드쇼: 간격이 지나면 다음 이미지로.
        if self.slideshow_playing {
            ctx.request_repaint();
            if let Some(sel) = &self.selected {
                if is_image_path(sel)
                    && self.slideshow_last.elapsed()
                        >= Duration::from_secs(self.slideshow_interval_secs)
                {
                    self.step_image(1);
                }
            }
        }

        // --- 상태 표시줄 ---
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.indexing_done {
                    ui.label(format!("인덱싱 완료: {}개 파일", self.indexed_count));
                    if self.indexed_count >= indexer::MAX_INDEXED_FILES {
                        ui.colored_label(ui.visuals().warn_fg_color, "(색인 한도에 닿아 일부는 검색되지 않습니다)");
                    }
                } else if self.cache_loaded_count > 0 {
                    ui.label(format!(
                        "인덱싱 중… {}개 (캐시 {}개로 먼저 검색 가능)",
                        self.indexed_count, self.cache_loaded_count
                    ));
                } else {
                    ui.label(format!("인덱싱 중… {}개", self.indexed_count));
                }
                if let Some(err) = &self.watch_error {
                    ui.separator();
                    ui.colored_label(ui.visuals().error_fg_color, format!("파일 감시 안 됨: {err}"));
                } else if self.watcher.is_some() {
                    ui.separator();
                    if cfg!(windows) {
                        ui.label("파일 감시 중");
                    } else {
                        ui.label(format!("파일 감시 중 (폴더 {}개)", self.watch_dirs));
                    }
                    if !self.pending_watch.is_empty() {
                        ui.label(format!("변경 감지: {}건 묶는 중…", self.pending_watch.len()));
                    }
                }
                ui.separator();
                // 4단계: 다중 선택 개수 표시.
                let multi_n = self.panels[self.active_panel].selection.len();
                if multi_n > 1 {
                    ui.label(format!("선택: {}개", multi_n));
                } else if let Some(sel) = &self.selected {
                    ui.label(format!("선택: {}", sel.to_string_lossy()));
                } else {
                    ui.label("선택된 파일 없음 — 패널에서 파일을 클릭하세요");
                }
                if let Some(msg) = &self.fileop_msg {
                    ui.separator();
                    ui.label(msg.clone());
                }
            });
        });

        // 4단계: 드래그 중이면 커서 옆에 끌고 있는 파일 수를 띄운다.
        if let Some(drag) = &self.drag {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                let verb = if drag.copy { "복사" } else { "이동" };
                let target = self
                    .drag_hover_panel
                    .map(|p| format!(" → 패널 {}", p + 1))
                    .unwrap_or_default();
                egui::Area::new("drag_overlay".into())
                    .fixed_pos(pos + egui::vec2(14.0, 14.0))
                    .show(ctx, |ui| {
                        ui.label(format!("{}개 {} 중…{}", drag.paths.len(), verb, target));
                    });
            }
        }

        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| self.menu_bar(ctx, ui));
        self.info_windows(ctx);
        self.settings_window(ctx);

        if self.preview_pos == PreviewPos::Right {
            let cmp = self.compare_on();
            let pid = if cmp { "preview_panel_cmp2" } else { "preview_panel" };
            let cap = (ctx.screen_rect().width() * 0.6).max(240.0);
            let default_w = if cmp { 760.0_f32.min(ctx.screen_rect().width() * 0.45) } else { 340.0 };
            egui::SidePanel::right(pid)
                .resizable(true)
                .default_width(default_w)
                .min_width(220.0)
                .max_width(cap)
                .show(ctx, |ui| self.preview_panel_body(ui, "preview_scroll"));
        }

        if self.preview_pos == PreviewPos::Bottom {
            egui::TopBottomPanel::bottom("preview_bottom")
                .resizable(true)
                .default_height(300.0)
                .show(ctx, |ui| self.preview_panel_body(ui, "preview_bottom_scroll"));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            // --- Everything식 즉시 검색 ---
            let mut search_rect = egui::Rect::NOTHING;
            ui.horizontal(|ui| {
                ui.label("🔍 검색:");
                let resp = ui
                    .add(egui::TextEdit::singleline(&mut self.query).hint_text("이름, *.pdf, ext:jpg;png"))
                    .on_hover_text("사용자 폴더와 설정에서 고른 드라이브에서 찾습니다. 낱말을 띄어 쓰면 모두 맞는 것만 보입니다.");
                self.search_box_id = Some(resp.id);
                search_rect = resp.rect;
                if std::mem::take(&mut self.search_focus) {
                    resp.request_focus();
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                        let end = self.query.chars().count();
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(end),
                        )));
                        state.store(ui.ctx(), resp.id);
                    }
                }
                if resp.gained_focus() || resp.changed() {
                    self.search_open = true;
                }
                if resp.changed() {
                    self.search_sel = 0;
                    self.recompute_search();
                }
                if ui.button("지우기").clicked() {
                    self.query.clear();
                    self.cached_results.clear();
                }
                ui.label(egui::RichText::new("Ctrl+P").weak());
                if ui
                    .selectable_label(self.preview_pos != PreviewPos::Off, "미리보기")
                    .on_hover_text("끄면 일반 탐색기처럼 파일 목록만 보입니다")
                    .clicked()
                {
                    self.toggle_preview();
                }
            });

            self.quick_search_ui(ui.ctx(), search_rect);

            // --- 파일 패널: 1~3개는 좌우로, 4개는 2x2 ---
            let mut action: Option<PanelAction> = None;
            let count = self.panel_count;
            let cols = if count == 4 { 2 } else { count };
            let rows = count.div_ceil(cols);
            // 남은 높이를 행 수로 나눠 패널이 창을 채우게 한다.
            let row_h = ((ui.available_height() / rows as f32) - 8.0).max(160.0);
            for row in 0..rows {
                // 열 폭은 첫 열을 그리기 전에 정해야 열들이 같아진다.
                let avail = (ui.available_width() - 8.0 * cols as f32) / cols as f32;
                ui.horizontal(|ui| {
                    for col in 0..cols {
                        let idx = row * cols + col;
                        ui.allocate_ui_with_layout(
                            egui::vec2(avail, row_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_min_width(avail);
                                if let Some(a) = self.panel_ui(ui, idx) {
                                    action = Some(a);
                                }
                            },
                        );
                    }
                });
            }
            if let Some(a) = action {
                match a {
                    PanelAction::EnterDir(idx, path) => {
                        self.panels[idx].go_to(&path);
                    }
                    PanelAction::Extract(idx, srcs, to, anchor) => {
                        if let Some(dest) = self.extract_dest(idx, to, &anchor) {
                            self.extract_paths(srcs, dest);
                        } else if to == ExtractTo::OtherPanel {
                            self.fileop_msg = Some("옆 패널이 일반 폴더를 보고 있어야 합니다.".to_string());
                        }
                    }
                    PanelAction::GoUp(idx) => {
                        self.panels[idx].go_up();
                    }
                    PanelAction::OpenTab(idx, path) => {
                        self.tabs[idx].open(&mut self.panels[idx], path);
                    }
                    PanelAction::Select(idx, path) => self.select_in_panel(idx, path),
                    PanelAction::ClearPreview(idx) => self.clear_preview_in_panel(idx),
                    PanelAction::OpenFile(idx, path) => {
                        self.select_in_panel(idx, path.clone());
                        self.open_file(path);
                    }
                }
            }

        });

        // --- 3단계: 삭제 확인 창 (4단계: 여러 개 삭제) ---
        if !self.confirm_delete.is_empty() {
            let targets = self.confirm_delete.clone();
            let mut close = false;
            let mut delete: Option<fn(&std::path::Path) -> Result<(), String>> = None;
            egui::Window::new("삭제 확인")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    if targets.len() == 1 {
                        ui.label(format!("삭제할 파일:\n{}", targets[0].display()));
                    } else {
                        ui.label(format!("삭제할 파일: {}개", targets.len()));
                        for p in targets.iter().take(5) {
                            ui.label(format!("- {}", p.display()));
                        }
                        if targets.len() > 5 {
                            ui.label(format!("…외 {}개", targets.len() - 5));
                        }
                    }
                    ui.label("휴지통으로 보내기를 권장합니다. 영구 삭제는 되돌릴 수 없습니다.");
                    if let Some(msg) = &self.fileop_msg {
                        ui.colored_label(ui.visuals().error_fg_color, msg.clone());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("휴지통으로 보내기").clicked() {
                            delete = Some(delete_to_trash);
                        }
                        if ui.button("영구 삭제").clicked() {
                            delete = Some(delete_permanent);
                        }
                        if ui.button("취소").clicked() {
                            close = true;
                        }
                    });
                });
            if let Some(delete) = delete {
                self.delete_confirmed(delete);
            } else if close {
                self.confirm_delete.clear();
            }
        }

        // --- 압축 파일 암호 창 ---
        self.check_password_prompt();
        if self.pw_prompt.is_some() {
            let mut submit = false;
            let mut cancel = false;
            egui::Window::new("압축 파일 암호")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    let Some(p) = self.pw_prompt.as_mut() else { return };
                    let name = p.zip.file_name().unwrap_or(p.zip.as_os_str()).to_string_lossy().into_owned();
                    ui.label(format!("'{name}' 은(는) 암호가 걸려 있습니다."));
                    if p.wrong {
                        ui.colored_label(ui.visuals().error_fg_color, "암호가 틀렸습니다. 다시 입력하세요.");
                    }
                    let resp = ui.add(egui::TextEdit::singleline(&mut p.input).password(true).hint_text("암호"));
                    if ui.memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("확인").clicked() {
                            submit = true;
                        }
                        if ui.button("취소").clicked() {
                            cancel = true;
                        }
                    });
                });
            if submit {
                self.submit_password();
            } else if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.cancel_password();
            }
        }

        // --- 3단계: 이름 변경 창 ---
        if self.rename_target.is_some() {
            let mut done = false;
            let mut cancel = false;
            egui::Window::new("이름 변경")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("새 이름을 입력하세요. / \\ 문자는 쓸 수 없습니다.");
                    let resp = ui.text_edit_singleline(&mut self.rename_text);
                    if ui.memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        done = true;
                    }
                    if let Some(msg) = &self.fileop_msg {
                        ui.label(msg.clone());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("변경").clicked() {
                            done = true;
                        }
                        if ui.button("취소").clicked() {
                            cancel = true;
                        }
                    });
                });
            if done {
                self.do_rename();
            } else if cancel {
                self.rename_target = None;
                self.rename_text.clear();
            }
        }

        self.save_tabs_if_changed();
        self.save_window_state(ctx);

        self.show_find_window(ctx);
        self.drop_stale_preview();
    }
}

/// 앱 전체의 모양: 붉은 강조색, 넉넉한 간격, 조금 큰 글자.
fn apply_style(ctx: &egui::Context) {
    use egui::{FontId, TextStyle};
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.menu_margin = egui::Margin::same(8);
        let r = egui::CornerRadius::same(6);
        style.visuals.widgets.noninteractive.corner_radius = r;
        style.visuals.widgets.inactive.corner_radius = r;
        style.visuals.widgets.hovered.corner_radius = r;
        style.visuals.widgets.active.corner_radius = r;
        style.visuals.window_corner_radius = egui::CornerRadius::same(10);
        style.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(20.0));
    });
    // 선택·강조 색: 붉은별 느낌의 붉은색 (다크/라이트 각각 읽기 좋은 밝기).
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(150, 38, 48);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 235, 235));
        style.visuals.hyperlink_color = egui::Color32::from_rgb(255, 120, 120);
    });
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(200, 60, 70);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        style.visuals.hyperlink_color = egui::Color32::from_rgb(180, 30, 40);
    });
}

/// 오른쪽 열(크기·수정일)이 차지하는 폭.
/// "내 PC" 항목에서 이름 오른쪽에 비워 둘 너비 (종류·전체 크기·남은 공간).
/// 편집 명령 (메뉴 막대·우클릭 메뉴 공용).
#[derive(Clone, Copy, PartialEq, Debug)]
enum EditCmd {
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    SelectAll,
}

/// 주소창·드라이브 선택 목록에 보여줄 곳: 내 PC, 기본 폴더, 드라이브.
fn quick_places() -> Vec<(String, PathBuf)> {
    let mut v = vec![("내 PC".to_string(), my_pc())];
    v.extend(mypc::known_folders());
    v.extend(mypc::drives().into_iter().map(|d| (d.display_name(), d.root)));
    v
}

const PC_COLS: f32 = 270.0;
/// 썸네일 보기에서 한 줄의 기본 높이.
const THUMB_ROW_H: f32 = 64.0;
const SIZE_COL: f32 = 62.0;
const DATE_COL: f32 = 112.0;
/// 이름 앞의 아이콘 자리.
const ICON_W: f32 = 26.0;
const ROW_HEIGHT: f32 = 24.0;

/// 폴더 이름 색 (테마에 맞춘 호박색).
fn folder_color(visuals: &egui::Visuals) -> egui::Color32 {
    if visuals.dark_mode {
        egui::Color32::from_rgb(240, 190, 90)
    } else {
        egui::Color32::from_rgb(170, 110, 10)
    }
}

/// 패널 목록의 한 줄 (이름 부분). 클릭과 드래그를 모두 감지한다.
/// 목록 확대 배율 (Ctrl+휠). 1.0이 기본.
fn row_scale(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new("row_scale"))).unwrap_or(1.0)
}

fn entry_row(ui: &mut egui::Ui, is_sel: bool, label: String, reserved: f32) -> egui::Response {
    let s = row_scale(ui.ctx());
    let thumb_h: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("thumb_row_h"))).unwrap_or(0.0);
    let row_h = if thumb_h > 0.0 { thumb_h } else { ROW_HEIGHT * s };
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_h),
        egui::Sense::click_and_drag(),
    );
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        if is_sel {
            ui.painter().rect_filled(rect, 4.0, v.selection.bg_fill);
        } else if resp.hovered() {
            // 마우스를 올린 행은 '선택'과 헷갈리지 않게 가는 테두리만 그린다.
            // (휠로 스크롤하면 마우스 자리에 고정된 채 목록이 지나가기 때문이다.)
            ui.painter().rect_stroke(
                rect.shrink(0.5),
                4.0,
                egui::Stroke::new(1.0_f32, v.selection.bg_fill.gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
        }
        let color = if is_sel { v.selection.stroke.color } else { v.text_color() };
        let name_clip = rect.with_max_x((rect.right() - reserved).max(rect.left() + 40.0));
        ui.painter().with_clip_rect(name_clip).text(
            rect.left_center() + egui::vec2(if thumb_h > 0.0 { thumb_h + 6.0 } else { ICON_W * s }, 0.0),
            egui::Align2::LEFT_CENTER,
            label,
            scaled_font(ui, egui::TextStyle::Body, s),
            color,
        );
    }
    resp
}

/// 파일 종류별 아이콘 색 (테마에 맞춰 밝기를 고른다).
fn icon_color(visuals: &egui::Visuals, entry: &panel::Entry) -> egui::Color32 {
    use egui::Color32 as C;
    let dark = visuals.dark_mode;
    if entry.is_dir {
        return folder_color(visuals);
    }
    let ext = entry.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => if dark { C::from_rgb(235, 100, 100) } else { C::from_rgb(190, 40, 40) },
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" => {
            if dark { C::from_rgb(110, 200, 170) } else { C::from_rgb(20, 130, 100) }
        }
        "zip" | "7z" | "rar" | "tar" | "gz" => if dark { C::from_rgb(190, 150, 230) } else { C::from_rgb(110, 70, 170) },
        _ => visuals.weak_text_color(),
    }
}

/// 이름 앞에 폴더/문서 모양 아이콘을 직접 그린다 (글꼴에 없는 이모지를 쓰지 않는다).
/// "내 PC"의 구역 제목 줄 ("폴더(6)" + 이어지는 가는 선).
fn scaled_font(ui: &egui::Ui, style: egui::TextStyle, s: f32) -> egui::FontId {
    let mut f = style.resolve(ui.style());
    f.size *= s;
    f
}

/// 탭 앞의 패널 번호. 사용 중인 패널은 강조색으로 채운다.
fn panel_badge(ui: &mut egui::Ui, number: usize, active: bool) {
    let side = ui.spacing().interact_size.y;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let v = ui.visuals();
    let text = if active {
        ui.painter().rect_filled(rect, 5.0, v.selection.bg_fill);
        v.selection.stroke.color
    } else {
        ui.painter().rect_stroke(rect.shrink(0.5), 5.0, v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
        v.weak_text_color()
    };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, number, egui::TextStyle::Button.resolve(ui.style()), text);
    resp.on_hover_text(if active { "사용 중인 패널" } else { "패널 번호" });
}

/// `CHANGELOG.md`를 실행 파일에 넣어 그대로 보여준다.
fn version_history(ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("version_history").max_height(260.0).show(ui, |ui| {
            for line in include_str!("../CHANGELOG.md").lines().skip(1) {
                if let Some(version) = line.strip_prefix("## ") {
                    ui.add_space(4.0);
                    ui.strong(version);
                } else if let Some(item) = line.strip_prefix("- ") {
                    ui.label(format!("• {item}"));
                }
            }
        });
    });
}

fn paint_section_header(ui: &mut egui::Ui, text: &str) {
    let s = row_scale(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT * s), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let color = ui.visuals().strong_text_color();
    let galley = ui.painter().layout_no_wrap(text.to_string(), scaled_font(ui, egui::TextStyle::Body, s), color);
    let w = galley.size().x;
    let top_left = egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(top_left, galley, color);
    let y = rect.center().y;
    ui.painter().line_segment(
        [egui::pos2(rect.left() + 6.0 + w + 8.0, y), egui::pos2(rect.right() - 6.0, y)],
        egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
}

fn paint_icon(painter: &egui::Painter, row: egui::Rect, entry: &panel::Entry, is_sel: bool) {
    let s = row_scale(painter.ctx());
    paint_icon_at(painter, egui::pos2(row.left() + 13.0 * s, row.center().y), s, entry, is_sel);
}

fn paint_icon_at(painter: &egui::Painter, center: egui::Pos2, s: f32, entry: &panel::Entry, is_sel: bool) {
    let c = painter.ctx().style().visuals.clone();
    let v = |x: f32, y: f32| egui::vec2(x * s, y * s);
    if matches!(entry.pc, Some(panel::PcRow::Item { is_drive: true, .. })) {
        // 드라이브: 납작한 디스크 상자 + 작은 표시등
        let color = if is_sel { c.selection.stroke.color } else { c.weak_text_color() };
        let body = egui::Rect::from_center_size(center, v(17.0, 9.0));
        painter.rect_filled(body, 2.0, color);
        painter.circle_filled(body.right_center() - v(3.5, 0.0), 1.4 * s, c.selection.bg_fill);
        return;
    }
    let color = if is_sel { c.selection.stroke.color } else { icon_color(&c, entry) };
    if entry.is_dir {
        let body = egui::Rect::from_center_size(center + v(0.0, 1.5), v(15.0, 10.0));
        let tab = egui::Rect::from_min_size(body.left_top() - v(0.0, 2.5), v(6.0, 3.0));
        painter.rect_filled(tab, 1.0, color);
        painter.rect_filled(body, 2.0, color);
    } else {
        let page = egui::Rect::from_center_size(center, v(11.0, 14.0));
        painter.rect_stroke(page, 2.0, egui::Stroke::new(1.5_f32 * s, color), egui::StrokeKind::Inside);
        for dy in [-2.5_f32, 0.5, 3.5] {
            painter.line_segment(
                [egui::pos2(page.left() + 2.5 * s, center.y + dy * s), egui::pos2(page.right() - 2.5 * s, center.y + dy * s)],
                egui::Stroke::new(1.0_f32, color),
            );
        }
    }
}

/// 목록 행의 오른쪽 열(크기, 수정일)과 줄무늬를 그린다.
fn paint_row_columns(
    ui: &egui::Ui,
    resp: &egui::Response,
    row_no: usize,
    is_sel: bool,
    entry: &panel::Entry,
) {
    if !ui.is_rect_visible(resp.rect) {
        return;
    }
    let v = ui.visuals();
    if row_no % 2 == 1 && !is_sel && !resp.hovered() {
        ui.painter().rect_filled(resp.rect, 4.0, v.faint_bg_color);
    }
    let weak = if is_sel { v.selection.stroke.color } else { v.weak_text_color() };
    let font = scaled_font(ui, egui::TextStyle::Small, row_scale(ui.ctx()));
    let right = resp.rect.right() - 8.0;
    if let Some(panel::PcRow::Item { kind, total, free, .. }) = &entry.pc {
        let y = resp.rect.center().y;
        let size = |b: &Option<u64>| b.map(human_size).unwrap_or_default();
        ui.painter().text(egui::pos2(resp.rect.right() - PC_COLS + 8.0, y), egui::Align2::LEFT_CENTER, kind, font.clone(), weak);
        ui.painter().text(egui::pos2(right - 90.0, y), egui::Align2::RIGHT_CENTER, size(total), font.clone(), weak);
        ui.painter().text(egui::pos2(right, y), egui::Align2::RIGHT_CENTER, size(free), font, weak);
        paint_icon(ui.painter(), resp.rect, entry, is_sel);
        return;
    }
    if !entry.is_dir {
        ui.painter().text(
            egui::pos2(right - DATE_COL, resp.rect.center().y),
            egui::Align2::RIGHT_CENTER,
            human_size(entry.size),
            font.clone(),
            weak,
        );
    }
    if let Some(m) = &entry.modified {
        ui.painter().text(
            egui::pos2(right, resp.rect.center().y),
            egui::Align2::RIGHT_CENTER,
            m,
            font,
            weak,
        );
    }
    let thumb_h: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("thumb_row_h"))).unwrap_or(0.0);
    if thumb_h > 0.0 && is_image_path(&entry.path) {
        return; // 아이콘 자리에 썸네일을 그린다
    }
    if thumb_h > 0.0 {
        let center = egui::pos2(resp.rect.left() + thumb_h / 2.0, resp.rect.center().y);
        paint_icon_at(ui.painter(), center, thumb_h / 26.0, entry, is_sel);
        return;
    }
    paint_icon(ui.painter(), resp.rect, entry, is_sel);
}

/// 창·작업표시줄에 쓰는 아이콘 (exe 안에 포함된 PNG를 읽는다).
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

/// 그래픽 백엔드를 고른다. 사용자가 `WGPU_BACKEND`로 정했으면 그대로 따르고,
/// 아니면 Windows에서는 DirectX12만 쓴다. Vulkan은 원격 가상 디스플레이(StarDesk 등)에서
/// 흰 화면 뒤 종료되고, OpenGL은 일부 AMD 드라이버에서 충돌하기 때문이다.
fn pick_backends(from_env: Option<eframe::egui_wgpu::wgpu::Backends>) -> eframe::egui_wgpu::wgpu::Backends {
    use eframe::egui_wgpu::wgpu::Backends;
    from_env.unwrap_or(if cfg!(windows) {
        Backends::DX12
    } else {
        Backends::PRIMARY | Backends::GL
    })
}

fn main() -> eframe::Result<()> {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::default();
    setup.instance_descriptor.backends =
        pick_backends(eframe::egui_wgpu::wgpu::Backends::from_env());
    let saved_window = std::fs::read_to_string(cache_path().with_file_name(WINDOW_FILE_NAME))
        .ok()
        .and_then(|t| winstate::WindowState::parse(&t));
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1500.0, 940.0])
        .with_min_inner_size([winstate::MIN_SIZE.0, winstate::MIN_SIZE.1])
        .with_title("R.S AllDir v0.5");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if let Some(w) = saved_window {
        viewport = viewport.with_inner_size([w.size.0, w.size.1]).with_maximized(w.maximized);
        if let Some((x, y)) = w.pos {
            viewport = viewport.with_position([x, y]);
        }
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "R.S AllDir v0.5",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod app_tests;
