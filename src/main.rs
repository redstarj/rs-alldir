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

#[macro_use]
mod lang;
mod menu_layout;
mod mft;
mod app;
use crate::lang::tr;
#[cfg(test)]
use app::panel_ui::*;
mod archive;
mod batch_rename;
mod clipboard;
mod favorites;
mod fileops;
mod fonts;
mod graphics;
mod index_cache;
mod keymap;
mod index_store;
mod indexer;
mod mypc;
mod ntfs;
mod ops;
mod panel;
mod preview;
mod search;
mod shell;
mod tabs;
mod thumbs;
mod tray;
mod update;
mod winicons;
mod views;
mod winstate;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui;
use fileops::{copy_to, rename_path, ClipboardItem, ClipboardKind};
use index_cache::{cache_path, load_cache, save_cache};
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
        tr("내 PC", "This PC").to_string()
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
const NTFS_FILE_NAME: &str = "ntfs-index-v1.txt";
const MENU_FILE_NAME: &str = "context-menu-v1.txt";
const HIDDEN_FILE_NAME: &str = "show-hidden-v1.txt";
const UPDATE_FILE_NAME: &str = "update-check-v1.txt";
const KEYS_FILE_NAME: &str = "keys-v1.txt";
const LIMIT_FILE_NAME: &str = "index-limit-v1.txt";
const LANGUAGE_FILE_NAME: &str = "language-v1.txt";
const INDEX_ON_FILE_NAME: &str = "index-on-v1.txt";
const TRAY_FILE_NAME: &str = "tray-v1.txt";
const HOTKEY_FILE_NAME: &str = "hotkey-v1.txt";
const INFO_FILE_NAME: &str = "preview-info-v1.txt";
const VIEWS_FILE_NAME: &str = "views-v1.txt";
const FAVORITES_FILE_NAME: &str = "favorites-v1.txt";
/// 탭 구성을 저장하는 파일 (인덱스 캐시와 같은 폴더).
const TABS_FILE_NAME: &str = "tabs-v1.txt";
/// 한 프레임에 받아들이는 인덱서 묶음 수 (묶음 하나는 512개).
const BATCHES_PER_FRAME: usize = 16;
/// 색인하는 동안 화면을 다시 그리는 간격.
const INDEX_REPAINT: Duration = Duration::from_millis(100);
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
    /// 압축 파일이 있는 폴더에 바로.
    Here,
    /// 압축 파일이 있는 폴더에 파일 이름 폴더를 만들어.
    Named,
    /// 옆 패널이 보고 있는 폴더.
    OtherPanel,
    /// 폴더 선택 창.
    Pick,
}

/// 압축 파일 이름을 정하는 창의 상태.
struct ZipName {
    paths: Vec<PathBuf>,
    name: String,
    error: Option<String>,
    /// 방금 열려 입력 칸을 잡아야 한다.
    fresh: bool,
}

/// 압축 파일 암호를 묻는 창의 상태.
struct PwPrompt {
    zip: PathBuf,
    input: String,
    /// 직전에 넣은 암호가 틀렸다.
    wrong: bool,
    /// 암호를 받은 뒤 다시 할 압축 풀기 (대상들, 목적지).
    retry: Option<(Vec<PathBuf>, PathBuf, bool)>,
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
    Look,
    Browse,
    Search,
    FileOps,
    Menu,
    Keys,
}

struct App {
    keys: keymap::Keymap,
    /// 설정 창에서 새 키를 기다리는 명령.
    capturing: Option<keymap::Cmd>,
    keys_note: String,
    index_limit: usize,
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
    show_update: bool,
    /// 업데이트 확인과 설치가 어디까지 갔는지.
    update: update::Flow,
    auto_check: update::AutoCheck,
    /// 언어 파일 폴더, 지금 쓰는 언어 코드, 폴더에 있는 언어들, 설정 창의 안내.
    lang_dir: PathBuf,
    lang_code: String,
    packs: Vec<(String, String)>,
    lang_note: String,
    /// 언어가 바뀌어 글꼴을 다시 등록해야 하는지.
    fonts_stale: bool,
    /// 돌고 있는 자동 확인과 마지막으로 시도한 때.
    auto_rx: Option<std::sync::mpsc::Receiver<update::Status>>,
    auto_tried: Option<Instant>,
    /// 이번에 켠 뒤로 새 버전을 확인했는지.
    auto_done: bool,
    /// 업데이트를 설치한 실행 파일 (다시 시작할 때 쓴다).
    update_exe: Option<PathBuf>,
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
    /// Windows 셸 작업 스레드. 처음 쓸 때 만든다.
    shell: Option<shell::Shell>,
    #[cfg(test)]
    shell_log: Vec<shell::Request>,
    zip_rx: Option<Receiver<Result<PathBuf, String>>>,
    zip_add_rx: Option<Receiver<Result<usize, String>>>,
    zip_name: Option<ZipName>,
    unzip_rx: Option<Receiver<Result<PathBuf, String>>>,
    help_page: usize,
    help_images: std::collections::HashMap<&'static str, egui::TextureHandle>,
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
    index: index_store::Index,
    /// 색인을 쓰는지. 끄면 메모리에 올리지도 읽지도 않고 검색이 안 된다.
    index_on: bool,
    /// 다음에 켤 때 Vulkan으로 그릴지 (메모리 절약).
    vulkan: bool,
    running_mode: graphics::Mode,
    wanted_mode: graphics::Mode,
    /// Vulkan으로 시작하는 중이면 남은 확인 횟수. 화면이 한 번 그려지면 표시를 지운다.
    vulkan_check: u8,
    scale_loaded: bool,
    index_rx: Receiver<IndexMsg>,
    indexing_done: bool,
    indexed_count: usize,
    /// 전체 스캔에서 본 경로들 (캐시와 비교해 사라진 항목을 지울 때 쓴다).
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
    /// 감시를 건 추가 드라이브와, 감시 스레드가 보는 그 목록.
    watched_drives: Vec<PathBuf>,
    watch_filter: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>>,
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
    /// 끌기가 창 밖에 나가 Windows가 맡고 있다.
    drag_outside: bool,
    panel_rects: [egui::Rect; 4],
    drag_hover_panel: Option<usize>,

    // --- 3단계: 파일 작업 ---
    clipboard: Option<ClipboardItem>,
    /// 마지막으로 본 Windows 클립보드 번호.
    clip_seq: u32,
    /// 삭제 확인 중인 경로들.
    confirm_delete: Vec<PathBuf>,
    conflict_job: Option<app::transfer::ConflictJob>,
    conflict_resolved: std::collections::HashMap<PathBuf, Option<Option<String>>>,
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
    /// 일괄 이름 변경 창.
    batch: Option<app::batch_rename::Batch>,
    /// 마지막 일괄 변경의 (원래, 새) 이름. 되돌리기에 쓴다.
    /// 되돌릴 수 있는 일 (뒤가 최근).
    undo_stack: Vec<app::transfer::Undo>,
    /// 뒤에서 도는 파일 작업.
    file_jobs: Vec<app::transfer::FileJob>,
    rename_text: String,
    /// 목록에서 이름을 고치는 중인 (패널, 경로). 입력 칸을 처음 열 때 정해진다.
    rename_edit: Option<(usize, PathBuf)>,
    /// 색인을 시작한 때와 끝날 때까지 걸린 초.
    index_started: std::time::Instant,
    index_secs: Option<f32>,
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
    conflict_default: u8,
    windows_menu_extra: bool,
    /// NTFS 빠른 색인(관리자 권한)을 쓰는지, 마지막 시도가 실패했는지.
    ntfs_index: bool,
    ntfs_failed: bool,
    /// 우클릭 메뉴의 순서와 표시: 항목 위, 빈 곳.
    item_menu_layout: menu_layout::Layout,
    folder_menu_layout: menu_layout::Layout,
    /// 미리보기를 끄기 전의 위치 (다시 켤 때 돌아간다).
    preview_prev: PreviewPos,
    /// 마지막으로 알려진 보통(최대화 아님) 창 위치·크기와 마지막으로 저장한 글.
    win_normal: Option<winstate::WindowState>,
    win_saved: String,
    win_last_write: Instant,
    /// 닫으면 트레이로 숨길지, 검색 전역 단축키.
    tray_enabled: bool,
    hotkey: tray::Hotkey,
    tray: Option<tray::Tray>,
    /// 앱 창의 핸들 (트레이가 창을 띄울 때 쓴다). 테스트에서는 없다.
    main_hwnd: Option<isize>,
    /// 트레이 메뉴나 파일 메뉴의 "끝내기"를 골랐다.
    quitting: bool,
    /// 창에 검색 화면만 띄운 상태.
    search_only: bool,
    /// 창이 검색 창 크기인 동안(과 되돌리는 동안)에는 창 상태를 기억하지 않는다. 남은 화면 수.
    state_hold: u8,
    /// 트레이로 시작할 때 창을 숨기기까지 남은 화면 수.
    hide_after: Option<u8>,
    /// 숨기는 중: 그림을 버린 뒤 몇 화면을 더 그리고 창을 숨긴다.
    hide_in: Option<u8>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let saved = std::fs::read_to_string(cache_path().with_file_name(LANGUAGE_FILE_NAME)).unwrap_or_default();
        let font = fonts::install(&cc.egui_ctx, &fonts::app_dirs(), saved.trim());
        let mut app = Self::build(&cc.egui_ctx, home_dir(), cache_path(), true);
        if font.is_none() {
            app.fileop_msg = Some("Korean font not found: put a .ttf file in the fonts folder".into());
        }
        app.main_hwnd = window_handle(cc);
        if let Some(main) = app.main_hwnd {
            tray::listen_for_second_instance(cc.egui_ctx.clone(), main);
        }
        app.apply_tray(&cc.egui_ctx);
        if app.tray.is_some() && started_by_windows() {
            app.hide_after = Some(1);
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
        // 언어: 저장한 선택이 없으면 Windows 표시 언어를 따른다. 목록을 만들기 전에 정한다.
        let lang_dir = lang::app_dir();
        let lang_code = lang::apply(&lang_dir, std::fs::read_to_string(cache_file.with_file_name(LANGUAGE_FILE_NAME)).unwrap_or_default().trim());
        let packs = lang::available(&lang_dir);
        apply_style(ctx);
        ctx.set_theme(theme);
        let conflict_default = std::fs::read_to_string(cache_file.with_file_name("conflict-default-v1.txt")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        let windows_menu_extra = std::fs::read_to_string(cache_file.with_file_name("windows-menu-extra-v1.txt")).map(|t| t.trim() != "off").unwrap_or(true);
        let ntfs_index = std::fs::read_to_string(cache_file.with_file_name(NTFS_FILE_NAME)).is_ok_and(|t| t.trim() == "on");
        let menu_text = std::fs::read_to_string(cache_file.with_file_name(MENU_FILE_NAME)).unwrap_or_default();
        let item_menu_layout = menu_layout::Layout::parse(&menu_text, "item", menu_layout::ITEM);
        let folder_menu_layout = menu_layout::Layout::parse(&menu_text, "folder", menu_layout::FOLDER);
        let tray_enabled = std::fs::read_to_string(cache_file.with_file_name(TRAY_FILE_NAME)).is_ok_and(|t| t.trim() == "on");
        let hotkey = tray::Hotkey::parse(&std::fs::read_to_string(cache_file.with_file_name(HOTKEY_FILE_NAME)).unwrap_or_default());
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
        let auto_check = update::AutoCheck::parse(&std::fs::read_to_string(cache_file.with_file_name(UPDATE_FILE_NAME)).unwrap_or_default());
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
        let index_on = !std::fs::read_to_string(cache_file.with_file_name(INDEX_ON_FILE_NAME)).is_ok_and(|t| t.trim() == "off");
        let mut index = index_store::Index::default();
        if index_on {
            // 캐시에 있는 경로는 일단 믿고 넣는다. 전체 스캔이 끝나면 사라진 항목은 지운다.
            load_cache(&cache_file, &home, |path, size, secs| {
                let root = index_drives.iter().find(|r| path.starts_with(r) && !path.starts_with(&home)).unwrap_or(&home);
                if !indexer::excluded(&excluded, root, path) {
                    index.insert(path, size, secs);
                }
            });
            index.begin_scan();
        }
        let cache_loaded_count = index.len();

        let index_limit = std::fs::read_to_string(cache_file.with_file_name(LIMIT_FILE_NAME))
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(indexer::MAX_INDEXED_FILES);
        let keys = keymap::Keymap::parse(
            &std::fs::read_to_string(cache_file.with_file_name(KEYS_FILE_NAME)).unwrap_or_default(),
        );
        let index_rx = if index_on {
            indexer::start_indexing(home.clone(), index_drives.clone(), excluded.clone(), index_limit, ntfs_index)
        } else {
            std::sync::mpsc::channel().1
        };

        // --- 4단계: 파일 변경 감시 시작 (실패하면 감시 없이 계속한다). ---
        let mut watch_error = None;
        let mut watch_dirs = 0usize;
        let watch_filter: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>> = Default::default();
        let (watcher, watch_rx) = match indexer::start_watcher(&home, watch_filter.clone(), ctx) {
            Ok((w, rx, n, _skipped)) => {
                watch_dirs = n;
                (Some(w), Some(rx))
            }
            Err(e) => {
                watch_error = Some(e);
                (None, None)
            }
        };

        let mut app = Self {
            home,
            tabs,
            saved_tabs,
            panels,
            search_box_id: None,
            path_box_ids: [None; 4],
            path_text: Default::default(),
            path_popup: None,
            show_about: false,
            show_update: false,
            update: update::Flow::Idle,
            auto_check,
            lang_dir,
            lang_code,
            packs,
            lang_note: String::new(),
            fonts_stale: false,
            auto_rx: None,
            auto_tried: None,
            auto_done: false,
            update_exe: None,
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
            shell: None,
            #[cfg(test)]
            shell_log: Vec::new(),
            zip_rx: None,
            zip_add_rx: None,
            zip_name: None,
            unzip_rx: None,
            help_page: 0,
            help_images: Default::default(),
            show_history: false,
            keys,
            capturing: None,
            keys_note: String::new(),
            index_limit,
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
            index_on,
            vulkan: graphics::wanted(cache_file.parent().unwrap_or_else(|| std::path::Path::new("."))),
            running_mode: graphics::Mode::Auto,
            wanted_mode: graphics::wanted_mode(cache_file.parent().unwrap_or_else(|| std::path::Path::new("."))),
            index_rx,
            indexing_done: !index_on,
            indexed_count: 0,
            cached_query: String::new(),
            cached_results: Vec::new(),
            cached_index_len: 0,
            watcher,
            watch_rx,
            watch_dirs,
            watched_drives: Vec::new(),
            watch_filter,
            watch_error,
            pending_watch: Vec::new(),
            watch_first_event: None,
            cache_file,
            cache_dirty: false,
            cache_last_saved: Instant::now(),
            cache_loaded_count,
            drag: None,
            drag_outside: false,
            panel_rects: [egui::Rect::NOTHING; 4],
            drag_hover_panel: None,
            clipboard: None,
            clip_seq: 0,
            confirm_delete: Vec::new(),
            conflict_job: None,
            conflict_resolved: Default::default(),
            pw_prompt: None,
            async_preview: start_at_my_pc,
            preview_job: None,
            restore_tabs,
            scroll_to: [None; 4],
            scroll_off: [0.0; 4],
            view_h: [400.0; 4],
            rename_target: None,
            batch: None,
            undo_stack: Vec::new(),
            file_jobs: Vec::new(),
            rename_text: String::new(),
            rename_edit: None,
            index_started: std::time::Instant::now(),
            index_secs: None,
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
            conflict_default,
            windows_menu_extra,
            ntfs_index,
            ntfs_failed: false,
            item_menu_layout,
            folder_menu_layout,
            win_normal,
            win_saved: String::new(),
            win_last_write: Instant::now(),
            tray_enabled,
            hotkey,
            tray: None,
            main_hwnd: None,
            quitting: false,
            search_only: false,
            state_hold: 0,
            hide_after: None,
            hide_in: None,
            vulkan_check: 0,
            scale_loaded: false,
            preview_prev: if preview_pos == PreviewPos::Off { PreviewPos::Right } else { preview_pos },
        };
        app.sync_drive_watches();
        app
    }

    /// 창 위치·크기가 바뀌었으면 (1초에 한 번까지만) 저장한다.
    fn save_window_state(&mut self, ctx: &egui::Context) {
        if self.state_hold > 0 {
            if self.state_hold != app::background::HELD {
                self.state_hold -= 1;
                ctx.request_repaint();
            }
            return;
        }
        let (inner, outer, maximized, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized, v.minimized)
        });
        if minimized == Some(true) || self.hide_after.is_some() || self.hiding() {
            return;
        }
        let maximized = maximized.unwrap_or(false);
        if !maximized {
            // 트레이로 시작할 때 잠깐 두는 화면 밖 자리는 기억하지 않는다.
            if let (Some(inner), Some(outer)) = (inner, outer.filter(|o| winstate::on_screen(o.min.x, o.min.y))) {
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
            Err(e) => self.fileop_msg = Some(tf!("탭 저장 실패: {e}", "Could not save tabs: {e}"; e)),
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
                        changed |= self.index.insert(&p, meta.0, meta.1);
                    }
                    self.indexed_count = self.index.len();
                }
                // 걸린 시간에 관리자 확인 창에서 기다린 시간은 넣지 않는다.
                IndexMsg::ScanStarted => self.index_started = std::time::Instant::now(),
                IndexMsg::NtfsFailed => {
                    self.ntfs_failed = true;
                    self.index_started = std::time::Instant::now();
                }
                IndexMsg::Done(total) => {
                    self.indexing_done = true;
                    self.index_secs = Some(self.index_started.elapsed().as_secs_f32());
                    self.indexed_count = total;
                    // 캐시에는 있는데 스캔에서 안 본 경로(삭제된 파일)는 지운다.
                    changed |= self.index.end_scan();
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
        // 색인을 끈 동안에는 빈 색인으로 캐시를 덮어쓰지 않는다.
        if !self.index_on {
            return;
        }
        if !force && self.cache_last_saved.elapsed() < CACHE_SAVE_INTERVAL {
            self.cache_dirty = true;
            return;
        }
        // 파일이 수십 MB가 될 수 있어 정렬과 쓰기는 복사본을 가지고 백그라운드에서 한다.
        let snapshot = self.index.clone();
        let (file, home) = (self.cache_file.clone(), self.home.clone());
        std::thread::spawn(move || save_cache(&file, &home, &snapshot));
        self.cache_dirty = false;
        self.cache_last_saved = Instant::now();
    }

    /// 색인할 추가 드라이브에 맞춰 감시를 걸거나 푼다.
    fn sync_drive_watches(&mut self) {
        use notify::Watcher;
        let Some(watcher) = self.watcher.as_mut() else { return };
        let wanted: Vec<PathBuf> = self.index_drives.iter().filter(|d| self.index_on && indexer::watchable(d)).cloned().collect();
        for gone in self.watched_drives.iter().filter(|d| !wanted.contains(d)) {
            let _ = watcher.unwatch(gone);
        }
        let mut now = Vec::new();
        // 감시 스레드가 걸자마자 온 알림을 버리지 않도록 목록을 먼저 알린다.
        *self.watch_filter.lock().unwrap_or_else(|e| e.into_inner()) = wanted.clone();
        for drive in wanted {
            if self.watched_drives.contains(&drive) || watcher.watch(&drive, notify::RecursiveMode::Recursive).is_ok() {
                now.push(drive);
            }
        }
        self.watched_drives = now;
    }

    /// 감시 채널을 비워 연산들을 모으고, 700ms가 지났으면 인덱스에 적용한다.
    fn drain_watch(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.watch_rx {
            let mut got_event = false;
            while let Ok(res) = rx.try_recv() {
                if let Ok(ev) = res {
                    for op in event_to_ops(&self.home, &self.watched_drives, &ev) {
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
            if !self.index_on {
                self.refresh_panels_for(&ops);
            } else if apply_watch_ops(&mut self.index, &ops)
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
        for item in self.index.items() {
            if out.len() >= 200 {
                break;
            }
            if item.name().is_some_and(|n| q.matches(n)) {
                out.push(item.path());
            }
        }
        self.cached_results = out;
    }

    // --- 3단계: 파일 작업 후 패널/인덱스 갱신 ---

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
            Err(e) => self.fileop_msg = Some(tf!("보기 설정 저장 실패: {e}", "Could not save the view setting: {e}"; e)),
        }
        self.last_views_save = Instant::now();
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
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 두 번째로 불렸다면 첫 화면은 무사히 그려졌다. 창을 숨기기 전에 확인한다.
        if self.vulkan_check > 0 {
            self.vulkan_check -= 1;
            if self.vulkan_check == 0 {
                graphics::started(&settings_dir());
            } else {
                ctx.request_repaint();
            }
        }
        if !self.scale_loaded {
            self.scale_loaded = true;
            if let Ok(text) = std::fs::read_to_string(settings_dir().join("ui-scale-v1.txt")) {
                if let Ok(pct) = text.trim().parse::<f32>() {
                    ctx.set_zoom_factor((pct / 100.0).clamp(0.8, 1.5));
                }
            }
        }
        self.run_frame(ctx);
    }
}

impl App {
    /// 한 프레임 전체 (테스트에서도 같은 경로를 쓰기 위해 `update`에서 분리했다).
    fn run_frame(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.fonts_stale) {
            fonts::install(ctx, &fonts::app_dirs(), &self.lang_code);
        }
        self.run_background(ctx);
        self.run_auto_check(ctx);
        self.poll_file_jobs();
        self.poll_transfers();
        if !self.file_jobs.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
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
            // 결과를 받으려면 다시 그려야 하지만, 쉬지 않고 그리면 CPU를 색인만큼 더 쓴다.
            ctx.request_repaint_after(INDEX_REPAINT);
        }
        self.ensure_texture(ctx);
        if self.compare_on() {
            self.swap_slot();
            self.ensure_texture(ctx);
            self.swap_slot();
        }
        // 직전 화면에 보이지 않던 것부터 버리고, 이번 화면 번호를 매긴다.
        self.thumb_cache.drain(ctx);
        self.thumb_cache.evict();
        self.thumb_cache.next_frame();
        if self.thumb_cache.has_pending() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        self.sync_views();
        self.save_views_if_changed(ctx);
        self.capture_shortcut(ctx);
        if self.keys.take(ctx, keymap::Cmd::Settings) {
            self.show_settings = true;
        }
        if self.keys.take(ctx, keymap::Cmd::FindWindow) {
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

        if self.search_only {
            self.search_only_screen(ctx);
            return;
        }

        // --- 상태 표시줄 ---
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.index_on {
                    ui.label(tr("색인 꺼짐 (검색 안 됨)", "Index off (search unavailable)"));
                } else if self.indexing_done {
                    ui.label(tf!("인덱싱 완료: {}개 파일", "Indexing done: {} files", self.indexed_count));
                    if self.indexed_count >= self.index_limit {
                        ui.colored_label(ui.visuals().warn_fg_color, tr("(색인 한도에 닿음: 설정 → 검색에서 늘릴 수 있습니다)", "(Index limit reached: raise it in Settings → Search)"));
                    }
                } else if self.cache_loaded_count > 0 {
                    ui.label(tf!("인덱싱 중… {}개 (캐시 {}개로 먼저 검색 가능)", "Indexing… {} (search {} cached items meanwhile)",
                        self.indexed_count, self.cache_loaded_count
                    ));
                } else {
                    ui.label(tf!("인덱싱 중… {}개", "Indexing… {}", self.indexed_count));
                }
                if let Some(err) = &self.watch_error {
                    ui.separator();
                    ui.colored_label(ui.visuals().error_fg_color, tf!("파일 감시 안 됨: {err}", "File watching off: {err}"; err));
                } else if self.watcher.is_some() {
                    ui.separator();
                    if cfg!(windows) {
                        ui.label(tr("파일 감시 중", "Watching files"));
                    } else {
                        ui.label(tf!("파일 감시 중 (폴더 {}개)", "Watching files ({} folders)", self.watch_dirs));
                    }
                    if !self.pending_watch.is_empty() {
                        ui.label(tf!("변경 감지: {}건 묶는 중…", "Changes detected: batching {}…", self.pending_watch.len()));
                    }
                }
                ui.separator();
                // 4단계: 다중 선택 개수 표시.
                let multi_n = self.panels[self.active_panel].selection.len();
                if multi_n > 1 {
                    ui.label(tf!("선택: {}개", "Selected: {}", multi_n));
                } else if let Some(sel) = &self.selected {
                    ui.label(tf!("선택: {}", "Selected: {}", sel.to_string_lossy()));
                } else {
                    ui.label(tr("선택된 파일 없음 — 패널에서 파일을 클릭하세요", "No file selected — click a file in a panel"));
                }
                if let Some(msg) = &self.fileop_msg {
                    ui.separator();
                    ui.label(msg.clone());
                }
            });
        });

        // 4단계: 드래그 중이면 커서 옆에 끌고 있는 파일 수를 띄운다.
        if let Some(drag) = self.drag.as_ref().filter(|_| !self.drag_outside) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                let verb = if drag.copy { tr("복사", "Copy") } else { tr("이동", "Move") };
                let target = self
                    .drag_hover_panel
                    .map(|p| tf!(" → 패널 {}", " → panel {}", p + 1))
                    .unwrap_or_default();
                egui::Area::new("drag_overlay".into())
                    .fixed_pos(pos + egui::vec2(14.0, 14.0))
                    .show(ctx, |ui| {
                        ui.label(tf!("{}개 {} 중…{}", "{} item(s): {}…{}", drag.paths.len(), verb, target));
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
                ui.label(tr("🔍 검색:", "🔍 Search:"));
                let resp = ui
                    .add(egui::TextEdit::singleline(&mut self.query).hint_text(tr("이름, *.pdf, ext:jpg;png", "name, *.pdf, ext:jpg;png")))
                    .on_hover_text(tr("사용자 폴더와 설정에서 고른 드라이브에서 찾습니다. 낱말을 띄어 쓰면 모두 맞는 것만 보입니다.", "Searches your user folder and the drives chosen in settings. Separate words to require all of them."));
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
                if ui.button(tr("지우기", "Clear")).clicked() {
                    self.query.clear();
                    self.cached_results.clear();
                }
                ui.label(egui::RichText::new(self.keys.label(keymap::Cmd::QuickSearch)).weak());
                if ui
                    .selectable_label(self.preview_pos != PreviewPos::Off, tr("미리보기", "Preview"))
                    .on_hover_text(tr("끄면 일반 탐색기처럼 파일 목록만 보입니다", "Off: show only the file list, like a plain explorer"))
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
                            // 다른 패널은 전처럼 파일 이름 폴더에 푼다.
                            self.extract_paths(srcs, dest, matches!(to, ExtractTo::Here | ExtractTo::Pick));
                        } else if to == ExtractTo::OtherPanel {
                            self.fileop_msg = Some(tr("옆 패널이 일반 폴더를 보고 있어야 합니다.", "The other panel must show a normal folder.").to_string());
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

        self.conflict_window(ctx);
        self.zip_name_window(ctx);
        // --- 3단계: 삭제 확인 창 (4단계: 여러 개 삭제) ---
        if !self.confirm_delete.is_empty() {
            let targets = self.confirm_delete.clone();
            let mut close = false;
            let mut delete: Option<bool> = None;
            egui::Window::new(tr("삭제 확인", "Confirm delete"))
                .id(egui::Id::new("confirm_delete"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    if targets.len() == 1 {
                        ui.label(tf!("삭제할 파일:\n{}", "File to delete:\n{}", targets[0].display()));
                    } else {
                        ui.label(tf!("삭제할 파일: {}개", "Files to delete: {}", targets.len()));
                        for p in targets.iter().take(5) {
                            ui.label(format!("- {}", p.display()));
                        }
                        if targets.len() > 5 {
                            ui.label(tf!("…외 {}개", "…and {} more", targets.len() - 5));
                        }
                    }
                    ui.label(tr("영구 삭제합니다. 휴지통을 거치지 않으며 되돌릴 수 없습니다.", "Delete permanently, bypassing the Recycle Bin. This cannot be undone."));
                    if let Some(msg) = &self.fileop_msg {
                        ui.colored_label(ui.visuals().error_fg_color, msg.clone());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("영구 삭제", "Delete permanently")).clicked() {
                            delete = Some(true);
                        }
                        if ui.button(tr("취소", "Cancel")).clicked() {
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
            egui::Window::new(tr("압축 파일 암호", "Archive password"))
                .id(egui::Id::new("archive_password"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    let Some(p) = self.pw_prompt.as_mut() else { return };
                    let name = p.zip.file_name().unwrap_or(p.zip.as_os_str()).to_string_lossy().into_owned();
                    ui.label(tf!("'{name}' 은(는) 암호가 걸려 있습니다.", "'{name}' is password protected."; name));
                    if p.wrong {
                        ui.colored_label(ui.visuals().error_fg_color, tr("암호가 틀렸습니다. 다시 입력하세요.", "Wrong password. Try again."));
                    }
                    let resp = ui.add(egui::TextEdit::singleline(&mut p.input).password(true).hint_text(tr("암호", "Password")));
                    if ui.memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("확인", "OK")).clicked() {
                            submit = true;
                        }
                        if ui.button(tr("취소", "Cancel")).clicked() {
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
        // 목록에 보이는 항목은 그 자리에서 고친다. 목록에 없는 것(검색 결과 등)만 창을 띄운다.
        if self.window_rename_wanted() {
            let mut done = false;
            let mut cancel = false;
            egui::Window::new(tr("이름 변경", "Rename"))
                .id(egui::Id::new("rename_window"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(tr("새 이름을 입력하세요. / \\ 문자는 쓸 수 없습니다.", "Enter a new name. / and \\ are not allowed."));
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
                        if ui.button(tr("변경", "Rename")).clicked() {
                            done = true;
                        }
                        if ui.button(tr("취소", "Cancel")).clicked() {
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

        self.batch_window(ctx);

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
    // 바탕·단추·테두리를 테마마다 한 가지 색 계열로 맞춘다.
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        apply_palette(
            &mut style.visuals,
            Palette { panel: [24, 25, 29], window: [31, 32, 37], input: [18, 19, 22], button: [45, 46, 53], hover: [57, 58, 67], press: [68, 69, 79], line: [58, 60, 68], text: [214, 216, 222], accent: [190, 70, 80] },
        );
    });
    ctx.style_mut_of(egui::Theme::Light, |style| {
        apply_palette(
            &mut style.visuals,
            Palette { panel: [243, 244, 246], window: [251, 251, 252], input: [255, 255, 255], button: [231, 233, 237], hover: [221, 223, 229], press: [208, 211, 218], line: [211, 214, 220], text: [38, 40, 46], accent: [200, 60, 70] },
        );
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

/// 창 제목. 버전은 Cargo.toml에서 가져온다.
const WINDOW_TITLE: &str = concat!("R.S AllDir v", env!("CARGO_PKG_VERSION"));

/// 한 테마의 바탕 색 묶음.
struct Palette {
    panel: [u8; 3],
    window: [u8; 3],
    input: [u8; 3],
    button: [u8; 3],
    hover: [u8; 3],
    press: [u8; 3],
    line: [u8; 3],
    text: [u8; 3],
    accent: [u8; 3],
}

fn apply_palette(v: &mut egui::Visuals, p: Palette) {
    let c = |[r, g, b]: [u8; 3]| egui::Color32::from_rgb(r, g, b);
    v.panel_fill = c(p.panel);
    v.window_fill = c(p.window);
    v.window_stroke = egui::Stroke::new(1.0_f32, c(p.line));
    v.extreme_bg_color = c(p.input);
    // 줄무늬는 이름을 그린 뒤에 덧칠하므로 반드시 비쳐야 한다.
    v.faint_bg_color = if v.dark_mode {
        egui::Color32::from_rgba_premultiplied(9, 9, 10, 0)
    } else {
        egui::Color32::from_black_alpha(10)
    };
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = c(p.window);
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, c(p.line));
    for (state, fill) in [(&mut w.inactive, p.button), (&mut w.hovered, p.hover), (&mut w.active, p.press), (&mut w.open, p.hover)] {
        state.bg_fill = c(fill);
        state.weak_bg_fill = c(fill);
    }
    w.hovered.bg_stroke = egui::Stroke::new(1.0_f32, c(p.accent));
    w.active.bg_stroke = egui::Stroke::new(1.0_f32, c(p.accent));
    w.noninteractive.fg_stroke.color = c(p.text);
    w.inactive.fg_stroke.color = c(p.text);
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

/// 창·작업표시줄에 쓰는 아이콘 (exe 안에 포함된 PNG를 읽는다).
fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

fn env_mode(backends: eframe::egui_wgpu::wgpu::Backends) -> graphics::Mode {
    use eframe::egui_wgpu::wgpu::Backends;
    if backends.contains(Backends::DX12) {
        graphics::Mode::Dx12
    } else if backends.contains(Backends::VULKAN) {
        graphics::Mode::Vulkan
    } else if backends.contains(Backends::GL) {
        graphics::Mode::OpenGl
    } else {
        graphics::Mode::Dx12
    }
}

/// 그래픽 백엔드를 고른다. 사용자가 `WGPU_BACKEND`로 정했으면 그대로 따르고,
/// 아니면 설정에서 메모리 절약(`vulkan`)을 켠 경우 Vulkan, 그 밖에 Windows에서는 DirectX12만 쓴다. Vulkan은 원격 가상 디스플레이(StarDesk 등)에서
/// 흰 화면 뒤 종료되고, OpenGL은 일부 AMD 드라이버에서 충돌하기 때문이다.
fn pick_backends(from_env: Option<eframe::egui_wgpu::wgpu::Backends>, mode: graphics::Mode) -> eframe::egui_wgpu::wgpu::Backends {
    use eframe::egui_wgpu::wgpu::Backends;
    from_env.unwrap_or(match mode {
        graphics::Mode::Vulkan => Backends::VULKAN,
        graphics::Mode::OpenGl => Backends::GL,
        graphics::Mode::Dx12 => Backends::DX12,
        graphics::Mode::Auto => {
            if cfg!(windows) { Backends::DX12 } else { Backends::PRIMARY | Backends::GL }
        }
    })
}

/// OpenGL 방식은 wgpu를 거치지 않는 가벼운 렌더러를 쓴다. WGPU_BACKEND를 정했으면 wgpu에 맡긴다.
fn pick_renderer(from_env: bool, mode: graphics::Mode) -> eframe::Renderer {
    if !from_env && mode == graphics::Mode::OpenGl {
        eframe::Renderer::Glow
    } else {
        eframe::Renderer::Wgpu
    }
}

/// 설정 파일들이 있는 폴더.
fn settings_dir() -> PathBuf {
    let cache = cache_path();
    cache.parent().map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Windows 시작 프로그램으로 실행됐는지 (창 없이 트레이에서 시작한다).
fn started_by_windows() -> bool {
    std::env::args().any(|a| a == "--tray")
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

fn main() -> eframe::Result<()> {
    // NTFS 색인 도우미(관리자 권한): 목록만 보내고 끝난다. 다른 준비는 하지 않는다.
    if mft::run_helper_if_asked() {
        return Ok(());
    }
    // 업데이트 뒤 다시 켠 경우: 이전 프로그램이 끝난 뒤에 시작한다.
    let mut args = std::env::args().skip_while(|a| a != "--wait-pid").skip(1);
    if let Some(pid) = args.next().and_then(|a| a.parse().ok()) {
        update::wait_for_exit(pid);
    }
    if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(std::path::Path::parent) {
        update::remove_old_files(dir);
    }
    // 이미 떠 있으면 그 창을 띄우고 끝낸다 (도우미와 업데이트 재시작은 위에서 먼저 처리했다).
    if tray::hand_over_to_running_instance() {
        return Ok(());
    }
    let tray_on = std::fs::read_to_string(cache_path().with_file_name(TRAY_FILE_NAME)).is_ok_and(|t| t.trim() == "on");
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::default();
    // 기본값은 성능 우선이라 GPU 메모리를 수백 MB 미리 잡는다. 2D 화면에는 작게 잡아도 충분하다.
    let descriptor = setup.device_descriptor.clone();
    setup.device_descriptor = std::sync::Arc::new(move |adapter| eframe::egui_wgpu::wgpu::DeviceDescriptor {
        memory_hints: eframe::egui_wgpu::wgpu::MemoryHints::MemoryUsage,
        ..descriptor(adapter)
    });
    let from_env = eframe::egui_wgpu::wgpu::Backends::from_env();
    // 환경 변수로 직접 고른 때는 저장한 선택과 복귀 표시를 건드리지 않는다.
    let graphics = match from_env {
        Some(backends) => graphics::Choice { vulkan: false, mode: env_mode(backends), fell_back: false },
        None => graphics::choose(&settings_dir(), graphics::available()),
    };
    setup.instance_descriptor.backends = pick_backends(from_env, graphics.mode);
    let saved_window = std::fs::read_to_string(cache_path().with_file_name(WINDOW_FILE_NAME))
        .ok()
        .and_then(|t| winstate::WindowState::parse(&t));
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1500.0, 940.0])
        .with_min_inner_size([winstate::MIN_SIZE.0, winstate::MIN_SIZE.1])
        .with_title(WINDOW_TITLE);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if let Some(w) = saved_window {
        viewport = viewport.with_inner_size([w.size.0, w.size.1]).with_maximized(w.maximized);
        if let Some((x, y)) = w.pos {
            viewport = viewport.with_position([x, y]);
        }
    }
    if tray_on && started_by_windows() {
        // 숨기기 전 한두 화면이 깜빡 보이지 않게 화면 밖에서 연다. 띄울 때 저장한 자리로 옮긴다.
        viewport = viewport.with_maximized(false).with_position([-32000.0, -32000.0]).with_active(false);
    }
    let options = eframe::NativeOptions {
        renderer: pick_renderer(from_env.is_some(), graphics.mode),
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        viewport,
        ..Default::default()
    };
    // `run_native` 대신 직접 돌린다: 창을 숨긴 동안 이벤트 루프를 재우려면 감싸야 한다.
    let event_loop = winit::event_loop::EventLoop::with_user_event().build()?;
    let app = eframe::create_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc);
            app.running_mode = graphics.mode;
            app.vulkan_check = if from_env.is_some() || graphics.mode == graphics::Mode::Dx12 { 0 } else { 2 };
            if graphics.fell_back {
                app.fileop_msg = Some(lang::tr("지난번 그래픽 시작이 끝나지 않아 DirectX 12로 되돌렸습니다.", "Graphics did not finish starting last time, so DirectX 12 is used again.").to_string());
            }
            Ok(Box::new(app))
        }),
        &event_loop,
    );
    event_loop.run_app(&mut tray::SleepWhileHidden(app))?;
    Ok(())
}

#[cfg(test)]
mod app_tests;
