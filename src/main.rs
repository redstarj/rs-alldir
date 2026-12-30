#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
mod lang;
mod strings;
mod archive;
mod archive_media;
mod batch_rename;
mod hotkey;
mod keymap;
mod shell;
mod thumbs;
mod parallel;
mod undo;
// 볼륨 전체 대신 watch.rs가 열린 폴더만 본다.
#[allow(dead_code)]
mod clipboard;
mod fs_ops;
mod mft;
mod ntfs;
mod media_preview;
mod media_ui;
mod preview;
mod search;
mod content_index;
mod search_window;
mod settings;
mod theme;
mod tray;
// GPUI판 배포 채널이 아직 없어 업데이트는 연결하지 않는다 (egui판 릴리스를 받으면 안 된다).
#[allow(dead_code)]
mod update;
mod updating;
mod index_cache;
mod index_store;
mod indexer;
mod indexing;
mod kinds;
mod query;
mod memtrim;
mod winmemory;
mod winstate;
mod input;
mod jobs;
mod ops;
mod migrate;
mod single;
mod session;
mod shellnew;
mod tip;
mod watch;
mod ui_panel;
mod ui_main;
mod usn;
mod ui_settings;
mod context_groups;
mod winicons;
mod docview;
mod docpane;
mod pdftext;
mod legacy;
mod editor;
mod editor_window;
mod textfile;
mod mypc;
mod network;
mod netjobs;
mod tools;
mod tooljobs;
mod panel;
mod format;
mod status_line;
mod user_commands;
mod basket;
mod classify;
mod command_palette;
mod space;
mod duplicates;
mod photo_cleanup;
mod scan_cache;
mod scan_scope;
mod manual;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::lang::tx;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::Ordering;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use theme::Theme;
use ui_panel::quick_places;
pub(crate) use panel::{name_key, sort_mark, toggled_sort, NameKey, Panel, Tab};
#[cfg(test)]
pub(crate) use panel::{natural_cmp, nearest_in_next_row, sort_entries, Entry};
pub(crate) use format::{fmt_date, fmt_size, input_line, side_text, tab_label, ui_font};
#[cfg(test)]
pub(crate) use format::fmt_local;

/// 압축 파일마다 따로 기억하는 암호. 다른 압축 파일에 같은 암호를 쓰지 않는다.
static ARCHIVE_PW: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

pub(crate) fn archive_password(path: &std::path::Path) -> Option<String> {
    ARCHIVE_PW.lock().ok().and_then(|g| g.get(path).cloned())
}

/// `img(path)`로 넣은 그림을 gpui 자산 캐시에서 뺀다. 안 빼면 본 그림이 계속 쌓인다.
pub(crate) fn release_image(cx: &mut gpui::App, path: &std::path::Path) {
    cx.remove_asset::<ImgResourceLoader>(&Resource::Path(std::sync::Arc::from(path)));
}

/// 문서 구조 조각들을 그린다. 표·시트는 칸이 보이는 표 형태로, 제목은 크게.
pub(crate) fn doc_element(blocks: &[docview::Block], t: &Theme, id: &'static str) -> AnyElement {
    fn table(rows: &[Vec<String>], t: &Theme, header: bool) -> AnyElement {
        let shown = rows.len().min(200);
        let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0).min(12);
        let mut out = div().flex().flex_col().border_1().border_color(t.border).rounded(px(6.)).overflow_hidden();
        for (r, row) in rows.iter().take(shown).enumerate() {
            let mut line = div().flex().flex_row();
            if header && r == 0 {
                line = line.bg(t.header_active_bg).font_weight(FontWeight::SEMIBOLD);
            } else if r % 2 == 1 {
                line = line.bg(t.hover_bg);
            }
            for c in 0..cols {
                let cell = row.get(c).cloned().unwrap_or_default();
                // 숫자 칸은 오른쪽으로 맞춰 자리수가 눈에 들어오게 한다.
                let numeric = !cell.is_empty()
                    && cell.chars().all(|ch| ch.is_ascii_digit() || matches!(ch, ',' | '.' | '-' | '%' | ' '));
                line = line.child(
                    div()
                        .flex_1()
                        .min_w(px(48.))
                        .px_2()
                        .py(px(3.))
                        .border_r_1()
                        .border_b_1()
                        .border_color(t.border)
                        .when(numeric, |d| d.flex().justify_end())
                        .child(cell),
                );
            }
            out = out.child(line);
        }
        if rows.len() > shown {
            out = out.child(div().px_1().text_color(t.muted).child(tf!("… 외 {}줄", rows.len() - shown)));
        }
        out.into_any_element()
    }
    let mut out = div().id(id).size_full().overflow_y_scroll().flex().flex_col().gap_1().text_sm().line_height(px(20.));
    for block in blocks.iter().take(500) {
        out = match block {
            docview::Block::Heading(level, text) => out.child(
                div()
                    .pt_3()
                    .pb_1()
                    .border_b_1()
                    .border_color(t.border)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(match level {
                        1 => 20.,
                        2 => 20.,
                        3 => 15.,
                        _ => 12.5,
                    }))
                    .child(text.clone()),
            ),
            docview::Block::Para(text) => out.child(div().py(px(1.)).child(text.clone())),
            docview::Block::Item(level, text) => out.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .pl(px(8. + *level as f32 * 14.))
                    .child(div().text_color(t.accent).child("•"))
                    .child(div().flex_1().min_w(px(0.)).child(text.clone())),
            ),
            docview::Block::Table(rows) => out.child(table(rows, t, true)),
            docview::Block::Sheet(name, rows) => out
                .child(div().pt_3().pb_1().font_weight(FontWeight::BOLD).text_size(px(13.)).text_color(t.accent).child(name.clone()))
                .child(table(rows, t, true)),
        };
    }
    if blocks.len() > 500 {
        out = out.child(div().text_color(t.muted).child(tf!("… 외 {}개 조각", blocks.len() - 500)));
    }
    out.into_any_element()
}

#[derive(PartialEq, Clone, Copy)]
enum InputMode {
    None,
    Search,
    Rename,
    NewFolder,
    Path,
    ZipName,
    Password,
    BatchRename,
    /// 설정창의 "설정 찾기".
    SettingsFind,
    /// 작업공간 이름 입력.
    WorkspaceName,
    /// 확장자 색상 규칙 입력.
    ExtColor,
    /// 우클릭 메뉴 하위메뉴 그룹 이름 입력.
    ContextGroupName,
    /// 사용자 명령 이름 입력.
    UserCommandName,
    /// 사용자 명령 실행 글 입력.
    UserCommandCommand,
    /// 목록 필터 입력. 칠 때마다 바로 거른다.
    Filter,
    /// 패턴으로 고르기(`*.jpg` 등).
    SelectPattern,
    /// 명령 팔레트 기능 이름 입력.
    CommandPalette,
    /// 라벨·태그 글자 입력.
    TagEdit,
    /// 저장 검색 이름 입력.
    SavedSearchName,
    /// 사용설명서 검색 입력.
    ManualSearch,
    /// 대량 휴지통 이동 안전 확인 개수 입력.
    CleanupCount,
    /// 사용량 지도 검색 입력.
    SpaceSearch,
}

/// 주소창 자동 완성: 친 글의 부모 폴더 아래 하위 폴더 이름을 제시한다.
#[derive(Default)]
struct Suggest {
    /// 이름을 읽어 둔 부모 폴더(친 글 그대로, 끝의 `\` 포함).
    parent: String,
    /// 그 폴더의 하위 폴더 이름들.
    names: Vec<String>,
    /// 백그라운드로 읽는 중이면 (부모, 채널).
    rx: Option<(String, Receiver<Vec<String>>)>,
    /// 지금 보이는 제시(전체 경로 글).
    items: Vec<String>,
    /// 방향키로 고른 제시.
    sel: Option<usize>,
}

/// 자동 완성에 보일 최대 개수.
const SUGGEST_MAX: usize = 12;

/// 친 주소를 (부모 폴더 글, 이어 칠 이름)으로 나눈다. 로컬 드라이브 경로만 다룬다(네트워크 주소는 묻다가 멈출 수 있다).
fn suggest_split(text: &str) -> Option<(&str, &str)> {
    let cut = text.rfind(['\\', '/'])?;
    let (parent, prefix) = (&text[..=cut], &text[cut + 1..]);
    let bytes = parent.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    (drive && !parent.starts_with("\\\\")).then_some((parent, prefix))
}

/// 부모 폴더의 이름들 중 이어 칠 글로 시작하는 것(대소문자 무시)을 전체 경로 글로.
fn suggest_items(parent: &str, names: &[String], prefix: &str) -> Vec<String> {
    let lower = prefix.to_lowercase();
    names
        .iter()
        .filter(|n| n.to_lowercase().starts_with(&lower) && !n.eq_ignore_ascii_case(prefix))
        .take(SUGGEST_MAX)
        .map(|n| format!("{parent}{n}"))
        .collect()
}

/// 압축 추가 옵션 창의 상태. 이름 칸은 `input`이 들고 있고, 칸을 옮길 때 여기에 옮겨 적는다.
#[derive(Clone)]
struct CompressState {
    format: archive::CreateFormat,
    /// 나눌 크기(MB). 0이면 나누지 않고, 999면 직접 입력한 값을 쓴다.
    split_mb: u64,
    custom_mb: String,
    password: String,
    name: String,
    /// 지금 입력 중인 칸: 0 이름, 1 비밀번호, 2 직접 크기.
    field: usize,
}

impl Default for CompressState {
    fn default() -> Self {
        CompressState { format: archive::CreateFormat::Zip, split_mb: 0, custom_mb: String::new(), password: String::new(), name: String::new(), field: 0 }
    }
}

/// 끌기가 끝난 뒤 상태 줄과 앱 끌기 마무리를 맡는다.
fn finish_drag_out(app: &WeakEntity<App>, end: shell::DragEnd, cx: &mut gpui::AsyncApp) {
    // OS가 마우스 뗌을 가져가서 GPUI는 끌기가 끝난 줄 모른다. 직접 끝낸다.
    cx.update(|cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, cx| cx.stop_active_drag(window));
        }
    });
    let _ = app.update(cx, |this: &mut App, cx| {
        match end {
            shell::DragEnd::Dropped(_) => {
                this.status = tx("탐색기로 끌어내기 완료").into();
                this.refresh_all();
            }
            shell::DragEnd::Cancelled => this.status = tx("끌어내기 취소").into(),
            shell::DragEnd::Returned => this.status = tx("창 안으로 돌아옴").into(),
        }
        cx.notify();
    });
}

/// 앱 안 끌기가 시작되면 지켜본다. 마우스를 누른 채 커서가 창 밖으로 나가면
/// Windows 끌어 놓기로 바꿔, 탐색기나 다른 프로그램에 파일을 놓을 수 있게 한다.
/// 끌기는 자체 메시지 반복을 돌리므로 앱 상태를 빌리지 않은 비동기 작업에서 부른다.
pub(crate) fn watch_drag_out(app: WeakEntity<App>, paths: Vec<PathBuf>, cx: &mut gpui::App) {
    let Some(hwnd) = tray::main_window() else { return };
    if paths.is_empty() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(40)).await;
            // 놓았거나 취소돼 끌기가 끝났다.
            if !shell::left_button_down() || !cx.update(|cx| cx.has_active_drag()) {
                return;
            }
            if !shell::cursor_over_window(hwnd) {
                break;
            }
        }
        let end = shell::drag_out(hwnd, &paths, shell::DragEffect::Any);
        finish_drag_out(&app, end, cx);
    })
    .detach();
}

/// 압축 안에서 끌 때 실을 것. 실제 파일이 없으므로 임시 폴더에 풀어 그 경로를 넘긴다.
#[derive(Clone)]
pub(crate) struct ArchiveDrag {
    zip: PathBuf,
    inner: String,
    names: Vec<String>,
    pw: Option<String>,
}

impl ArchiveDrag {
    /// 고른 항목들을 `dest`에 풀고 풀린 경로들을 돌려준다. 하나라도 실패하면 오류다
    /// (반만 실은 채로 넘기면 받는 쪽에서 빠진 파일이 조용히 사라진다).
    pub(crate) fn extract_to(&self, dest: &std::path::Path) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::with_capacity(self.names.len());
        for name in &self.names {
            let inner_path = if self.inner.is_empty() { name.clone() } else { format!("{}/{name}", self.inner) };
            out.push(archive::extract_to_pw(&self.zip, &inner_path, dest, self.pw.as_deref())?);
        }
        if out.is_empty() {
            return Err(tx("끌어낼 것이 없습니다").into());
        }
        Ok(out)
    }

    /// 새 임시 폴더에 풀어 그 경로들을 돌려준다. 받는 프로그램이 늦게 읽을 수 있어
    /// 놓은 뒤 바로 지우지 않고, 하루 지난 옛 임시 폴더만 다음 끌기 때 지운다.
    fn extract_temp(&self) -> Result<Vec<PathBuf>, String> {
        sweep_old_temp("rs-alldir-gpui-drag-");
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("rs-alldir-gpui-drag-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&tmp).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
        self.extract_to(&tmp)
    }
}

/// 하루 지난 임시 폴더(`prefix`로 시작하는 것)를 지운다.
pub(crate) fn sweep_old_temp(prefix: &str) {
    let base = std::env::temp_dir();
    if let Ok(rd) = std::fs::read_dir(&base) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d.as_secs() > 24 * 3600);
            if old && n.starts_with(prefix) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// 압축 안 항목 끌기. 끌기 시작과 함께 백그라운드에서 임시 폴더에 풀어 두고,
/// 커서가 창 밖으로 나가면 그 실제 경로들로 Windows 끌어 놓기를 시작한다.
/// 압축 안 원본은 그대로이므로 복사로만 넘긴다 (이동·바로가기는 임시 파일을 가리킨다).
pub(crate) fn watch_drag_out_archive(app: WeakEntity<App>, drag: ArchiveDrag, cx: &mut gpui::App) {
    let Some(hwnd) = tray::main_window() else { return };
    let (tx_done, rx_done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx_done.send(drag.extract_temp());
    });
    cx.spawn(async move |cx| {
        let mut extracted: Option<Result<Vec<PathBuf>, String>> = None;
        let mut told_waiting = false;
        let paths = loop {
            cx.background_executor().timer(std::time::Duration::from_millis(40)).await;
            if extracted.is_none() {
                if let Ok(done) = rx_done.try_recv() {
                    extracted = Some(done);
                }
            }
            // 놓았거나 취소돼 끌기가 끝났다. 풀던 임시 폴더는 다음 끌기 때 정리된다.
            if !shell::left_button_down() || !cx.update(|cx| cx.has_active_drag()) {
                return;
            }
            if shell::cursor_over_window(hwnd) {
                continue;
            }
            match &extracted {
                // 아직 푸는 중이다. 놓지 말고 기다리라고 알리고 계속 지켜본다.
                None => {
                    if !told_waiting {
                        told_waiting = true;
                        let _ = app.update(cx, |this: &mut App, cx| {
                            this.status = tx("압축 푸는 중… 놓지 말고 기다려 주세요").into();
                            cx.notify();
                        });
                    }
                }
                Some(Err(e)) => {
                    let e = e.clone();
                    cx.update(|cx| {
                        if let Some(window) = cx.active_window() {
                            let _ = window.update(cx, |_, window, cx| cx.stop_active_drag(window));
                        }
                    });
                    let _ = app.update(cx, |this: &mut App, cx| {
                        this.status = tf!("끌어내기 실패: {e}"; e);
                        cx.notify();
                    });
                    return;
                }
                Some(Ok(paths)) => break paths.clone(),
            }
        };
        let end = shell::drag_out(hwnd, &paths, shell::DragEffect::Copy);
        finish_drag_out(&app, end, cx);
    })
    .detach();
}

/// 끌어다 놓기 짐. 경로 목록은 그릴 때 만들지 않고, 실제로 끌기 시작할 때
/// 한 번만 만든다 (줄마다 선택 전체를 복사하면 O(보이는 줄 × 고른 수)가 된다).
#[derive(Clone)]
struct DragPaths {
    label: String,
    inner: std::sync::Arc<DragInner>,
}

struct DragInner {
    /// (패널, 항목 번호, 끌기 시작할 때 고른 항목이었는지). 비어 있으면 실을 것이 없다.
    source: Option<(usize, usize, bool)>,
    resolved: std::sync::Mutex<Option<Vec<PathBuf>>>,
}

impl DragPaths {
    fn new(label: String, source: Option<(usize, usize, bool)>) -> DragPaths {
        DragPaths { label, inner: std::sync::Arc::new(DragInner { source, resolved: std::sync::Mutex::new(None) }) }
    }

    fn empty() -> DragPaths {
        DragPaths::new(String::new(), None)
    }

    /// 실을 실제 경로. 압축 안 항목은 실제 파일이 없어 비어 있고,
    /// 그때는 [`DragPaths::archive_drag`]로 풀어서 넘긴다.
    /// 처음 부를 때 한 번만 만들고 그 뒤로는 같은 것을 돌려준다.
    fn paths(&self, app: &App) -> Vec<PathBuf> {
        let mut slot = self.inner.resolved.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(paths) = &*slot {
            return paths.clone();
        }
        let paths = match self.inner.source {
            Some((panel, i, selected)) => match app.panels.get(panel) {
                Some(p) if p.archive_inner().is_some() => Vec::new(),
                Some(p) if selected => p.selected_paths(),
                Some(p) => p
                    .entries
                    .get(i)
                    .map(|e| vec![p.path().join(&e.name)])
                    .unwrap_or_default(),
                None => Vec::new(),
            },
            None => Vec::new(),
        };
        *slot = Some(paths.clone());
        paths
    }

    /// 압축 안에서 끄는 것이면 풀어야 할 항목 목록. 아니면 None.
    fn archive_drag(&self, app: &App) -> Option<ArchiveDrag> {
        let (panel, i, selected) = self.inner.source?;
        let p = app.panels.get(panel)?;
        let inner = p.archive_inner()?.to_string();
        let names: Vec<String> = if selected {
            p.selected_names()
        } else {
            p.entries.get(i).map(|e| vec![e.name.clone()]).unwrap_or_default()
        }
        .into_iter()
        .filter(|n| !n.is_empty() && n != "..")
        .collect();
        if names.is_empty() {
            return None;
        }
        let zip = p.path().clone();
        let pw = archive_password(&zip);
        Some(ArchiveDrag { zip, inner, names, pw })
    }
}

impl Render for DragPaths {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if self.label.is_empty() {
            return div().size_0();
        }
        div()
            .when_some(crate::ui_font(crate::lang::current()), |d, font| d.font_family(font))
            .px_2().py_1().bg(rgb(0x313244)).text_color(rgb(0xcdd6f4)).child(self.label.clone())
    }
}

/// 우클릭 메뉴 설정에서 끌어 옮기는 항목.
#[derive(Clone)]
pub(crate) struct DragMenuItem {
    pub(crate) id: String,
    pub(crate) label: String,
}
impl Render for DragMenuItem {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .when_some(crate::ui_font(crate::lang::current()), |d, font| d.font_family(font))
            .px_3().py_1().rounded(px(6.)).bg(rgb(0x313244)).text_color(rgb(0xcdd6f4)).child(self.label.clone())
    }
}

/// 패널 경계 끌기 상태. 비율은 누를 때 값을 기준으로 움직인 만큼 옮긴다.
#[derive(Clone)]
struct PanelResize {
    /// 행 경계(위아래 조절)인지. 거짓이면 열 경계(좌우 조절).
    row: bool,
    boundary: usize,
    from: f32,
    weights: Vec<u32>,
    /// 패널 영역의 길이(px). 움직인 거리를 permille로 바꾸는 데 쓴다.
    total: f32,
}

struct App {
    theme: Theme,
    settings: settings::Settings,
    panels: Vec<Panel>,
    active: usize,
    status: String,
    /// 상태 줄 기록·오류 유지 (status_line.rs). 그릴 때 새 문구를 받아들인다.
    status_feed: status_line::Feed,
    /// 오류 유지가 끝나면 다시 그리게 깨우는 타이머가 돌고 있는지.
    status_wake: bool,
    focus: FocusHandle,
    weak: Option<WeakEntity<App>>,
    open_menu: Option<usize>,
    /// 파일 메뉴에서 펼쳐 둔 하위 메뉴 id.
    open_submenu: Option<&'static str>,
    /// 우클릭 메뉴에서 펼쳐 둔 하위 메뉴 id.
    open_context_submenu: Option<String>,
    /// 설정에서 이름 짓는 중인 그룹: None이면 새 그룹, Some(i)이면 목록 i자리 그룹 이름 변경.
    context_group_edit: Option<Option<usize>>,
    /// 설정에서 "넣을 수 있는 항목"의 추가 대상 그룹 자리. None이면 맨 위에 넣는다.
    context_group_target: Option<usize>,
    /// 우클릭 메뉴 설정 미리보기 상황: 0 파일 1 폴더 2 빈 공간 3 여러 항목 4 압축 파일 5 압축 안 6 서버 7 검색 결과 8 즐겨찾기.
    context_situation: usize,
    /// 바로 가기 메뉴 설정 도움말 창이 열려 있는지.
    context_help_open: bool,
    /// 사용자 명령 관리 창이 열려 있는지.
    user_commands_open: bool,
    /// 고치는 중인 사용자 명령 자리. None이면 새로 추가한다.
    user_command_edit: Option<usize>,
    /// 이름 입력을 마치고 명령 글을 기다리는 이름.
    user_command_pending_name: String,
    folder_view_paths: Vec<PathBuf>,
    /// 압축 추가 옵션 창의 선택값.
    compress: CompressState,
    /// 목록에서 글자를 쳐서 이름으로 찾아가는 입력(글자, 마지막으로 친 때).
    typeahead: (String, std::time::Instant),
    /// 너비를 바꾸는 중인 칸: (칸 번호, 누른 x, 그때 너비).
    /// 열 너비를 끄는 중: (패널, 칸, 처음 x, 처음 너비).
    resizing: Option<(usize, usize, f32, f32)>,
    /// 마지막으로 파일에 적은 패널·탭 목록.
    session_saved: String,
    /// 상태 줄의 남은 용량: (본 폴더, 값, 본 때).
    free: (PathBuf, Option<u64>, std::time::Instant),
    /// 빈 곳에서 끌어 고르는 중인 네모. 시작점은 목록 안쪽 좌표(스크롤 무관)로 둔다.
    band: Option<Band>,
    /// 이번 왼쪽 누름이 줄에서 시작했는지. 줄이 먼저 받고 빈 곳 처리는 이 값을 보고 건너뛴다.
    row_pressed: bool,
    /// 이번 누름이 줄의 파일 이름이나 아이콘 위였는지(아니면 빈 곳으로 보고 네모 선택을 시작한다).
    on_name_text: bool,
    /// 빈 곳 끌기로 시작한 누름이라 뒤따르는 클릭을 무시한다.
    suppress_click: bool,
    /// 메뉴 밖을 눌러 방금 닫은 메뉴(번호, 때). 같은 제목을 눌러 닫는 동작이 다시 여는 동작과 겹치지 않게 한다.
    menu_closed: Option<(usize, std::time::Instant)>,
    context_menu: Option<(f32, f32)>,
    /// Windows 메뉴를 미리 만들어 둔 우클릭 메뉴 (자리, 빈 곳인지, 패널).
    shell_prepared: Option<(f32, f32, bool, usize)>,
    /// 우클릭 메뉴가 빈 곳에서 열렸는지.
    context_blank: bool,
    /// 주소창 ▼ 목록: (패널, 누른 자리).
    path_popup: Option<(usize, Point<Pixels>)>,
    /// 보기 방식 드롭다운: (패널, 누른 자리).
    view_popup: Option<(usize, Point<Pixels>)>,
    /// 바깥 누름으로 닫은 ▼ 목록: (패널, 누른 자리).
    popup_closed: Option<(usize, Point<Pixels>)>,
    /// 마지막으로 왼쪽 버튼을 누른 항목. 두 번 누르기가 같은 항목인지 본다.
    last_press: Option<PathBuf>,
    /// 이번 누름으로 이미 열었다. 뗄 때의 클릭과 그 누름에서 시작한 끌기는 무시한다.
    opened_by_press: bool,
    clipboard: Vec<PathBuf>,
    clipboard_cut: bool,
    /// 잘라내기 붙여넣기가 성공하면 클립보드에서 지울 경로들.
    pending_cut: Option<Vec<PathBuf>>,
    preview_cache: Option<(String, preview::Preview)>,
    /// 미리보기·검색 미리보기의 문서 화면. 글자를 칠 때 문서를 다시 만들지 않게 따로 둔다.
    doc_pane: Option<Entity<docpane::DocPane>>,
    hit_doc_pane: Option<Entity<docpane::DocPane>>,
    /// 늦게 끝난 옛 미리보기가 새것을 덮지 않게 하는 번호.
    preview_ticket: u64,
    /// 지금 백그라운드에서 읽는 중인 미리보기 열쇠.
    preview_pending: Option<String>,
    /// 자산 캐시에서 빼고 임시 파일을 지울 그림들. 그릴 때 비운다.
    retired_images: Vec<PathBuf>,
    /// 선택 용량 캐시: (패널, 목록 세대, 고른 수, 지문, 용량)
    sel_bytes_cache: Option<(usize, u64, usize, u64, u64)>,
    preview_page: usize,
    /// 그림·PDF 미리보기 확대 배율 (Ctrl+ +/- , Ctrl+0은 원래 크기).
    preview_zoom: f32,
    /// 미리보기 회전 (시계 방향 90도 단위 0~3). 그림·PDF 모두.
    preview_rotate: u8,
    /// 미리보기 좌우 반전 (그림만).
    preview_flip: bool,
    /// 확대한 미리보기의 스크롤 위치. 끌어서 옮길 때도 쓴다.
    preview_scroll: gpui::ScrollHandle,
    /// 미리보기 끌기 중: (누른 자리, 그때의 스크롤 위치).
    preview_drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// 메인 미리보기와 검색 오버레이의 재생 상태. 파일이 바뀌면 세션을 버려 즉시 멈춘다.
    media_player: media_ui::MediaPlayer,
    search_media_player: media_ui::MediaPlayer,
    archive_media: archive_media::State,
    archive_media_ticket: u64,
    /// 검색어를 고치는 동안 옛 결과의 재생을 다시 시작하지 않는다.
    search_media_suppressed: bool,
    input_mode: InputMode,
    input: input::TextInput,
    /// 입력을 시작할 때 고른 대상. 도중에 선택이 바뀌어도 이것만 바꾼다.
    input_targets: Vec<PathBuf>,
    /// 이름 변경·새 폴더 입력이 압축 파일 안에서 시작됐으면 (zip 경로, 내부 폴더).
    input_archive: Option<(PathBuf, String)>,
    job_rx: Option<Receiver<jobs::JobDone>>,
    /// 도는 파일 작업의 진행·취소 표시 (복사·이동·삭제만).
    job_control: Option<std::sync::Arc<ops::Control>>,
    /// 도는 작업 이름. 다른 작업을 막을 때 무엇이 도는지 알려 준다.
    job_label: String,
    job_started: Option<std::time::Instant>,
    /// 순차 작업 대기열과 최근 기록. 기록은 메모리에만 두고 파일에 남기지 않는다.
    job_queue: std::collections::VecDeque<jobs::QueuedJob>,
    current_job: Option<jobs::QueuedJob>,
    blocked_job: Option<jobs::QueuedJob>,
    job_history: Vec<jobs::JobHistory>,
    next_job_id: u64,
    jobs_open: bool,
    jobs_scroll: gpui::ScrollHandle,
    job_detail_id: Option<u64>,
    job_retry_confirm: Option<u64>,
    cleanup_confirm: Option<tooljobs::CleanupConfirm>,
    /// 삭제 직전 재검증 진행. Some이면 확인창 대신 진행·취소를 보여 준다.
    cleanup_verify_progress: Option<std::sync::Arc<scan_cache::ScanProgress>>,
    /// 네트워크 접속을 기다리는 중이면 그 채널(netjobs.rs).
    net: Option<netjobs::NetWait>,
    /// 도구 창(동기 탐색·작업공간·내보내기·중복·비교)이 열려 있는지.
    tools_open: bool,
    tools_title: String,
    /// 도구 창 안에 바로 보이는 안내. 상태 줄만 바꾸면 팝업 뒤에서 놓친다.
    tools_notice: Option<String>,
    /// 중복·그림 검사 범위 고르는 화면. Some이면 결과보다 먼저 보인다.
    scan_choice: Option<scan_scope::ScopeChoice>,
    scan_scope_current: Option<scan_scope::ScanScope>,
    tools_lines: Vec<String>,
    tools_scroll: gpui::ScrollHandle,
    /// 중복 찾기 결과와 선택 상태. 다음 그림 정리 모드도 같은 구조를 쓴다.
    duplicate_state: Option<duplicates::DuplicateState>,
    duplicate_progress: Option<std::sync::Arc<tools::DuplicateProgress>>,
    duplicate_scanning: bool,
    /// 그림 정리 모드 결과와 선택 상태. 비슷한 그림은 자동 선택하지 않는다.
    photo_state: Option<photo_cleanup::PhotoCleanupState>,
    photo_progress: Option<std::sync::Arc<photo_cleanup::PhotoProgress>>,
    photo_scanning: bool,
    tools_rx: Option<Receiver<tooljobs::Done>>,
    /// 도구 작업 취소 표시. 새 작업마다 새로 만든다.
    tools_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// 지금 도는 폴더 크기 계산 수.
    dir_size_running: usize,
    /// 지금 도는 네트워크 작업 수 (버려진 기다림의 스레드 포함).
    net_inflight: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 폴더 크기 캐시: 경로 → (크기, 본 때). 크기가 None이면 계산 중.
    dir_sizes: std::collections::HashMap<PathBuf, (Option<u64>, std::time::Instant, bool)>,
    /// 공간 정리 팝업 상태. 삭제 없이 보기·이동·담기만 한다.
    space_open: bool,
    space_large_tab: bool,
    space_root: Option<PathBuf>,
    space_current_folder: Option<PathBuf>,
    space_selected_folder: Option<PathBuf>,
    space_pending_root: Option<PathBuf>,
    space_from_index: bool,
    space_kind_filter: u8,
    space_min_size: u64,
    space_min_age_days: u64,
    space_query: String,
    space_selected: std::collections::HashSet<PathBuf>,
    space_review: bool,
    space_history: Vec<PathBuf>,
    space_expanded: std::collections::HashSet<PathBuf>,
    space_tree_children: std::collections::HashMap<PathBuf, Vec<space::SpaceItem>>,
    space_tree_loading: std::collections::HashSet<PathBuf>,
    space_tree_rx: Option<Receiver<(PathBuf, Vec<space::SpaceItem>)>>,
    space_report: Option<space::SpaceReport>,
    space_progress: Option<std::sync::Arc<space::SpaceProgress>>,
    space_scroll: gpui::ScrollHandle,
    dir_size_tx: std::sync::mpsc::Sender<(u64, PathBuf, Option<u64>, bool)>,
    dir_size_rx: Receiver<(u64, PathBuf, Option<u64>, bool)>,
    dir_size_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    dir_size_gen: u64,
    /// 동기 탐색이 보는 지난 패널 경로들.
    last_paths: Vec<PathBuf>,
    search_rx: Option<Receiver<(u64, String, Vec<search::SearchHit>)>>,
    /// 늦게 끝난 옛 검색이 새 결과를 덮지 않게 하는 번호.
    search_ticket: u64,
    search_busy: bool,
    /// 문서 내용 검색 진행 숫자(본 파일/전체). 내용 검색 중일 때만 있다.
    search_progress: Option<std::sync::Arc<search::ContentProgress>>,
    /// 이름 검색(폴더 순회)을 멈추라는 표시. 새 검색·Esc·닫기가 세운다.
    search_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Esc나 멈추기 단추로 멈췄는지. 결과 줄에 "멈춤"을 붙인다.
    search_stopped: bool,
    watch: Option<watch::Watch>,
    places: Vec<(String, PathBuf)>,
    search_hits: Vec<search::SearchHit>,
    /// 위 검색 결과에서 고른 줄과 그 미리보기. 고르기만 하고 이동하지 않는다.
    search_sel: Option<usize>,
    /// 가운데 검색 오버레이가 열려 있는지, 범위가 전체(색인)인지, 고른 종류 조건.
    search_open: bool,
    /// 결과 정렬: (0 이름, 1 크기, 2 수정한 날짜, 3 폴더, 오름차순인지).
    hit_sort: (u8, bool),
    search_all: bool,
    search_kinds: u8,
    /// 문서 내부 검색. 평소 꺼져 있고, 켤 때만 문서 내용을 읽는다.
    search_content: bool,
    /// 마지막으로 찾은 말. 칸의 글이 그대로면 Enter는 고른 결과로 간다.
    search_query: String,
    hit_scroll: UniformListScrollHandle,
    hit_preview: Option<(PathBuf, preview::Preview)>,
    hit_ticket: u64,
    indexing: indexing::Indexing,
    /// 지우기 전에 물을 때의 (대상, 영구 삭제인지).
    update: update::Flow,
    /// 마지막으로 업데이트를 확인하기 시작한 때. 주기 확인에 쓴다.
    update_checked_at: Option<std::time::Instant>,
    /// 설치를 눌렀는데 최신 버전을 다시 확인하는 중이면, 아까 본 새 버전.
    /// 확인이 실패하면 이 버전으로 설치하고, 성공하면 그때의 최신으로 설치한다.
    update_install_pending: Option<String>,
    /// 마지막으로 본 창 상태와, 파일에 적은 상태.
    window_now: Option<winstate::WindowState>,
    /// 지금 창에서 패널마다의 폭. 좁으면 목록의 날짜·크기 칸을 감춘다.
    panel_widths: Vec<f32>,
    /// 패널 경계를 끄는 중: 어느 경계인지, 누른 자리, 그때 비율, 패널 영역 길이.
    panel_resize: Option<PanelResize>,
    /// 마우스가 올라간 패널 경계: (행 경계인지, 경계 번호).
    panel_boundary_hover: Option<(bool, usize)>,
    /// 숨긴 채 연 창. GPUI는 `activate_window`를 부를 때에야 저장한 크기를 적용한다.
    place_on_show: Option<AnyWindowHandle>,
    /// 주 창의 GPUI 핸들. 트레이에서 열 때 앞으로 가져오는 데 쓴다.
    window_handle: Option<AnyWindowHandle>,
    window_saved: Option<winstate::WindowState>,
    confirm_delete: Option<(Vec<PathBuf>, bool)>,
    dialog_focus: usize,
    /// 압축 안에서 지우기 전에 물을 때의 (zip 경로, 내부 경로들). 휴지통이 없어 항상 묻는다.
    confirm_archive_delete: Option<(PathBuf, Vec<String>)>,
    /// 이름이 겹쳐 어떻게 할지 묻는 중인 (원본들, 대상 폴더, 이동인지, 겹친 이름들).
    pending_conflict: Option<(Vec<PathBuf>, PathBuf, bool, Vec<String>)>,
    /// 겹침 확인 창이 압축 풀기 때문에 떴으면 풀 것.
    pending_archive_copy: Option<ArchiveDrag>,
    /// 겹침 확인 창이 폴더 없이 풀기 때문에 떴으면 풀 압축 파일들.
    pending_flat_extract: Option<Vec<PathBuf>>,
    show_settings: bool,
    settings_page: usize,
    /// 첫 실행 안내 창을 보여 줄지.
    show_welcome: bool,
    /// 안내 창의 "다시 보지 않기" 체크 상태.
    welcome_dont_show: bool,
    theme_checked: std::time::Instant,
    tray: Option<tray::Tray>,
    quit_requested: bool,
    keymap: keymap::Keymap,
    undo: undo::UndoStack,
    shell: Option<shell::Shell>,
    hotkeys: Option<hotkey::Hotkeys>,
    thumbs: thumbs::ThumbCache,
    pending_archive: Option<PathBuf>,
    capture_shortcut: Option<keymap::Action>,
    /// 닫은 탭(최근 것이 뒤). Ctrl+Shift+T로 다시 연다.
    closed_tabs: Vec<Tab>,
    /// 최근 폴더에 마지막으로 적은 경로. 같은 곳을 거듭 적지 않는다.
    recent_seen: Option<PathBuf>,
    /// 마지막으로 쓴 고르기 패턴.
    last_pattern: String,
    /// 주소창 자동 완성.
    suggest: Suggest,
    /// 담기 바구니 팝업이 열려 있는지.
    basket_open: bool,
    /// 사라진 바구니 항목 때문에 멈춘 동작과 그 항목들.
    basket_missing: Option<(String, Vec<basket::BasketItem>)>,
    /// 이동·휴지통 작업이 성공하면 바구니에서 뺄 경로들.
    pending_basket_clear: Option<Vec<PathBuf>>,
    /// 명령 팔레트에서 방향키로 고른 줄.
    palette_sel: usize,
    /// 라벨·태그 창이 열려 있는지.
    tag_open: bool,
    /// 라벨·태그 창에서 고른 색상 라벨(0 없음, 1~6).
    tag_label: u8,
    /// 사용설명서 창이 열려 있는지.
    manual_open: bool,
    /// 사용설명서에서 보고 있는 장 자리.
    manual_section: usize,
    manual_scroll: gpui::ScrollHandle,
    manual_toc_scroll: gpui::ScrollHandle,
}

/// 도움말 > 변경 기록이 여는 곳.
const CHANGELOG_URL_KO: &str = "https://github.com/redstarj/rs-alldir/blob/main/CHANGELOG.md";
const CHANGELOG_URL_EN: &str = "https://github.com/redstarj/rs-alldir/blob/main/CHANGELOG.en.md";

/// 다시 열 수 있게 기억할 닫은 탭 수.
const CLOSED_TABS_MAX: usize = 20;

impl App {
    /// 고른 첫 파일을 편집 프로그램으로 연다.
    fn edit_selected(&mut self, cx: &mut Context<Self>) {
        let panel = &self.panels[self.active];
        if panel.archive_inner().is_some() {
            self.status = tx("압축 파일 안의 파일은 풀어서 편집하세요").into();
            return;
        }
        let Some(file) = panel.selected_paths().into_iter().find(|p| !p.is_dir()) else {
            self.status = tx("편집할 파일을 고르세요").into();
            return;
        };
        let Some((program, args)) = editor::command(&self.settings.editor_path, &file) else {
            if let Err(why) = editor_window::open(&file, self.theme.clone(), cx) {
                self.status = why.into();
            }
            return;
        };
        let mut command = std::process::Command::new(program);
        command.args(args);
        if let Some(folder) = file.parent() {
            command.current_dir(folder);
        }
        if let Err(e) = command.spawn() {
            self.status = tf!("편집 프로그램을 실행하지 못했습니다: {e}"; e);
        }
    }

    fn wanted_columns(&self) -> Columns {
        Columns {
            date: self.settings.col_date,
            kind: self.settings.col_type,
            size: self.settings.col_size,
            created: self.settings.col_created,
            link: self.settings.col_link,
            attrs: self.settings.col_attrs,
            tags: self.settings.col_tags,
        }
    }

    fn show_hidden(&self) -> bool {
        self.settings.show_hidden
    }
    fn sort(&self) -> String {
        self.settings.sort.clone()
    }
    /// 열 머리글·메뉴의 정렬: 사용 중인 패널만 바꾸고, 마지막 값은 다음 실행의 기본이 된다.
    fn sort_by(&mut self, key: &str) {
        let default = self.settings.sort.clone();
        for p in &mut self.panels {
            p.sort = p.effective_sort(&default).to_string();
        }
        let a = self.active;
        let next = toggled_sort(&self.panels[a].sort, key);
        self.panels[a].sort = next.clone();
        // 정렬만 바꾸는 것이므로 폴더를 다시 읽지 않는다 (먼 곳도 마찬가지).
        self.panels[a].resort(&next);
        self.settings.sort = next;
        self.remember_current_folder();
        self.save_settings();
    }
    fn remember_current_folder(&mut self) {
        if !self.settings.remember_folder_view { return; }
        let a = self.active.min(self.panels.len().saturating_sub(1));
        if self.panels.is_empty() || self.panels[a].archive_inner().is_some() || self.panels[a].is_mypc() { return; }
        let path = self.panels[a].path().display().to_string();
        let sort = self.panels[a].effective_sort(&self.settings.sort).to_string();
        let view = self.settings.view.clone();
        self.settings.remember_folder(&path, &view, &sort);
    }
    /// 패널 경로가 바뀌면 기억해 둔 보기·정렬을 적용한다 (tick에서 부른다).
    fn apply_folder_views(&mut self) -> bool {
        if !self.settings.remember_folder_view { return false; }
        let paths: Vec<PathBuf> = self.panels.iter().map(|p| p.path().clone()).collect();
        if paths == self.folder_view_paths { return false; }
        let first = self.folder_view_paths.is_empty();
        self.folder_view_paths = paths;
        if first { return false; }
        let mut changed = false;
        for i in 0..self.panels.len() {
            if self.panels[i].archive_inner().is_some() || self.panels[i].is_mypc() { continue; }
            let path = self.panels[i].path().display().to_string();
            if let Some((view, sort)) = self.settings.folder_view(&path) {
                if self.panels[i].sort != sort {
                    self.panels[i].sort = sort.clone();
                    self.panels[i].resort(&sort);
                    changed = true;
                }
                if i == self.active && self.settings.view != view {
                    self.settings.view = view;
                    changed = true;
                }
            }
        }
        changed
    }
    fn refresh_all(&mut self) {
        self.dir_sizes.clear();
        let (h, s) = (self.show_hidden(), self.sort());
        for p in &mut self.panels {
            // 먼 곳은 여기서 다시 읽지 않는다(끊겼으면 화면이 멈춘다). 명시 새로 고침이 비동기로 연다.
            if p.archive_inner().is_none() && netjobs::is_remote(p.path()) {
                continue;
            }
            p.refresh(h, &s);
        }
    }
    fn save_settings(&self) {
        self.settings.save();
    }

    pub(crate) fn add_paths_to_basket(&mut self, incoming: Vec<(PathBuf, u64, bool)>) {
        let added = basket::add_items(
            &mut self.settings.basket,
            incoming.into_iter().map(|(path, size, is_dir)| basket::BasketItem::new(path, size, is_dir)),
        );
        if added > 0 {
            self.save_settings();
        }
        self.status = if added > 0 {
            tf!("담기 바구니에 {}개 담았습니다 (모두 {}개)", added, self.settings.basket.len())
        } else {
            tx("이미 담겨 있습니다").into()
        };
    }


    fn open_tag_editor(&mut self) {
        if self.panels[self.active].archive_inner().is_some() {
            self.status = tx("압축 파일 안 항목에는 라벨·태그를 붙일 수 없습니다").into();
            return;
        }
        let mut targets = self.panels[self.active].selected_paths();
        if self.search_open {
            if let Some(hit) = self.search_sel.and_then(|i| self.search_hits.get(i)) {
                targets = vec![hit.path.clone()];
            }
        }
        if targets.is_empty() {
            self.status = tx("라벨·태그를 붙일 파일이나 폴더를 먼저 고르세요").into();
            return;
        }
        let first = classify::lookup(&targets[0]);
        self.tag_label = first.as_ref().map_or(0, |r| r.label);
        let tags = first.map_or_else(String::new, |r| r.tags.join(", "));
        self.start_input(InputMode::TagEdit, &tags);
        self.input_targets = targets;
        self.tag_open = true;
    }

    fn apply_tag_editor(&mut self, targets: Vec<PathBuf>) {
        let tags = classify::parse_tags(&self.input.text);
        let count = targets.len();
        let changed = classify::apply(&mut self.settings.tag_records, &targets, self.tag_label, tags);
        self.tag_open = false;
        self.input_mode = InputMode::None;
        if changed < count {
            self.save_settings();
            self.status = tx("라벨·태그 기록이 상한 20,000개에 닿아 일부만 저장했습니다").into();
            return;
        }
        self.save_settings();
        for panel in &mut self.panels {
            let base = panel.path().clone();
            for entry in &mut panel.entries {
                if entry.group_header {
                    continue;
                }
                if let Some(record) = classify::lookup(&base.join(&entry.name)) {
                    entry.label = record.label;
                    entry.tags = record.tags.join(", ");
                } else {
                    entry.label = 0;
                    entry.tags.clear();
                }
            }
        }
        self.status = tf!("{}개 항목의 라벨·태그를 저장했습니다", count).into();
    }

    fn toggle_flat(&mut self) {
        let a = self.active;
        if self.panels[a].is_mypc() || self.panels[a].archive_inner().is_some() || network::is_server_path(self.panels[a].path()) {
            self.status = tx("하위 폴더 한 목록 보기는 실제 폴더에서만 쓸 수 있습니다").into();
            return;
        }
        let sort = self.panels[a].effective_sort(&self.settings.sort).to_string();
        if self.panels[a].is_flat() {
            self.panels[a].stop_flat(self.settings.show_hidden, &sort);
            self.status = tx("하위 폴더 한 목록 보기를 껐습니다").into();
        } else {
            self.settings.view = "details".to_string();
            self.panels[a].start_flat("", self.settings.show_hidden, &sort);
            self.status = tx("하위 폴더를 한 목록으로 펼쳤습니다. 검색과 달리 이 폴더 아래를 전부 봅니다").into();
            self.save_settings();
        }
    }

    fn prompt_saved_search(&mut self) {
        let query = self.input.text.trim().to_string();
        if query.is_empty() {
            self.status = tx("저장할 검색어를 먼저 입력하세요").into();
            return;
        }
        self.search_query = query.clone();
        if self.settings.saved_searches.len() >= classify::MAX_SAVED_SEARCHES
            && !self.settings.saved_searches.iter().any(|s| s.name == query)
        {
            self.status = tx("저장 검색은 최대 100개까지 보관합니다").into();
            return;
        }
        self.start_input(InputMode::SavedSearchName, &query);
    }

    fn apply_saved_search_name(&mut self) {
        let name = self.input.text.trim().to_string();
        self.input_mode = InputMode::Search;
        if name.is_empty() {
            self.status = tx("저장 검색 이름을 입력하세요").into();
            self.input.set(self.search_query.clone());
            return;
        }
        let saved = classify::SavedSearch {
            name: name.clone(),
            query: self.search_query.clone(),
            all: self.search_all,
            kinds: self.search_kinds,
            content: self.search_content,
        };
        if let Some(old) = self.settings.saved_searches.iter_mut().find(|s| s.name == name) {
            *old = saved;
        } else if self.settings.saved_searches.len() < classify::MAX_SAVED_SEARCHES {
            self.settings.saved_searches.push(saved);
        } else {
            self.status = tx("저장 검색은 최대 100개까지 보관합니다").into();
            self.input.set(self.search_query.clone());
            return;
        }
        self.save_settings();
        self.input.set(self.search_query.clone());
        self.status = tf!("검색을 저장했습니다: {}", name).into();
    }

    fn open_saved_search(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(saved) = self.settings.saved_searches.get(index).cloned() else { return };
        self.search_all = saved.all;
        self.search_kinds = saved.kinds;
        self.search_content = saved.content;
        self.search_open = true;
        self.search_sel = None;
        self.input_mode = InputMode::Search;
        self.input.set(saved.query.clone());
        self.run_search(cx);
        self.status = tf!("저장 검색을 열었습니다: {}", saved.name).into();
    }

    fn open_search_preset(&mut self, preset: &str, cx: &mut Context<Self>) {
        let (query, kinds, content) = match preset {
            "recent_video" => ("date:last7d ext:mp4;mkv;mov;avi;wmv;webm;m4v", kinds::Kind::Video.bit(), false),
            "large" => ("size:>100mb", 0, false),
            "content" => ("", 0, true),
            _ => return,
        };
        self.search_all = true;
        self.search_kinds = kinds;
        self.search_content = content;
        self.search_open = true;
        self.search_sel = None;
        self.input_mode = InputMode::Search;
        self.input.set(query);
        self.run_search(cx);
    }

    fn basket_add_selected(&mut self) {
        if self.search_open {
            if let Some(hit) = self.search_sel.and_then(|i| self.search_hits.get(i)) {
                let item = (hit.path.clone(), hit.size, hit.is_dir);
                self.add_paths_to_basket(vec![item]);
                return;
            }
        }
        let panel = &self.panels[self.active];
        let incoming: Vec<(PathBuf, u64, bool)> = panel
            .selected_paths()
            .into_iter()
            .map(|path| {
                let entry = panel.entries.iter().find(|e| panel.path().join(&e.name) == path);
                (path, entry.map_or(0, |e| e.size), entry.is_some_and(|e| e.is_dir))
            })
            .collect();
        if incoming.is_empty() {
            self.status = tx("담을 파일을 먼저 고르세요").into();
        } else {
            self.add_paths_to_basket(incoming);
        }
    }

    fn basket_run(&mut self, id: &str) {
        if self.settings.basket.is_empty() {
            self.status = tx("담기 바구니가 비어 있습니다").into();
            return;
        }
        // 네트워크 경로는 존재 확인만으로 화면이 멈출 수 있어 확인에서 뺀다.
        // 로컬에서 사라진 것만 먼저 알리고, 제외하고 계속할지 묻는다.
        let local: Vec<basket::BasketItem> = self
            .settings
            .basket
            .iter()
            .filter(|item| !netjobs::is_remote(&item.path))
            .cloned()
            .collect();
        let (_, missing) = basket::partition_existing(&local);
        if !missing.is_empty() {
            self.basket_missing = Some((id.to_string(), missing));
            return;
        }
        let paths: Vec<PathBuf> = self.settings.basket.iter().map(|item| item.path.clone()).collect();
        let active = self.active;
        let here = self.panels[active].path().clone();
        match id {
            "basket_copy_other" | "basket_move_other" => {
                let Some(other) = (0..self.panels.len()).find(|&i| i != active) else {
                    self.status = tx("반대 패널이 없습니다").into();
                    return;
                };
                let dest = self.panels[other].path().clone();
                if id == "basket_move_other" {
                    self.pending_basket_clear = Some(paths.clone());
                }
                self.transfer(paths, dest, id == "basket_move_other");
            }
            "basket_copy_here" | "basket_move_here" => {
                if id == "basket_move_here" {
                    self.pending_basket_clear = Some(paths.clone());
                }
                self.transfer(paths, here, id == "basket_move_here");
            }
            "basket_archive" => {
                let stem = panel::zip_stem(None, &here);
                let mut dest = here.join(format!("{stem}.zip"));
                let mut n = 2;
                while dest.exists() {
                    dest = here.join(format!("{stem} ({n}).zip"));
                    n += 1;
                }
                self.archive_create(paths, dest, archive::CreateOptions::default());
            }
            "basket_trash" => {
                self.pending_basket_clear = Some(paths.clone());
                self.delete(paths, false);
            }
            _ => {}
        }
        if self.pending_conflict.is_none() {
            self.basket_open = false;
        }
    }

    fn open_manual(&mut self) {
        if self.input_mode != InputMode::None && self.input_mode != InputMode::ManualSearch {
            return;
        }
        self.manual_open = true;
        self.start_input(InputMode::ManualSearch, "");
    }

    fn close_manual(&mut self) {
        self.manual_open = false;
        if self.input_mode == InputMode::ManualSearch {
            self.cancel_input();
        }
    }

    fn open_command_palette(&mut self) {
        if self.input_mode != InputMode::None && self.input_mode != InputMode::CommandPalette {
            return;
        }
        self.palette_sel = 0;
        self.start_input(InputMode::CommandPalette, "");
    }

    pub(crate) fn palette_commands(&self) -> Vec<command_palette::Command> {
        let mut out = Vec::new();
        let all_names = |label: &str| {
            strings::TABLE
                .iter()
                .find(|row| row.0 == label)
                .map_or_else(|| label.to_string(), |row| format!("{} {} {} {}", row.0, row.1, row.2, row.3))
        };
        let mut push = |id: &str, label: String, category: String, keywords: String| {
            out.push(command_palette::Command { id: id.to_string(), label, category, keywords });
        };
        for menu in theme::MENUS {
            for &(label, id) in menu.items {
                if id.is_empty() {
                    continue;
                }
                if let Some(sub) = theme::submenu(id) {
                    for &(child_label, child_id) in sub {
                        if !child_id.is_empty() && !child_label.is_empty() {
                            push(child_id, tx(child_label).into(), tx(menu.title).into(), format!("{} {child_id}", all_names(child_label)));
                        }
                    }
                } else {
                    push(id, tx(label).into(), tx(menu.title).into(), format!("{} {id}", all_names(label)));
                }
            }
        }
        for &(label, id) in theme::CONTEXT_ITEMS.iter().chain(theme::EXTRA_ITEMS.iter()) {
            push(id, tx(label).into(), tx("바로 가기 메뉴").into(), format!("{} {id}", all_names(label)));
        }
        for (i, path) in self.settings.favorites.iter().enumerate() {
            push(&format!("go_fav:{i}"), path.to_string_lossy().into_owned(), tx("즐겨찾기").into(), format!("favorite {}", tx("즐겨찾기")));
        }
        for (i, path) in self.settings.recent_dirs.iter().take(12).enumerate() {
            push(&format!("go_recent:{i}"), path.to_string_lossy().into_owned(), tx("최근 폴더").into(), format!("recent folder {}", tx("최근 폴더")));
        }
        for (i, encoded) in self.settings.workspaces.iter().enumerate() {
            if let Some(ws) = tools::workspace_decode(encoded) {
                push(&format!("workspace_restore:{i}"), ws.name, tx("작업공간").into(), format!("workspace {}", tx("작업공간")));
            }
        }
        for (i, command) in self.settings.user_commands.iter().enumerate() {
            push(&format!("user_cmd:{i}"), command.name.clone(), tx("사용자 명령").into(), format!("user command {}", tx("사용자 명령")));
        }
        for (i, (name, _)) in ui_settings::PAGES.iter().enumerate() {
            push(&format!("settings_page:{i}"), tf!("설정: {}", tx(name)), tx("설정").into(), format!("settings {name}"));
        }
        for (i, saved) in self.settings.saved_searches.iter().enumerate() {
            push(
                &format!("saved_search_open:{i}"),
                format!("{}: {}", tx("저장 검색"), saved.name),
                tx("검색").into(),
                format!("saved search {}", saved.query),
            );
        }
        command_palette::filter(out, &self.input.text, &self.settings.recent_commands)
    }

    fn run_palette_selection(&mut self, cx: &mut Context<Self>) {
        let commands = self.palette_commands();
        let Some(command) = commands.get(self.palette_sel.min(commands.len().saturating_sub(1))) else {
            self.status = tx("실행할 명령이 없습니다").into();
            return;
        };
        let id = command.id.clone();
        self.input_mode = InputMode::None;
        command_palette::remember(&mut self.settings.recent_commands, &id);
        self.save_settings();
        self.action(&id, cx);
    }

    fn apply_theme(&mut self) {
        let light = match self.settings.theme.as_str() {
            "light" => true,
            "system" => theme::system_prefers_light(),
            _ => false,
        };
        let base = if light { Theme::light() } else { Theme::load() };
        self.theme = match theme::parse_hex(&self.settings.accent) {
            Some(color) => base.with_accent(color),
            None => base,
        };
    }

    /// 시작할 때와 새 패널이 처음 열 곳.
    fn start_path(&self) -> PathBuf {
        if self.settings.start_in == "home" {
            std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| mypc::path())
        } else {
            mypc::path()
        }
    }

    /// 패널과 탭이 바뀌었으면 적어 둔다. 압축 파일 안을 보던 탭은 그 파일이 있는 폴더로 적는다.
    fn save_session(&mut self) {
        let panels: Vec<(usize, Vec<PathBuf>)> = self
            .panels
            .iter()
            .map(|p| {
                let tabs = p
                    .tabs
                    .iter()
                    .map(|t| if t.archive_inner.is_some() { t.path.parent().map(PathBuf::from).unwrap_or_default() } else { t.path.clone() })
                    .collect();
                (p.tab, tabs)
            })
            .collect();
        let text = session::encode(&panels);
        if text != self.session_saved {
            let file = settings::settings_path().with_file_name(session::FILE_NAME);
            // 임시 파일에 쓰고 바꿔치기해 중간에 꺼져도 반쪽 파일이 남지 않는다.
            let tmp = file.with_extension("txt.tmp");
            if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, &file).is_ok() {
                self.session_saved = text;
            }
        }
    }

    fn restore_session(&mut self) {
        let (h, s) = (self.show_hidden(), self.sort());
        let file = settings::settings_path().with_file_name(session::FILE_NAME);
        let Ok(text) = std::fs::read_to_string(file) else {
            for panel in &mut self.panels {
                panel.reload(h, &s);
            }
            return;
        };
        let mut restored = vec![false; self.panels.len()];
        for (at, (panel, (current, tabs))) in self.panels.iter_mut().zip(session::decode(&text)).enumerate() {
            // 없어졌거나 끊긴 곳은 뺀다. 보던 탭이 빠지면 첫 탭을 본다.
            let wanted = tabs.get(current).cloned();
            let open: Vec<PathBuf> = tabs.into_iter().filter(|p| session::openable(p)).collect();
            if open.is_empty() {
                continue;
            }
            panel.tab = wanted.and_then(|w| open.iter().position(|p| *p == w)).unwrap_or(0);
            panel.tabs = open.into_iter().map(|path| Tab { path, archive_inner: None, back: vec![], fwd: vec![] }).collect();
            panel.reload(h, &s);
            restored[at] = true;
        }
        for (panel, done) in self.panels.iter_mut().zip(restored) {
            if !done {
                panel.reload(h, &s);
            }
        }
    }

    /// 상태 줄의 남은 용량. 폴더가 바뀌었거나 몇 초 지났을 때만 다시 묻는다.
    fn update_free(&mut self, cx: &mut Context<Self>) {
        let path = self.panels[self.active].path().clone();
        if path == self.free.0 && self.free.2.elapsed() < std::time::Duration::from_secs(5) {
            return;
        }
        let value = mypc::free_space(&path);
        let changed = value != self.free.1;
        self.free = (path, value, std::time::Instant::now());
        if changed {
            cx.notify();
        }
    }

    fn open_entry(&mut self, panel: usize, index: usize) {
        let Some(entry) = self.panels[panel].entries.get(index).cloned() else { return };
        if entry.group_header {
            return;
        }
        let (h, s) = (self.show_hidden(), self.sort());
        if let Some(inner) = self.panels[panel].archive_inner().map(|x| x.to_string()) {
            if entry.is_dir {
                let next = if inner.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{inner}/{}", entry.name)
                };
                let zip = self.panels[panel].path().clone();
                self.panels[panel].go(zip, Some(next), h, &s);
            } else {
                // 압축 안 파일: 임시로 풀어 열기
                let zip = self.panels[panel].path().clone();
                let inner_path = if inner.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{inner}/{}", entry.name)
                };
                // 큰 파일이면 화면이 멈추지 않게 백그라운드에서 풀어 연다.
                // 임시 폴더는 열 때마다 따로 만들고, 하루 지난 옛 임시 폴더는 지운다.
                let name = entry.name.clone();
                let pw = archive_password(&zip);
                self.run_job(tx("압축 안 파일 여는 중…"), move || {
                    let base = std::env::temp_dir();
                    if let Ok(rd) = std::fs::read_dir(&base) {
                        for e in rd.flatten() {
                            let n = e.file_name().to_string_lossy().into_owned();
                            let old = e.metadata().and_then(|m| m.modified()).ok()
                                .and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 24 * 3600);
                            if old && (n == "rs-alldir-gpui-open" || n.starts_with("rs-alldir-gpui-open-")) {
                                let _ = std::fs::remove_dir_all(e.path());
                            }
                        }
                    }
                    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                    let tmp = base.join(format!("rs-alldir-gpui-open-{}-{stamp}", std::process::id()));
                    let _ = std::fs::create_dir_all(&tmp);
                    match archive::extract_to_pw(&zip, &inner_path, &tmp, pw.as_deref()) {
                        Ok(out) => match fs_ops::open_path(&out) {
                            Ok(()) => jobs::JobDone::status(tf!("{} 열기 (임시 폴더)", name)),
                            Err(e) => jobs::JobDone::failed(e),
                        },
                        Err(e) => jobs::JobDone::failed(tf!("열기 실패: {e}"; e)),
                    }
                });
            }
            return;
        }
        let path = self.panels[panel].path().join(&entry.name);
        if entry.is_dir && (network::is_server_path(self.panels[panel].path()) || netjobs::is_remote(&path)) {
            // 공유 폴더와 먼 폴더는 비동기로 열어 본 뒤 이동한다(자격증명 창·타임아웃 포함).
            self.open_remote(panel, path);
        } else if entry.is_dir {
            self.panels[panel].go(path, None, h, &s);
            self.status = tf!("{} 로 이동", self.panels[panel].display_path());
        } else if archive::is_archive(&path) {
            if archive::needs_password(&path) && archive_password(&path).is_none() {
                self.pending_archive = Some(path);
                self.input.clear();
                self.input_mode = InputMode::Password;
                self.status = tx("암호가 필요한 압축 파일입니다").into();
                return;
            }
            self.panels[panel].go(path, Some(String::new()), h, &s);
            self.status = tf!("압축 파일 열기: {}", entry.name);
        } else {
            self.status = match fs_ops::open_path(&path) {
                Ok(()) => tf!("{} 열기", entry.name),
                Err(e) => e,
            };
        }
    }

    fn click(&mut self, panel: usize, index: usize, count: usize, mods: Modifiers, cx: &mut Context<Self>) {
        if self.panels[panel].entries.get(index).is_some_and(|e| e.group_header) {
            self.active = panel;
            cx.notify();
            return;
        }
        self.active = panel;
        self.context_menu = None;
        self.open_menu = None;
        self.open_submenu = None;
        self.preview_page = 0;
        self.reset_preview_view();
        // 다른 곳을 누르면 입력을 그만둔다. 이름을 고치는 그 줄은 그대로 둔다.
        if self.input_mode != InputMode::None {
            let clicked = self.panels[panel].entries.get(index).map(|e| self.panels[panel].path().join(&e.name));
            if self.input_mode == InputMode::Rename && self.input_targets.first() == clicked.as_ref() {
                return;
            }
            self.cancel_input();
        }
        let p = &mut self.panels[panel];
        if mods.shift {
            if let Some(anchor) = p.anchor {
                let (lo, hi) = if anchor <= index { (anchor, index) } else { (index, anchor) };
                p.selected = (lo..=hi).filter(|&i| !p.entries.get(i).is_some_and(|e| e.group_header)).collect();
            }
        } else if mods.control {
            if !p.selected.remove(&index) {
                p.selected.insert(index);
            }
            p.anchor = Some(index);
        } else {
            p.selected.clear();
            p.selected.insert(index);
            p.anchor = Some(index);
        }
        p.cursor = Some(index);
        let single = self.settings.single_click && count == 1 && !mods.shift && !mods.control;
        if count >= 2 || single {
            self.open_entry(panel, index);
        } else if let Some(e) = self.panels[panel].entries.get(index) {
            self.status = tf!(
                "{} {} · 선택 {}개",
                if e.is_dir { tx("폴더") } else { tx("파일") },
                e.name,
                self.panels[panel].selected.len()
            );
        }
        cx.notify();
    }

    fn paste_into(&mut self, panel: usize) {
        // 시스템 클립보드 우선, 없으면 내부 클립보드
        let (paths, cut) = match clipboard::read() {
            Ok(Some(files)) if !files.paths.is_empty() => (files.paths, files.cut),
            _ => (self.clipboard.clone(), self.clipboard_cut),
        };
        if paths.is_empty() {
            self.status = tx("붙여넣을 것이 없습니다").into();
            return;
        }
        if let Some(inner) = self.panels[panel].archive_inner().map(|x| x.to_string()) {
            let zip = self.panels[panel].path().clone();
            // 클립보드는 작업이 성공한 뒤에 비운다 (poll_job).
            self.pending_cut = cut.then(|| paths.clone());
            if !self.add_to_archive(paths, zip, inner, cut) {
                self.pending_cut = None;
            }
            return;
        }
        let dest = self.panels[panel].path().clone();
        // 잘라낸 것은 한 번만 옮긴다. 시작하지 못했거나 실패하면 그대로 둬 다시 붙일 수 있게 한다.
        self.pending_cut = cut.then(|| paths.clone());
        if !self.transfer(paths, dest, cut) {
            self.pending_cut = None;
        }
    }

    fn transfer_other(&mut self, move_it: bool) {
        let a = self.active;
        let other = (a + 1) % self.panels.len();
        if let Some(inner) = self.panels[other].archive_inner().map(|x| x.to_string()) {
            if self.panels[a].archive_inner().is_some() {
                self.status = tx("압축 파일끼리는 바로 옮길 수 없습니다. 풀어서 넣으세요.").into();
                return;
            }
            let zip = self.panels[other].path().clone();
            self.add_to_archive(self.panels[a].selected_paths(), zip, inner, move_it);
            return;
        }
        let dest = self.panels[other].path().clone();
        if self.panels[a].archive_inner().is_none() && dest == *self.panels[a].path() {
            self.status = tx("반대 패널이 같은 폴더라 복사하지 않았습니다").into();
            return;
        }
        if self.panels[a].archive_inner().is_some() {
            // 압축 안에서 반대 패널로 풀기
            self.extract_entries(dest);
            return;
        }
        self.transfer(self.panels[a].selected_paths(), dest, move_it);
    }

    /// 설정에서 색인 관련 값이 바뀌면 부른다.
    fn apply_index_options(&mut self) {
        self.indexing.set_options(index_options(&self.settings));
    }

    /// 숨겨 둔 주 창을 다시 보이게 하고 앞으로 가져온다.
    /// Win32로 보이는 것만으로는 GPUI가 저장한 크기 적용·포커스를 안 하므로
    /// `activate_window`까지 이어서 부른다.
    fn show_main_window(&mut self, cx: &mut Context<Self>) {
        if let Some(hwnd) = tray::main_window() {
            tray::show_window(hwnd);
        }
        self.place_on_show = None;
        if let Some(handle) = self.window_handle {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            });
        }
    }

    /// 트레이 아이콘을 내린다. 앱이 실제로 끝날 때만 부른다
    /// (종료가 미뤄질 수 있는 동안 아이콘을 먼저 내리면 숨은 창을 못 연다).
    fn stop_tray(&mut self) {
        if let Some(tray) = self.tray.take() {
            tray.stop();
        }
    }

    fn poll_channels(&mut self, cx: &mut Context<Self>) {
        if let Some(rx) = &self.search_rx {
            if let Ok((ticket, _, hits)) = rx.try_recv() {
                self.search_rx = None;
                if ticket == self.search_ticket {
                    self.search_busy = false;
                    self.search_hits = hits;
                    self.sort_hits();
                    self.search_sel = None;
                    self.clear_hit_preview();
                    if !self.search_hits.is_empty() {
                        self.select_hit(0, cx);
                    }
                    cx.notify();
                }
            }
        }
        // 오버레이의 칸에 글을 치면 바로 다시 찾는다.
        if self.search_open && self.input_mode == InputMode::Search && self.input.text.trim() != self.search_query {
            self.run_search(cx);
            cx.notify();
        }
        let tray_events: Vec<tray::Event> =
            self.tray.as_ref().map(|t| t.events.try_iter().collect()).unwrap_or_default();
        for ev in tray_events {
            match ev {
                tray::Event::Show => {
                    self.show_main_window(cx);
                    self.status = tx("트레이에서 열기").into();
                }
                tray::Event::Search => {
                    self.show_main_window(cx);
                    self.open_search_window(cx);
                }
                tray::Event::CheckUpdate => {
                    self.show_main_window(cx);
                    self.check_update();
                    self.status = tx("확인 중…").into();
                }
                tray::Event::Quit => self.quit_requested = true,
            }
            cx.notify();
        }
        if let Some(hk) = &self.hotkeys {
            while hk.events.try_recv().is_ok() {
                if let Some(hwnd) = tray::main_window() { tray::toggle_window(hwnd); }
            }
        }
        let shell_events: Vec<shell::Event> = self.shell.as_ref().map(|sh| sh.events.try_iter().collect()).unwrap_or_default();
        {
            for ev in shell_events {
                match ev {
                    shell::Event::Rename(_) => self.action("rename", cx),
                    shell::Event::Own { id, .. } => {
                        match id {
                        1 => self.action("zip_create", cx),
                        2 => self.action("zip_extract", cx),
                        3 => self.action("zip_create_named", cx),
                        4 => self.action("archive_create_7z", cx),
                        5 => self.action("archive_create_tar", cx),
                        _ => {}
                    }
                    }
                    shell::Event::Changed => self.refresh_all(),
                    shell::Event::Failed(e) => self.status = e,
                }
                cx.notify();
            }
        }
        if self.quit_requested && !jobs::BUSY.load(Ordering::SeqCst) && !update::INSTALLING.load(Ordering::SeqCst) {
            // 저장하지 않은 편집 창이 있으면 끝내지 않고 그 창에 묻는다.
            if editor_window::hold_quit(cx) {
                self.quit_requested = false;
            } else {
                self.stop_tray();
                cx.quit();
            }
        }
    }

    /// 화면 그리기와 상관없이 주기적으로 돈다: 작업 결과, 트레이, 폴더 변경.
    /// 우클릭 메뉴가 열리면 "Windows 메뉴 더 보기"용 셸 메뉴를 뒤에서 미리 만든다.
    /// 화면을 그릴 때마다 부르지만 메뉴가 바뀔 때만 셸에 알린다.
    fn prepare_shell_menu(&mut self) {
        let now = self.context_menu.map(|(x, y)| (x, y, self.context_blank, self.active));
        if now == self.shell_prepared {
            return;
        }
        self.shell_prepared = now;
        let Some(sh) = &self.shell else { return };
        if now.is_none() {
            sh.discard_prepared();
            return;
        }
        let panel = &self.panels[self.active];
        if panel.archive_inner().is_some() {
            return;
        }
        let paths = if self.context_blank {
            vec![panel.path().clone()]
        } else {
            panel.selected_paths()
        };
        // 고르지 않을 수도 있는 일이라 싼 경우만 한다: 끊긴 네트워크 드라이브는 셸 스레드를
        // 오래 붙잡아 속성·연결 프로그램까지 밀리고, 아주 많이 고른 것은 읽는 데만 오래 걸린다.
        if paths.len() <= 32 && paths.first().is_some_and(|p| mypc::is_local(p)) {
            sh.prepare(paths, self.context_blank);
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if matches!(self.archive_media, archive_media::State::Extracting { .. }) {
            cx.notify();
        }
        self.poll_channels(cx);
        // 트레이나 두 번째 실행은 Win32로 창을 보여 주므로, 처음 보일 때 한 번 배치한다.
        if let Some(handle) = self.place_on_show {
            if tray::main_window().is_some_and(tray::is_visible) {
                self.place_on_show = None;
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                });
            }
        }
        if self.indexing.drain() {
            if let Some(note) = self.indexing.note.take() {
                self.status = note;
            }
            cx.notify();
        }
        self.save_session();
        self.update_free(cx);
        if self.window_now != self.window_saved {
            if let Some(state) = self.window_now {
                winmemory::save(state);
            }
            self.window_saved = self.window_now;
        }
        // 테마가 "시스템"이면 Windows 설정이 바뀐 것을 몇 초 안에 따라간다.
        if self.settings.theme == "system" && self.theme_checked.elapsed() >= std::time::Duration::from_secs(3) {
            self.theme_checked = std::time::Instant::now();
            let light = theme::system_prefers_light();
            if light != (self.theme.name == "light") {
                self.apply_theme();
                cx.notify();
            }
        }
        if self.poll_update(cx) {
            cx.notify();
        }
        // 켜 둔 채로도 새 버전이 나오면 알 수 있게 주기적으로 다시 확인한다.
        if self.settings.update_check && self.update_due() {
            self.check_update();
            cx.notify();
        }
        if self.poll_job() {
            cx.notify();
        }
        if self.poll_net() {
            cx.notify();
        }
        if self.poll_tools() {
            cx.notify();
        }
        if self.apply_folder_views() {
            cx.notify();
        }
        // 오래 걸려 백그라운드로 넘긴 폴더 읽기를 받아 붙이고, 못 읽은 폴더는 상태 줄에 알린다.
        let mut loaded = false;
        let mut fresh_error = None;
        for p in &mut self.panels {
            loaded |= p.poll_loading();
            if p.error_fresh {
                p.error_fresh = false;
                fresh_error = p.error.clone().or(fresh_error);
            }
        }
        if let Some(reason) = fresh_error {
            self.status = reason;
            loaded = true;
        }
        if self.poll_suggest() {
            cx.notify();
        }
        self.note_recent_dir();
        if loaded {
            cx.notify();
        }
        // 먼 곳과 가상 위치는 지켜보지 않는다(묻다가 멈출 수 있다).
        let folders: Vec<PathBuf> = self
            .panels
            .iter()
            .filter(|p| p.archive_inner().is_none() && !p.is_mypc() && !network::is_server_path(p.path()) && !netjobs::is_remote(p.path()))
            .map(|p| p.path().clone())
            .collect();
        let Some(watch) = &mut self.watch else { return };
        let changed = watch.changed(&folders);
        if !changed.is_empty() {
            let (h, s) = (self.show_hidden(), self.sort());
            for p in &mut self.panels {
                if p.archive_inner().is_none() && changed.contains(p.path()) {
                    p.refresh(h, &s);
                }
            }
            cx.notify();
        }
    }

    fn cancel_input(&mut self) {
        if self.input_mode == InputMode::TagEdit {
            self.tag_open = false;
        }
        if self.input_mode == InputMode::ManualSearch {
            self.manual_open = false;
        }
        if self.input_mode == InputMode::CleanupCount {
            self.cleanup_confirm = None;
        }
        if self.input_mode == InputMode::SavedSearchName {
            self.input_mode = InputMode::Search;
            self.input.set(self.search_query.clone());
            self.input_targets.clear();
            self.input_archive = None;
            return;
        }
        if self.input_mode == InputMode::Password && self.blocked_job.is_some() {
            self.pending_archive = None;
            self.cancel_blocked_job();
        }
        if matches!(self.input_mode, InputMode::UserCommandName | InputMode::UserCommandCommand) {
            self.user_commands_open = true;
            self.user_command_edit = None;
            self.user_command_pending_name.clear();
        }
        self.compress.password.clear();
        self.suggest.items.clear();
        self.suggest.sel = None;
        self.input_mode = InputMode::None;
        self.input.clear();
        self.input_targets.clear();
        self.input_archive = None;
    }

    /// 검색 창을 연다. 빠른 검색 칸에 적어 둔 말이 있으면 그대로 넘겨 준다.
    /// 가운데 검색 오버레이를 연다. `all`이면 범위가 전체(색인), 아니면 지금 탭의 폴더.
    fn open_search(&mut self, all: bool) {
        self.search_media_suppressed = true;
        self.search_media_player.shutdown();
        self.search_open = true;
        self.search_all = all;
        self.open_menu = None;
        self.open_submenu = None;
        self.context_menu = None;
        self.search_hits.clear();
        self.search_sel = None;
        self.clear_hit_preview();
        self.search_query = String::from("\u{1}");
        self.start_input(InputMode::Search, "");
    }

    /// 결과를 고른 열로 정렬한다. 크기·날짜는 큰 값부터가 기본이다.
    fn sort_hits(&mut self) {
        // 이름·폴더 키는 항목마다 한 번만 만든다 (비교마다 소문자 변환 금지).
        let (col, asc) = self.hit_sort;
        let mut decorated: Vec<((NameKey, NameKey), search::SearchHit)> = std::mem::take(&mut self.search_hits)
            .into_iter()
            .map(|h| {
                let name = h.path.file_name().map(|n| name_key(&n.to_string_lossy())).unwrap_or_else(|| name_key(""));
                let dir = if col == 3 {
                    h.path.parent().map(|p| name_key(&p.to_string_lossy())).unwrap_or_else(|| name_key(""))
                } else {
                    name_key("")
                };
                ((dir, name), h)
            })
            .collect();
        decorated.sort_by(|a, b| {
            let o = match col {
                1 => a.1.size.cmp(&b.1.size),
                2 => a.1.secs.cmp(&b.1.secs),
                3 => a.0 .0.cmp(&b.0 .0).then_with(|| a.0 .1.cmp(&b.0 .1)),
                _ => a.0 .1.cmp(&b.0 .1),
            };
            if asc { o } else { o.reverse() }
        });
        self.search_hits = decorated.into_iter().map(|(_, h)| h).collect();
    }

    fn set_hit_sort(&mut self, col: u8, cx: &mut Context<Self>) {
        let keep = self.search_sel.and_then(|i| self.search_hits.get(i)).map(|h| h.path.clone());
        self.hit_sort = if self.hit_sort.0 == col { (col, !self.hit_sort.1) } else { (col, col == 0 || col == 3) };
        self.sort_hits();
        self.search_sel = keep.and_then(|p| self.search_hits.iter().position(|h| h.path == p));
        if let Some(i) = self.search_sel {
            self.scroll_hit_into_view(i);
        }
        cx.notify();
    }

    /// 돌고 있는 검색 스레드에 멈추라고 알린다(결과는 기다리지 않는다).
    fn cancel_search_work(&mut self) {
        self.search_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(progress) = &self.search_progress {
            progress.cancel();
        }
    }

    /// Esc·멈추기: 검색은 멈추고 창은 둔다. 그때까지 찾은 것은 보여 준다.
    fn stop_search(&mut self) {
        if !self.search_busy {
            return;
        }
        self.search_stopped = true;
        self.cancel_search_work();
    }

    fn close_search(&mut self) {
        self.search_media_suppressed = true;
        self.search_media_player.shutdown();
        self.cancel_search_work();
        self.search_ticket += 1;
        self.search_busy = false;
        self.search_open = false;
        self.cancel_input();
        self.search_hits.clear();
        self.search_hits.shrink_to_fit();
        self.search_sel = None;
        self.clear_hit_preview();
        self.search_query.clear();
        self.search_query.shrink_to_fit();
        self.search_progress = None;
        // 검색이 잡았던 후보·문서 글 메모리를 윈도우에 돌려준다.
        crate::memtrim::trim("search-close");
    }

    /// 내용 검색 진행 숫자가 화면에 반영되게 잠깐마다 다시 그린다.
    fn spawn_search_ticker(&mut self, ticket: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let alive = this
                .update(cx, |this: &mut App, cx| {
                    let alive = this.search_ticket == ticket && this.search_busy;
                    if alive {
                        cx.notify();
                    }
                    alive
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
    }

    /// 칸의 글, 범위, 종류 조건으로 다시 찾는다. 전체(색인)도 폴더처럼 백그라운드에서
    /// 찾는다: 색인이 수십만 개라 화면 스레드에서 훑으면 글자를 칠 때마다 멈췄다.
    /// 입력은 120ms 기다렸다가 시작하고, 그 사이 새 입력이 오면 옛것은 버린다.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        self.search_media_suppressed = true;
        self.search_media_player.shutdown();
        let text = self.input.text.trim().to_string();
        self.search_query = text.clone();
        self.search_rx = None;
        self.search_ticket += 1;
        let ticket = self.search_ticket;
        // 앞 검색은 결과를 버릴 뿐 아니라 스레드도 멈춘다(글자마다 30만 개를 다시 훑지 않게).
        self.cancel_search_work();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.search_cancel = cancel.clone();
        self.search_stopped = false;
        self.search_busy = false;
        let kinds = self.search_kinds;
        let content = self.search_content;
        let progress = (content && !text.is_empty())
            .then(|| std::sync::Arc::new(search::ContentProgress::default()));
        self.search_progress = progress.clone();
        // 문서 내용 색인(캐시) 설정. 꺼져 있으면 기존처럼 매번 읽는다.
        let content_index = self.settings.content_index;
        if text.is_empty() && (kinds == 0 || content) {
            self.search_hits.clear();
            self.search_sel = None;
            self.clear_hit_preview();
            return;
        }
        if self.search_all {
            self.search_busy = true;
            self.spawn_search_ticker(ticket, cx);
            let shared = self.indexing.shared_index();
            let cancel = cancel.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(120)).await;
                let current = this.update(cx, |this: &mut App, _| this.search_ticket == ticket && this.search_open).unwrap_or(false);
                if !current {
                    return;
                }
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        if content {
                            // 후보만 색인에서 모으고, 읽기는 잠금을 놓고 한다.
                            let candidates = {
                                let index = shared.read().unwrap_or_else(|e| e.into_inner());
                                let (candidates, total) = indexing::content_candidates(&index, search::CONTENT_LIMIT);
                                if total > candidates.len() {
                                    if let Some(p) = &progress {
                                        p.set_capped(total);
                                    }
                                }
                                candidates
                            };
                            if content_index {
                                content_index::search_contents_in_progress(candidates, &text, 300, progress.as_deref())
                            } else {
                                search::search_contents_in_progress(candidates, &text, 300, progress.as_deref())
                            }
                        } else {
                            let index = shared.read().unwrap_or_else(|e| e.into_inner());
                            indexing::search_in_cancel(&index, &text, kinds, &[], 300, Some(&cancel))
                                .into_iter()
                                .map(|f| search::SearchHit { path: f.path, is_dir: f.is_dir, size: f.size, secs: f.secs, snippet: String::new() })
                                .collect()
                        }
                    })
                    .await;
                let _ = this.update(cx, |this: &mut App, cx| {
                    if this.search_ticket != ticket || !this.search_open {
                        return;
                    }
                    this.search_busy = false;
                    this.search_hits = found;
                    this.sort_hits();
                    this.search_sel = None;
                    this.clear_hit_preview();
                    if !this.search_hits.is_empty() {
                        this.select_hit(0, cx);
                    }
                    cx.notify();
                });
            })
            .detach();
        } else {
            let a = self.active;
            let here = self.panels[a].path().clone();
            if self.panels[a].is_mypc()
                || self.panels[a].archive_inner().is_some()
                || network::is_server_path(&here)
                || (!netjobs::is_remote(&here) && !here.is_dir())
            {
                self.search_hits.clear();
                self.status = tx("이 위치에서는 찾을 수 없습니다. 전체 검색 창을 쓰세요").into();
                return;
            }
            self.search_busy = true;
            self.spawn_search_ticker(ticket, cx);
            let (sender, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let hits = if content && content_index {
                    content_index::search_contents_walk_progress(&[here], &text, 500, progress.as_deref())
                } else if content {
                    search::search_contents_walk_progress(&[here], &text, 500, progress.as_deref())
                } else {
                    search::search_walk_kinds(&[here], &text, kinds, 500, Some(&cancel))
                };
                let _ = sender.send((ticket, text, hits));
            });
            self.search_rx = Some(rx);
        }
    }

    /// 위 검색 결과 한 줄을 고른다. 이동하지 않고 미리보기만 바꾼다.
    /// 검색 미리보기를 비우고, 보던 그림은 자산 캐시에서 빼도록 줄 세운다.
    fn clear_hit_preview(&mut self) {
        self.hit_doc_pane = None;
        if let Some((_, preview)) = self.hit_preview.take() {
            if let Some(path) = preview.image_path() {
                self.retired_images.push(path.to_path_buf());
            }
            preview.remove_temp();
        }
    }

    fn select_hit(&mut self, i: usize, cx: &mut Context<Self>) {
        self.search_media_suppressed = false;
        self.search_media_player.shutdown();
        self.search_sel = Some(i);
        self.hit_ticket += 1;
        self.clear_hit_preview();
        let Some(hit) = self.search_hits.get(i).filter(|h| !h.is_dir) else { return };
        let path = hit.path.clone();
        let ticket = self.hit_ticket;
        cx.spawn(async move |this, cx| {
            let target = path.clone();
            let loaded = cx.background_executor().spawn(async move { preview::load_page(&target, 0, 0, false) }).await;
            let _ = this.update(cx, |this: &mut App, cx| {
                if this.hit_ticket == ticket {
                    this.clear_hit_preview();
                    this.hit_preview = Some((path, loaded));
                    cx.notify();
                } else {
                    loaded.remove_temp();
                }
            });
        })
        .detach();
    }

    /// 방향키로 고른 줄이 보이게 결과 목록을 굴린다.
    fn scroll_hit_into_view(&self, i: usize) {
        self.hit_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
    }

    /// 고른 결과의 폴더로 가서 그 파일을 고른다.
    fn go_to_hit(&mut self, i: usize) {
        let Some(hit) = self.search_hits.get(i) else { return };
        let (path, is_dir) = (hit.path.clone(), hit.is_dir);
        let a = self.active;
        let (h, s) = (self.show_hidden(), self.sort());
        let target = if is_dir { path.clone() } else { path.parent().map(|p| p.to_path_buf()).unwrap_or(path.clone()) };
        if netjobs::is_remote(&target) || network::is_server_path(&target) {
            self.open_remote(a, target);
            self.search_open = false;
            self.search_hits.clear();
            self.search_sel = None;
            self.clear_hit_preview();
            return;
        }
        self.panels[a].go(target, None, h, &s);
        if !is_dir {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // 큰 폴더라 아직 읽는 중이면 다 읽은 뒤에 고른다.
            self.panels[a].select_name(&name);
        }
        self.search_open = false;
        self.search_hits.clear();
        self.search_sel = None;
        self.clear_hit_preview();
    }

    /// 메인·검색 미리보기가 공유하는 재생 설정을 저장한다.
    pub(crate) fn apply_media_change(&mut self, change: media_ui::MediaChange) {
        match change {
            media_ui::MediaChange::Volume(value) => {
                self.settings.media_volume = value.min(100);
                self.settings.media_muted = false;
            }
            media_ui::MediaChange::Muted(muted) => self.settings.media_muted = muted,
            media_ui::MediaChange::Subtitles(on) => self.settings.media_subtitles = on,
            media_ui::MediaChange::Focused => return,
        }
        self.save_settings();
    }

    fn open_search_window(&mut self, cx: &mut Context<Self>) {
        let typed = if self.input_mode == InputMode::Search { self.input.text.trim().to_string() } else { String::new() };
        search_window::open(cx.entity().downgrade(), self.theme.clone(), &typed, cx);
    }

    /// 검색 창에서 위치 보기: 지금 패널을 이 폴더로 옮긴다.
    pub(crate) fn show_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let (h, s) = (self.show_hidden(), self.sort());
        let a = self.active;
        if netjobs::is_remote(&folder) || network::is_server_path(&folder) {
            self.open_remote(a, folder);
            cx.notify();
            return;
        }
        self.panels[a].go(folder, None, h, &s);
        self.status = tf!("{} 로 이동", self.panels[a].display_path());
        cx.notify();
    }

    /// 압축 옵션 창에서 지금 칸의 글을 상태에 옮겨 적는다.
    fn compress_sync_field(&mut self) {
        match self.compress.field {
            1 => self.compress.password = self.input.text.clone(),
            2 => self.compress.custom_mb = self.input.text.clone(),
            _ => self.compress.name = self.input.text.clone(),
        }
    }

    /// 압축 옵션 창의 입력 칸을 바꾼다 (0 이름, 1 비밀번호, 2 직접 크기).
    fn compress_switch_field(&mut self, field: usize) {
        if self.input_mode != InputMode::ZipName || self.compress.field == field {
            return;
        }
        self.compress_sync_field();
        self.compress.field = field;
        let text = match field {
            1 => self.compress.password.clone(),
            2 => self.compress.custom_mb.clone(),
            _ => self.compress.name.clone(),
        };
        self.input.set_selected(text);
    }

    fn start_input(&mut self, mode: InputMode, text: impl Into<String>) {
        let p = &self.panels[self.active];
        let targets = match mode {
            InputMode::Rename => p.cursor.and_then(|i| p.entries.get(i)).map(|e| p.path().join(&e.name)).into_iter().collect(),
            InputMode::NewFolder => vec![p.path().clone()],
            _ => p.selected_paths(),
        };
        // 압축 안 이름 변경·새 폴더는 어느 zip의 어느 폴더인지 기억해 둔다.
        let archive = match mode {
            InputMode::Rename | InputMode::NewFolder => {
                p.archive_inner().map(|inner| (p.path().clone(), inner.to_string()))
            }
            _ => None,
        };
        let rename_file = mode == InputMode::Rename
            && p.cursor.and_then(|i| p.entries.get(i)).is_some_and(|e| !e.is_dir);
        self.input_targets = targets;
        self.input_archive = archive;
        self.input_mode = mode;
        if rename_file {
            self.input.set_stem_selected(text);
        } else {
            self.input.set_selected(text);
        }
    }

    /// 메뉴에서 Shift를 누른 채 "삭제"를 고르면 탐색기처럼 영구 삭제다.
    fn action_with_shift(&mut self, id: &str, shift: bool, cx: &mut Context<Self>) {
        if id == "delete" && shift {
            self.action("delete_permanent", cx);
        } else {
            self.action(id, cx);
        }
    }

    fn action(&mut self, id: &str, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.open_submenu = None;
        self.context_menu = None;
        self.open_context_submenu = None;
        let a = self.active;
        // 공유 폴더 목록에서는 열기·연결·즐겨찾기·경로 복사만 된다. 나머지는 공유를 지우거나 고치는 일이 되면 안 된다.
        if network::is_server_path(self.panels[a].path())
            && !matches!(id, "open" | "tools" | "toggle_sync" | "toggle_folder_size" | "export_csv" | "export_txt" | "export_html" | "net_map" | "net_map_keep" | "fav_add" | "copy_path" | "refresh" | "select_all" | "settings" | "quit" | "new_tab" | "close_tab" | "switch_panel" | "toggle_preview" | "preview_side" | "toggle_hidden" | "theme_dark" | "theme_light" | "find_here" | "search_window" | "search_big" | "help" | "compare_preview" | "job_cancel" | "redo" | "jobs_open" | "jobs_close" | "next_tab" | "prev_tab" | "reopen_tab" | "path_input" | "go_back" | "go_forward" | "go_up" | "filter" | "filter_clear" | "select_pattern" | "invert_selection" | "select_none" | "help_keys" | "help_update" | "help_about" | "help_changelog" | "help_manual" | "manual_close")
            && !matches!(id, "basket_add" | "basket_open" | "command_palette" | "space_map" | "space_large" | "space_close" | "space_cancel" | "space_refresh" | "flat_toggle" | "flat_close" | "flat_cancel" | "saved_search_save" | "tag_close")
            && !id.starts_with("space_")
            && !id.starts_with("dup_")
            && !id.starts_with("photo_")
            && !id.starts_with("basket_")
            && !id.starts_with("workspace_restore:")
            && !id.starts_with("settings_page:")
            && !id.starts_with("go_fav:")
            && !id.starts_with("go_recent:")
            && !id.starts_with("archive_opt_")
            && !id.starts_with("flat_group:")
            && !id.starts_with("saved_search_open:")
            && !id.starts_with("saved_search_delete:")
            && !id.starts_with("saved_search_preset:")
            && !id.starts_with("sort_")
            && !id.starts_with("view_")
            && !id.starts_with("panels_")
            && id != "toggle_view"
        {
            self.status = tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into();
            cx.notify();
            return;
        }
        match id {
            "tag_edit" => self.open_tag_editor(),
            "tag_clear" => {
                self.tag_label = 0;
                self.input.clear();
            }
            "tag_save" => self.confirm_input(cx),
            "tag_close" => self.cancel_input(),
            _ if id.starts_with("tag_label:") => {
                if let Some(label) = id.strip_prefix("tag_label:").and_then(|v| v.parse::<u8>().ok()) {
                    self.tag_label = label.min(6);
                }
            }
            "flat_toggle" => self.toggle_flat(),
            "flat_cancel" => {
                self.panels[a].cancel_flat();
                self.status = tx("하위 폴더 읽기를 멈췄습니다. 읽은 만큼만 보입니다").into();
            }
            "flat_close" => {
                let sort = self.panels[a].effective_sort(&self.settings.sort).to_string();
                self.panels[a].stop_flat(self.settings.show_hidden, &sort);
                self.status = tx("하위 폴더 한 목록 보기를 껐습니다").into();
            }
            _ if id.starts_with("flat_group:") => {
                let group = id.strip_prefix("flat_group:").unwrap_or_default().to_string();
                let sort = self.panels[a].effective_sort(&self.settings.sort).to_string();
                self.panels[a].set_flat_group(&group, &sort);
            }
            "saved_search_save" => self.prompt_saved_search(),
            _ if id.starts_with("saved_search_open:") => {
                if let Some(i) = id.strip_prefix("saved_search_open:").and_then(|v| v.parse::<usize>().ok()) {
                    self.open_saved_search(i, cx);
                }
            }
            _ if id.starts_with("saved_search_delete:") => {
                if let Some(i) = id.strip_prefix("saved_search_delete:").and_then(|v| v.parse::<usize>().ok()) {
                    if i < self.settings.saved_searches.len() {
                        let removed = self.settings.saved_searches.remove(i);
                        self.save_settings();
                        self.status = tf!("저장 검색을 지웠습니다: {}", removed.name).into();
                    }
                }
            }
            _ if id.starts_with("saved_search_preset:") => {
                let preset = id.strip_prefix("saved_search_preset:").unwrap_or_default().to_string();
                self.open_search_preset(&preset, cx);
            }
            "basket_add" => self.basket_add_selected(),
            "basket_open" => self.basket_open = !self.basket_open,
            "basket_close" => self.basket_open = false,
            "basket_clear" => {
                self.settings.basket.clear();
                self.save_settings();
                self.status = tx("담기 바구니를 비웠습니다").into();
            }
            "basket_copy_other" | "basket_move_other" | "basket_copy_here" | "basket_move_here" | "basket_archive" | "basket_trash" => {
                self.basket_run(id);
            }
            "basket_missing_exclude" => {
                if let Some((next, missing)) = self.basket_missing.take() {
                    basket::remove_missing(&mut self.settings.basket, &missing);
                    self.save_settings();
                    self.basket_run(&next);
                }
            }
            "basket_missing_cancel" => {
                self.basket_missing = None;
                self.status = tx("취소했습니다").into();
            }
            _ if id.starts_with("basket_remove:") => {
                if let Some(i) = id.strip_prefix("basket_remove:").and_then(|v| v.parse::<usize>().ok()) {
                    if i < self.settings.basket.len() {
                        self.settings.basket.remove(i);
                        self.save_settings();
                    }
                }
            }
            _ if id.starts_with("basket_reveal:") => {
                if let Some(item) = id.strip_prefix("basket_reveal:").and_then(|v| v.parse::<usize>().ok()).and_then(|i| self.settings.basket.get(i)) {
                    fs_ops::reveal(&item.path);
                }
            }
            "command_palette" => self.open_command_palette(),
            _ if id.starts_with("workspace_restore:") => {
                if let Some(i) = id.strip_prefix("workspace_restore:").and_then(|v| v.parse::<usize>().ok()) {
                    self.restore_workspace(i);
                }
            }
            _ if id.starts_with("settings_page:") => {
                if let Some(i) = id.strip_prefix("settings_page:").and_then(|v| v.parse::<usize>().ok()) {
                    self.settings_page = i;
                    self.show_settings = true;
                }
            }
            "job_cancel" => self.cancel_job(),
            "redo" => self.redo_last(),
            "jobs_open" => self.jobs_open = !self.jobs_open,
            "jobs_close" => self.jobs_open = false,
            _ if id.starts_with("job_cancel_queued:") => {
                if let Some(job_id) = id.strip_prefix("job_cancel_queued:").and_then(|v| v.parse::<u64>().ok()) {
                    self.cancel_queued_job(job_id);
                }
            }
            _ if id.starts_with("job_retry:") => {
                if let Some(job_id) = id.strip_prefix("job_retry:").and_then(|v| v.parse::<u64>().ok()) {
                    self.job_retry_confirm = Some(job_id);
                }
            }
            "job_retry_confirm" => {
                if let Some(job_id) = self.job_retry_confirm.take() {
                    self.retry_job(job_id);
                }
            }
            "job_retry_cancel" => self.job_retry_confirm = None,
            _ if id.starts_with("job_detail:") => {
                if let Some(job_id) = id.strip_prefix("job_detail:").and_then(|v| v.parse::<u64>().ok()) {
                    self.job_detail_id = if self.job_detail_id == Some(job_id) { None } else { Some(job_id) };
                }
            }
            _ if id.starts_with("job_copy_detail:") => {
                if let Some(job_id) = id.strip_prefix("job_copy_detail:").and_then(|v| v.parse::<u64>().ok()) {
                    if let Some(h) = self.job_history.iter().find(|h| h.id == job_id) {
                        let text = format!(
                            "{}\n{}\n{}: {} · {}: {} · {}: {}\n{}",
                            h.label,
                            h.detail,
                            tx("성공"), h.succeeded,
                            tx("실패"), h.failed,
                            tx("취소"), h.cancelled,
                            h.failures.join("\n")
                        );
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        self.status = tx("작업 오류 전체를 복사했습니다").into();
                    }
                }
            }
            "cleanup_trash_confirm" => self.confirm_cleanup_trash(),
            "cleanup_trash_cancel" => self.cancel_cleanup_confirm(),
            "cleanup_verify_cancel" => self.cancel_tools(),
            _ if id.starts_with("scan_min_size:") => {
                if let Some(value) = id["scan_min_size:".len()..].parse::<u64>().ok() {
                    if let Some(choice) = &mut self.scan_choice {
                        choice.min_size = value;
                    }
                }
            }
            "scan_scope_pick" => {
                self.pick(true, tx("검사할 폴더 고르기"), cx, move |this, path| {
                    if let Some(choice) = &mut this.scan_choice {
                        choice.picked = Some(path.clone());
                    }
                    this.tools_open = true;
                    this.space_open = false;
                    this.tools_notice = None;
                    this.status = tf!("검사할 폴더를 골랐습니다: {}", path.display());
                });
            }
            "tools" => self.tools_open = !self.tools_open,
            "toggle_ext" => {
                self.settings.show_ext = !self.settings.show_ext;
                self.settings.save();
                self.status = tx(if self.settings.show_ext { "파일 확장명을 표시합니다" } else { "파일 확장명을 숨깁니다" }).into();
            }
            "toggle_index" => {
                self.settings.index_on = !self.settings.index_on;
                self.apply_index_options();
                self.settings.save();
                self.status = tx(if self.settings.index_on { "색인을 켰습니다" } else { "색인을 껐습니다" }).into();
            }
            "toggle_parallel" => {
                self.settings.parallel = !self.settings.parallel;
                crate::parallel::set_enabled(self.settings.parallel);
                self.settings.save();
                self.status = tx(if self.settings.parallel { "병렬처리를 켰습니다" } else { "병렬처리를 껐습니다" }).into();
            }
            "toggle_scan_cache" => {
                self.settings.scan_cache = !self.settings.scan_cache;
                self.settings.save();
                self.status = tx(if self.settings.scan_cache { "검사 캐시를 켰습니다" } else { "검사 캐시를 껐습니다" }).into();
            }
            "toggle_sync" => self.toggle_sync_nav(),
            "toggle_folder_size" => self.toggle_folder_size(),
            "export_csv" => self.export_list("csv"),
            "export_txt" => self.export_list("txt"),
            "export_html" => self.export_list("html"),
            "find_duplicates" => self.find_duplicates(),
            _ if scan_scope::ScopeKind::from_action(id).is_some() => {
                if let Some(kind) = scan_scope::ScopeKind::from_action(id) {
                    self.start_scan_scope(kind);
                }
            }
            "scan_scope_back" => {
                if let Some(tool) = self.scan_choice.as_ref().map(|c| c.tool)
                    .or_else(|| self.duplicate_state.as_ref().map(|_| scan_scope::ScanTool::Duplicates))
                    .or_else(|| self.photo_state.as_ref().map(|_| scan_scope::ScanTool::Photo))
                {
                    self.open_scan_scope(tool);
                }
            }
            "dup_apply" => {
                if let Some(state) = &mut self.duplicate_state { state.apply_recommendations(); }
            }
            "dup_clear" => {
                if let Some(state) = &mut self.duplicate_state { state.clear_selection(); }
            }
            "dup_more" => {
                if let Some(state) = &mut self.duplicate_state {
                    state.shown_groups = (state.shown_groups + 40).min(state.groups.len());
                }
            }
            "dup_basket" => self.duplicate_to_basket(),
            "dup_trash" => self.duplicate_to_trash(),
            _ if id.starts_with("dup_group_trash:") => {
                if let Some(g) = id.trim_start_matches("dup_group_trash:").parse::<usize>().ok() {
                    self.duplicate_group_to_trash(g);
                }
            }
            _ if id.starts_with("dup_toggle:") => {
                let mut parts = id.trim_start_matches("dup_toggle:").split(':');
                if let (Some(g), Some(f)) = (parts.next().and_then(|v| v.parse::<usize>().ok()), parts.next().and_then(|v| v.parse::<usize>().ok())) {
                    if let Some(state) = &mut self.duplicate_state {
                        if !state.toggle(g, f) {
                            self.status = tx("한 묶음에서 최소 한 개는 남겨야 합니다").into();
                        }
                    }
                }
            }
            _ if id.starts_with("dup_group_apply:") => {
                if let Some(g) = id.trim_start_matches("dup_group_apply:").parse::<usize>().ok() {
                    if let Some(state) = &mut self.duplicate_state { state.select_group_recommendation(g); }
                }
            }
            _ if id.starts_with("dup_group_clear:") => {
                if let Some(g) = id.trim_start_matches("dup_group_clear:").parse::<usize>().ok() {
                    if let Some(state) = &mut self.duplicate_state { state.clear_group(g); }
                }
            }
            _ if id.starts_with("dup_reveal:") => {
                let mut parts = id.trim_start_matches("dup_reveal:").split(':');
                if let (Some(g), Some(f)) = (parts.next().and_then(|v| v.parse::<usize>().ok()), parts.next().and_then(|v| v.parse::<usize>().ok())) {
                    if let Some(file) = self.duplicate_state.as_ref().and_then(|s| s.groups.get(g)).and_then(|g| g.files.get(f)) {
                        fs_ops::reveal(&file.path);
                    }
                }
            }
            "photo_cleanup" => self.open_photo_cleanup(),
            "photo_similar_start" => self.start_photo_similar(),
            "photo_apply" => {
                if let Some(state) = &mut self.photo_state { state.apply_exact_recommendations(); }
            }
            "photo_clear" => {
                if let Some(state) = &mut self.photo_state { state.clear_all_selection(); }
            }
            "photo_basket" => self.photo_to_basket(),
            "photo_trash" => self.photo_to_trash(),
            _ if id.starts_with("photo_group_trash:") => {
                if let Some(g) = id.trim_start_matches("photo_group_trash:").parse::<usize>().ok() {
                    self.photo_group_to_trash(g);
                }
            }
            "photo_more_exact" => {
                if let Some(state) = &mut self.photo_state {
                    state.shown_exact = (state.shown_exact + 20).min(state.exact.groups.len());
                }
            }
            "photo_more_similar" => {
                if let Some(state) = &mut self.photo_state {
                    state.shown_similar = (state.shown_similar + 20).min(state.similar.len());
                }
            }
            "photo_more_candidates" => {
                if let Some(state) = &mut self.photo_state {
                    state.shown_candidates = (state.shown_candidates + 60).min(state.candidates.len());
                }
            }
            _ if id.starts_with("photo_exact_toggle:") => {
                let mut parts = id.trim_start_matches("photo_exact_toggle:").split(':');
                if let (Some(g), Some(f)) = (parts.next().and_then(|v| v.parse::<usize>().ok()), parts.next().and_then(|v| v.parse::<usize>().ok())) {
                    if let Some(state) = &mut self.photo_state {
                        if !state.exact.toggle(g, f) {
                            self.status = tx("한 묶음에서 최소 한 개는 남겨야 합니다").into();
                        }
                    }
                }
            }
            _ if id.starts_with("photo_similar_toggle:") => {
                let mut parts = id.trim_start_matches("photo_similar_toggle:").split(':');
                if let (Some(g), Some(f)) = (parts.next().and_then(|v| v.parse::<usize>().ok()), parts.next().and_then(|v| v.parse::<usize>().ok())) {
                    if let Some(state) = &mut self.photo_state {
                        if !state.toggle_similar(g, f) {
                            self.status = tx("한 묶음에서 최소 한 개는 남겨야 합니다").into();
                        }
                    }
                }
            }
            _ if id.starts_with("photo_candidate_toggle:") => {
                if let Some(i) = id.trim_start_matches("photo_candidate_toggle:").parse::<usize>().ok() {
                    if let Some(state) = &mut self.photo_state { state.toggle_candidate(i); }
                }
            }
            _ if id.starts_with("photo_candidate_kind:") => {
                let kind = match id.trim_start_matches("photo_candidate_kind:") {
                    "large" => Some(photo_cleanup::CandidateKind::Large),
                    "old" => Some(photo_cleanup::CandidateKind::Old),
                    "copy" => Some(photo_cleanup::CandidateKind::CopyName),
                    "temp" => Some(photo_cleanup::CandidateKind::TempDownload),
                    _ => None,
                };
                if let (Some(kind), Some(state)) = (kind, &mut self.photo_state) {
                    state.select_candidate_kind(kind);
                }
            }
            _ if id.starts_with("photo_reveal:") => {
                if let Some(path) = self.photo_reveal_path(id) {
                    fs_ops::reveal(&path);
                }
            }
            "compare_folders" => self.compare_folders(),
            "space_map" => self.open_space(false),
            "space_large" => self.open_space(true),
            "space_close" => self.space_open = false,
            "space_cancel" => self.cancel_tools(),
            "space_refresh" => {
                if let Some(root) = self.space_root.clone() {
                    self.start_space(root, self.space_large_tab);
                }
            }
            "space_target:current" => {
                if let Some(root) = self.space_current_folder.clone() {
                    self.start_space(root, self.space_large_tab);
                }
            }
            "space_target:selected" => {
                if let Some(root) = self.space_selected_folder.clone() {
                    self.start_space(root, self.space_large_tab);
                }
            }
            "space_pick" => {
                self.pick(true, tx("사용량 지도 폴더 고르기"), cx, move |this, path| {
                    this.space_open = true;
                    this.start_space(path, this.space_large_tab);
                });
            }
            "space_search" => {
                let query = self.space_query.clone();
                self.start_input(InputMode::SpaceSearch, &query);
            }
            _ if id.starts_with("space_kind:") => {
                self.space_kind_filter = id.strip_prefix("space_kind:").and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "space_size_cycle" => {
                self.space_min_size = match self.space_min_size {
                    0 => 10 * 1024 * 1024,
                    10_485_760 => 100 * 1024 * 1024,
                    104_857_600 => 1024 * 1024 * 1024,
                    _ => 0,
                };
            }
            "space_age_cycle" => {
                self.space_min_age_days = match self.space_min_age_days {
                    0 => 90,
                    90 => 365,
                    365 => 1095,
                    _ => 0,
                };
            }
            _ if id.starts_with("space_select:") => {
                if let Some(path) = id.strip_prefix("space_select:").and_then(|v| v.parse::<usize>().ok())
                    .and_then(|i| self.space_report.as_ref().and_then(|r| r.candidates.get(i)).map(|c| c.path.clone()))
                {
                    if !self.space_selected.remove(&path) {
                        self.space_selected.insert(path);
                    }
                }
            }
            "space_review" => self.space_review = !self.space_review,
            "space_trash_selected" => self.space_trash_selected(),
            _ if id.starts_with("space_drill:") => {
                if let Some(item) = id.strip_prefix("space_drill:").and_then(|v| v.parse::<usize>().ok())
                    .and_then(|i| self.space_report.as_ref().and_then(|r| r.items.get(i)).cloned())
                {
                    if item.is_dir {
                        if let Some(root) = self.space_root.clone() {
                            self.space_history.push(root);
                        }
                        self.start_space(item.path, self.space_large_tab);
                    }
                }
            }
            _ if id.starts_with("space_drill_path:") => {
                if let Some(path) = id.strip_prefix("space_drill_path:").map(PathBuf::from) {
                    if let Some(root) = self.space_root.clone() {
                        self.space_history.push(root);
                    }
                    self.start_space(path, self.space_large_tab);
                }
            }
            "space_back" => {
                if let Some(root) = self.space_history.pop() {
                    self.start_space(root, self.space_large_tab);
                }
            }
            "space_up" => {
                if let Some(parent) = self.space_root.as_ref().and_then(|r| r.parent()).map(|p| p.to_path_buf()) {
                    if let Some(root) = self.space_root.clone() {
                        self.space_history.push(root);
                    }
                    self.start_space(parent, self.space_large_tab);
                }
            }
            _ if id.starts_with("space_crumb:") => {
                if let Some(path) = id.strip_prefix("space_crumb:").map(PathBuf::from) {
                    if let Some(root) = self.space_root.clone() {
                        self.space_history.push(root);
                    }
                    self.start_space(path, self.space_large_tab);
                }
            }
            _ if id.starts_with("space_expand:") => {
                if let Some(item) = id.strip_prefix("space_expand:").and_then(|v| v.parse::<usize>().ok())
                    .and_then(|i| self.space_report.as_ref().and_then(|r| r.items.get(i)).cloned())
                {
                    self.toggle_space_expand(item.path);
                }
            }
            _ if id.starts_with("space_drive:") => {
                if let Some(root) = id.strip_prefix("space_drive:").map(PathBuf::from) {
                    self.start_space(root, self.space_large_tab);
                }
            }
            _ if id.starts_with("space_tab:") => {
                self.space_large_tab = id.ends_with("large");
            }
            _ if id.starts_with("space_open:") => {
                if let Some(item) = id.strip_prefix("space_open:").and_then(|v| v.parse::<usize>().ok()).and_then(|i| self.space_report.as_ref().and_then(|r| r.items.get(i)).cloned()) {
                    self.space_open = false;
                    self.go_to_place(a, item.path);
                }
            }
            _ if id.starts_with("space_reveal:") => {
                let large = id.contains(":large:");
                let index = id.rsplit(':').next().and_then(|v| v.parse::<usize>().ok());
                if let Some(item) = index.and_then(|i| self.space_report.as_ref().and_then(|r| if large { r.large_files.get(i) } else { r.items.get(i) }).cloned()) {
                    fs_ops::reveal(&item.path);
                }
            }
            _ if id.starts_with("space_basket:") => {
                let large = id.contains(":large:");
                let index = id.rsplit(':').next().and_then(|v| v.parse::<usize>().ok());
                if let Some(item) = index.and_then(|i| self.space_report.as_ref().and_then(|r| if large { r.large_files.get(i) } else { r.items.get(i) }).cloned()) {
                    self.add_paths_to_basket(vec![(item.path, item.size, item.is_dir)]);
                }
            }
            "workspace_save" => {
                let n = self.settings.workspaces.len() + 1;
                self.tools_open = true;
                self.start_input(InputMode::WorkspaceName, tf!("작업공간 {n}"; n));
            }
            "ext_rule_add" => {
                self.tools_open = true;
                self.start_input(InputMode::ExtColor, "jpg,png=#e5c07b");
            }
            "net_map" => self.net_map(false),
            "net_map_keep" => self.net_map(true),
            "net_unmap" => self.net_unmap(),
            "quit" => {
                if update::INSTALLING.load(Ordering::SeqCst) {
                    self.status = tx("업데이트 설치가 끝난 뒤에 끝낼 수 있습니다").into();
                } else if jobs::BUSY.load(Ordering::SeqCst) {
                    self.status = tx("파일 작업이 끝난 뒤에 끝낼 수 있습니다").into();
                } else if !editor_window::hold_quit(cx) {
                    self.stop_tray();
                    cx.quit();
                }
            }
            "settings" => {
                self.show_settings = !self.show_settings;
                if self.show_settings && self.settings_page == ui_settings::INFO_PAGE {
                    self.check_update_on_info();
                }
            }
            "new_tab" => {
                // 새 탭은 지금 경로를 복제하지 않고 초기 화면(기본 내 PC)에서 연다.
                let path = self.start_path();
                self.panels[a].tabs.push(Tab { path, archive_inner: None, back: vec![], fwd: vec![] });
                self.panels[a].tab = self.panels[a].tabs.len() - 1;
                self.refresh_panel(a);
            }
            "close_tab" => {
                if self.panels[a].tabs.len() > 1 {
                    let ti = self.panels[a].tab;
                    let closed = self.panels[a].tabs.remove(ti);
                    self.remember_closed_tab(closed);
                    self.panels[a].tab = self.panels[a].tab.min(self.panels[a].tabs.len() - 1);
                    self.refresh_panel(a);
                }
            }
            "next_tab" | "prev_tab" => {
                let n = self.panels[a].tabs.len();
                if n > 1 {
                    let cur = self.panels[a].tab;
                    self.panels[a].tab = if id == "next_tab" { (cur + 1) % n } else { (cur + n - 1) % n };
                    self.refresh_panel(a);
                }
            }
            "reopen_tab" => match self.closed_tabs.pop() {
                Some(tab) => {
                    let shown = tab.path.display().to_string();
                    self.panels[a].tabs.push(tab);
                    self.panels[a].tab = self.panels[a].tabs.len() - 1;
                    self.refresh_panel(a);
                    self.status = tf!("닫은 탭을 다시 열었습니다: {shown}"; shown);
                }
                None => self.status = tx("다시 열 탭이 없습니다").into(),
            },
            "path_input" => {
                let path = self.panels[a].display_path();
                self.start_input(InputMode::Path, path);
            }
            "go_back" => self.nav(a, netjobs::Nav::Back),
            "go_forward" => self.nav(a, netjobs::Nav::Fwd),
            "go_up" => self.nav(a, netjobs::Nav::Up),
            "filter" => {
                let current = self.panels[a].filter.clone();
                self.start_input(InputMode::Filter, current);
            }
            "filter_clear" => self.set_filter(a, String::new()),
            "select_pattern" => {
                let last = self.last_pattern.clone();
                self.start_input(InputMode::SelectPattern, last);
            }
            "invert_selection" => {
                self.panels[a].invert_selection();
                self.status = tf!("{}개 선택", self.panels[a].selected.len());
            }
            "select_none" => {
                let p = &mut self.panels[a];
                p.selected.clear();
                p.anchor = p.cursor;
            }
            "help_keys" => {
                self.settings_page = 8;
                self.show_settings = true;
            }
            "help_update" | "help_about" => {
                self.settings_page = ui_settings::INFO_PAGE;
                self.show_settings = true;
                if id == "help_update" {
                    self.check_update();
                } else {
                    self.check_update_on_info();
                }
            }
            "help_manual" => self.open_manual(),
            "manual_close" => self.close_manual(),
            _ if id.starts_with("manual_section:") => {
                if let Some(n) = id["manual_section:".len()..].parse::<usize>().ok() {
                    self.manual_section = n;
                    self.manual_scroll.set_offset(point(px(0.), px(0.)));
                }
            }
            "help_changelog" => {
                let url = if lang::current() == lang::Lang::Ko { CHANGELOG_URL_KO } else { CHANGELOG_URL_EN };
                if let Err(e) = fs_ops::open_path(std::path::Path::new(url)) {
                    self.status = e;
                }
            }
            _ if id.starts_with("go_fav:") || id.starts_with("go_recent:") => {
                let (list, n) = id.split_once(':').unwrap_or_default();
                let target = n.parse::<usize>().ok().and_then(|n| {
                    if list == "go_fav" { self.settings.sorted_favorites().get(n).cloned() } else { self.settings.recent_dirs.get(n).cloned() }
                });
                if let Some(path) = target {
                    self.go_to_place(a, path);
                }
            }
            "rename" => {
                if self.panels[a].archive_inner().is_some() {
                    if let Some(why) = archive::edit_blocked(self.panels[a].path()) {
                        self.status = why;
                    } else if let Some(i) = self.panels[a].cursor {
                        if let Some(e) = self.panels[a].entries.get(i) {
                            let name = e.name.clone();
                            self.start_input(InputMode::Rename, name);
                        }
                    }
                } else if let Some(i) = self.panels[a].cursor {
                    if let Some(e) = self.panels[a].entries.get(i) {
                        let name = e.name.clone();
                        self.start_input(InputMode::Rename, name);
                    }
                }
            }
            "new_folder" => {
                if self.panels[a].archive_inner().is_some() {
                    if let Some(why) = archive::edit_blocked(self.panels[a].path()) {
                        self.status = why;
                    } else {
                        self.start_input(InputMode::NewFolder, tx("새 폴더"));
                    }
                } else {
                    self.start_input(InputMode::NewFolder, tx("새 폴더"));
                }
            }
            "delete" | "delete_permanent" => {
                if !self.panels[a].selected_names().is_empty() {
                    let permanent = id == "delete_permanent";
                    if let Some(inner) = self.panels[a].archive_inner().map(|x| x.to_string()) {
                        if let Some(why) = archive::edit_blocked(self.panels[a].path()) {
                            self.status = why;
                        } else {
                            let zip = self.panels[a].path().clone();
                            let inners = self.panels[a]
                                .selected_names()
                                .into_iter()
                                .map(|name| if inner.is_empty() { name } else { format!("{inner}/{name}") })
                                .collect();
                            self.dialog_focus = 0;
                            self.confirm_archive_delete = Some((zip, inners));
                        }
                    } else if permanent {
                        self.dialog_focus = 0;
                        self.confirm_delete = Some((self.panels[a].selected_paths(), true));
                    } else if self.settings.trash && !self.settings.confirm_trash {
                        self.delete(self.panels[a].selected_paths(), false);
                    } else {
                        self.dialog_focus = 1;
                        self.confirm_delete = Some((self.panels[a].selected_paths(), !self.settings.trash));
                    }
                }
            }
            "delete_confirmed" => {
                if let Some((paths, permanent)) = self.confirm_delete.take() {
                    self.delete(paths, permanent);
                }
            }
            "delete_cancel" => self.confirm_delete = None,
            "archive_delete_confirmed" => {
                if let Some((zip, inners)) = self.confirm_archive_delete.take() {
                    self.delete_from_archive(zip, inners);
                }
            }
            "archive_delete_cancel" => self.confirm_archive_delete = None,
            "conflict_replace" | "conflict_keep" | "conflict_skip" => {
                let chosen = match id {
                    "conflict_replace" => fs_ops::Conflict::Replace,
                    "conflict_skip" => fs_ops::Conflict::Skip,
                    _ => fs_ops::Conflict::KeepBoth,
                };
                if self.blocked_job.is_some() {
                    self.pending_conflict = None;
                    self.pending_archive_copy = None;
                    self.pending_flat_extract = None;
                    self.resume_blocked_job(Some(chosen));
                } else if let Some((srcs, dest, moving, _)) = self.pending_conflict.take() {
                    if let Some(drag) = self.pending_archive_copy.take() {
                        self.extract_archive(drag, dest, Some(chosen));
                    } else if let Some(archives) = self.pending_flat_extract.take() {
                        self.extract_archives(dest, true, archives, Some(chosen));
                    } else if !self.transfer_with(srcs, dest, moving, Some(chosen)) {
                        self.pending_cut = None;
                        self.pending_basket_clear = None;
                    }
                }
            }
            "conflict_cancel" => {
                self.pending_conflict = None;
                if self.blocked_job.is_some() {
                    self.pending_archive_copy = None;
                    self.pending_flat_extract = None;
                    self.cancel_blocked_job();
                    self.status = tx("취소했습니다").into();
                    cx.notify();
                    return;
                }
                self.pending_archive_copy = None;
                self.pending_flat_extract = None;
                self.pending_cut = None;
                self.pending_basket_clear = None;
                self.status = tx("취소했습니다").into();
            }
            "copy" | "cut" => {
                if self.panels[a].archive_inner().is_some() {
                    if id == "copy" {
                        self.copy_from_archive();
                    } else {
                        self.status = tx("압축 안 항목은 반대 패널로 복사하거나 압축 풀기로 꺼내세요").into();
                    }
                } else {
                    self.clipboard = self.panels[a].selected_paths();
                    self.clipboard_cut = id == "cut";
                    let files = clipboard::Files { paths: self.clipboard.clone(), cut: self.clipboard_cut };
                    let sys = clipboard::write(&files).is_ok();
                    self.status = tf!(
                        "{}개 {} {}",
                        self.clipboard.len(),
                        if self.clipboard_cut { tx("잘라내기") } else { tx("복사") },
                        if sys { tx("(시스템 클립보드)") } else { tx("(내부 클립보드)") }
                    );
                }
            }
            "paste" => self.paste_into(a),
            "select_all" => {
                let p = &mut self.panels[a];
                p.selected = (0..p.entries.len()).collect();
            }
            "copy_other" => self.transfer_other(false),
            "move_other" => self.transfer_other(true),
            "refresh" => {
                self.refresh_all();
                self.refresh_panel(a);
                self.status = tx("새로 고침").into();
            }
            "toggle_preview" => {
                self.settings.preview = !self.settings.preview;
                self.save_settings();
            }
            "preview_side" => {
                self.settings.preview_side = match self.settings.preview_side.as_str() {
                    "right" => "bottom".into(),
                    "bottom" => "off".into(),
                    _ => "right".into(),
                };
                self.settings.preview = self.settings.preview_side != "off";
                self.save_settings();
                self.status = tf!("미리보기 위치: {}", side_text(&self.settings.preview_side));
            }
            "toggle_hidden" => {
                self.settings.show_hidden = !self.settings.show_hidden;
                self.save_settings();
                self.refresh_all();
                for p in &self.panels {
                    p.scroll_to_top();
                }
            }
            "switch_panel" => self.active = (a + 1) % self.panels.len(),
            "theme_dark" => {
                self.settings.theme = "dark".into();
                self.save_settings();
                self.apply_theme();
            }
            "theme_light" => {
                self.settings.theme = "light".into();
                self.save_settings();
                self.apply_theme();
            }
            "ntfs_index" => self.indexing.reindex(),
            "find_here" => self.open_search(false),
            "search_window" => self.open_search(true),
            "search_big" => self.open_search_window(cx),
            "zip_create" | "archive_create_7z" | "archive_create_tar" | "zip_create_named" => {
                let targets = self.panels[a].selected_paths();
                if targets.is_empty() {
                    self.status = tx("압축할 파일을 선택하세요").into();
                } else {
                    let name = self.panels[a].zip_default_name();
                    match id {
                        "zip_create_named" => {
                            self.compress = CompressState { name: name.clone(), ..Default::default() };
                            self.start_input(InputMode::ZipName, name);
                        }
                        _ => {
                            let format = match id {
                                "archive_create_7z" => archive::CreateFormat::SevenZ,
                                "archive_create_tar" => archive::CreateFormat::Tar,
                                _ => archive::CreateFormat::Zip,
                            };
                            let dest = fs_ops::unique_dest(self.panels[a].path(), &format!("{name}.{}", format.ext()));
                            self.archive_create(targets, dest, archive::CreateOptions { format, ..Default::default() });
                        }
                    }
                }
            }
            _ if id.starts_with("archive_opt_") => {
                match id {
                    "archive_opt_format_zip" => self.compress.format = archive::CreateFormat::Zip,
                    "archive_opt_format_7z" => self.compress.format = archive::CreateFormat::SevenZ,
                    "archive_opt_format_tar" => self.compress.format = archive::CreateFormat::Tar,
                    "archive_opt_split_0" => self.compress.split_mb = 0,
                    "archive_opt_split_20" => self.compress.split_mb = 20,
                    "archive_opt_split_50" => self.compress.split_mb = 50,
                    "archive_opt_split_100" => self.compress.split_mb = 100,
                    "archive_opt_split_custom" => {
                        self.compress.split_mb = 999;
                        self.compress_switch_field(2);
                    }
                    "archive_opt_field_name" => self.compress_switch_field(0),
                    "archive_opt_field_password" => self.compress_switch_field(1),
                    "archive_opt_field_custom" => self.compress_switch_field(2),
                    _ => {}
                }
            }
            "zip_name_ok" | "input_ok" => self.confirm_input(cx),
            "zip_name_cancel" | "input_cancel" => self.cancel_input(),
            "zip_extract" | "zip_extract_folder" => {
                if self.panels[a].archive_inner().is_some() {
                    self.transfer_other(false);
                } else {
                    let dest = self.panels[a].path().clone();
                    self.extract_selected(dest, id == "zip_extract");
                }
            }
            "zip_extract_pick" => {
                self.pick(true, tx("압축을 풀 폴더"), cx, |this, dest| {
                    if this.panels[this.active].archive_inner().is_some() {
                        this.extract_entries(dest);
                    } else {
                        this.extract_selected(dest, false);
                    }
                });
            }
            "zip_add" => self.add_selected_to_zip(cx),
            "fav_add" => {
                let path = if self.panels[a].archive_inner().is_some() {
                    self.panels[a].path().clone()
                } else if network::is_server_path(self.panels[a].path()) || self.panels[a].is_mypc() {
                    // 목록의 줄 이름이 곧 공유 주소·드라이브 경로다.
                    self.panels[a]
                        .cursor
                        .and_then(|i| self.panels[a].entries.get(i))
                        .map(|e| self.panels[a].path().join(&e.name))
                        .unwrap_or_else(|| self.panels[a].path().clone())
                } else {
                    self.panels[a]
                        .selected_paths()
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| self.panels[a].path().clone())
                };
                if !self.settings.favorites.contains(&path) {
                    self.settings.favorites.push(path.clone());
                    self.save_settings();
                }
                self.status = tf!("즐겨찾기 추가: {}", path.display());
            }
            "reveal" => {
                if let Some(path) = self.panels[a].selected_paths().into_iter().next() {
                    fs_ops::reveal(&path);
                }
            }
            "copy_path" => {
                let paths = if network::is_server_path(self.panels[a].path()) || self.panels[a].is_mypc() {
                    self.panels[a]
                        .cursor
                        .and_then(|i| self.panels[a].entries.get(i))
                        .map(|e| vec![self.panels[a].path().join(&e.name)])
                        .unwrap_or_default()
                } else {
                    self.panels[a].selected_paths()
                };
                let text = paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status = tx("경로 복사 완료").into();
            }
            // 단축키 안내는 설정의 단축키 쪽에 있다.
            "help" => {
                self.show_settings = true;
                self.settings_page = 8;
            }
            "undo" => self.undo_last(),
            "batch_rename" => {
                if self.panels[a].archive_inner().is_some() {
                    self.status = archive::edit_blocked(self.panels[a].path())
                        .unwrap_or_else(|| tx("압축 파일 안에서는 일괄 이름 변경을 할 수 없습니다").into());
                } else if self.panels[a].selected_paths().len() < 1 {
                    self.status = tx("이름을 바꿀 파일을 선택하세요").into();
                } else {
                    self.start_input(InputMode::BatchRename, "{name}_{n}");
                }
            }
            "shell_menu" => {
                let paths = self.panels[a].selected_paths();
                // 압축 파일이 골라져 있을 때만 "여기에 압축 풀기"를 고를 수 있다.
                let has_archive = paths.iter().any(|p| archive::is_archive(p));
                if let Some(sh) = &self.shell {
                    sh.menu(paths, false, vec![
                        shell::OwnItem::new(1, self.menu_label("Zip 파일로 압축", "zip_create")),
                        shell::OwnItem::new(4, tx("7z 파일로 압축")),
                        shell::OwnItem::new(5, tx("TAR 파일로 압축")),
                        shell::OwnItem::new(3, tx("압축 추가 옵션…")),
                        shell::OwnItem::new(2, tx("여기에 압축 풀기 (R.S AllDir)")).enabled(has_archive),
                    ]);
                } else { self.status = tx("Windows에서만 쓸 수 있습니다").into(); }
            }
            "shell_verb_link" | "shell_verb_print" | "shell_verb_runas" | "shell_verb_pintohome" | "shell_verb_pintostartscreen" | "shell_verb_mount" => {
                let verb = match id { "shell_verb_link" => "link", "shell_verb_print" => "print", "shell_verb_runas" => "runas", "shell_verb_pintostartscreen" => "pintostartscreen", "shell_verb_mount" => "mount", _ => "pintohome" };
                let paths = self.panels[a].selected_paths();
                if paths.is_empty() { self.status = tx("파일을 먼저 선택하세요").into(); }
                else if let Some(sh) = &self.shell { sh.verb(paths, verb); }
            }
            "properties" => { if let Some(sh) = &self.shell { sh.properties(self.panels[a].selected_paths()); } }
            "open_with" => { if let (Some(sh), Some(path)) = (&self.shell, self.panels[a].selected_paths().into_iter().next()) { sh.open_with(path); } }
            "compare_preview" => { self.settings.compare_preview = !self.settings.compare_preview; self.save_settings(); }
            // 빈 곳의 우클릭 메뉴: 대상은 패널의 폴더다.
            "new_text" => {
                if self.panels[a].archive_inner().is_none() {
                    let dest = fs_ops::unique_dest(self.panels[a].path(), &format!("{}.txt", tx("새 텍스트 파일")));
                    self.status = match std::fs::File::create_new(&dest) {
                        Ok(_) => tf!("파일 생성: {}", dest.display()),
                        Err(e) => tf!("파일 만들기 실패: {e}"; e),
                    };
                    self.refresh_all();
                }
            }
            _ if id.starts_with("user_cmd:") => {
                if self.panels[a].archive_inner().is_some() {
                    self.status = tx("압축 파일 안에서는 사용자 명령을 실행할 수 없습니다. 풀어서 실행하세요").into();
                } else if let Some(command) = id
                    .strip_prefix("user_cmd:")
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|i| self.settings.user_commands.get(i))
                    .cloned()
                {
                    let selected = self.panels[a].selected_paths();
                    let dir = self.panels[a].path().clone();
                    self.status = match user_commands::run(&command, &selected, &dir) {
                        Ok(_) => tf!("사용자 명령 실행: {}", command.name),
                        Err(e) => tf!("사용자 명령 실행 실패: {e}"; e),
                    };
                }
            }
            _ if id.starts_with("new_ext_") => {
                if let (Some(kind), None) = (shellnew::kinds().iter().find(|k| k.id == id), self.panels[a].archive_inner()) {
                    let dest = fs_ops::unique_dest(self.panels[a].path(), &format!("{}.{}", tx(kind.name), kind.ext));
                    self.status = match shellnew::create(&kind.body, &dest) {
                        Ok(()) => tf!("파일 생성: {}", dest.display()),
                        Err(e) => tf!("파일 만들기 실패: {e}"; e),
                    };
                    self.refresh_all();
                }
            }
            "terminal" => {
                let dir = self.panels[a].path().clone();
                // Windows 터미널이 없으면 명령 프롬프트를 새 창으로 연다.
                let opened = std::process::Command::new("wt").arg("-d").arg(&dir).spawn().is_ok()
                    || std::process::Command::new("cmd").args(["/c", "start", "cmd"]).current_dir(&dir).spawn().is_ok();
                if !opened {
                    self.status = tx("터미널을 열지 못했습니다").into();
                }
            }
            "folder_properties" => {
                if let Some(sh) = &self.shell {
                    sh.properties(vec![self.panels[a].path().clone()]);
                }
            }
            "folder_shell_menu" => {
                if let Some(sh) = &self.shell {
                    sh.menu(vec![self.panels[a].path().clone()], true, vec![]);
                }
            }
            "edit" => self.edit_selected(cx),
            "open" => {
                if let Some(i) = self.panels[a].cursor {
                    self.open_entry(a, i);
                }
            }
            _ => {
                if let Some(n) = id.strip_prefix("panels_").and_then(|v| v.parse::<usize>().ok()) {
                    self.set_panel_count(n);
                } else if let Some(sort) = id.strip_prefix("sort_") {
                    self.sort_by(sort);
                } else if let Some(view) = id.strip_prefix("view_") {
                    self.settings.view = view.into();
                    self.remember_current_folder();
                    self.save_settings();
                } else if id == "toggle_view" {
                    self.settings.view = if self.settings.is_grid() { "list".into() } else { "grid".into() };
                    self.remember_current_folder();
                    self.save_settings();
                }
            }
        }
        cx.notify();
    }

    /// `idx` 패널의 지금 폭. 아직 그리지 않았으면 넉넉한 기본값.
    fn panel_width(&self, idx: usize) -> f32 {
        self.panel_widths.get(idx).copied().unwrap_or(470.)
    }

    fn set_panel_count(&mut self, n: usize) {
        let n = n.clamp(1, settings::MAX_PANELS);
        if self.settings.panel_count != n {
            self.settings.panel_count = n;
            self.save_settings();
        }
        while self.panels.len() < n {
            let mut p = Panel::new(self.start_path());
            let (h, s) = (self.show_hidden(), self.sort());
            p.reload(h, &s);
            self.panels.push(p);
        }
        self.panels.truncate(n);
        self.active = self.active.min(n - 1);
    }

    fn confirm_input(&mut self, cx: &mut Context<Self>) {
        let a = self.active;
        let text = self.input.text.trim().to_string();
        let targets = std::mem::take(&mut self.input_targets);
        match self.input_mode {
            InputMode::TagEdit => {
                self.apply_tag_editor(targets);
                cx.notify();
                return;
            }
            InputMode::SavedSearchName => {
                self.apply_saved_search_name();
                cx.notify();
                return;
            }
            InputMode::Rename => {
                if let Some((zip, inner_dir)) = self.input_archive.take() {
                    if let Some(from) = targets.first() {
                        let old = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if old != text {
                            // 겹침·쓸 수 없는 이름은 입력을 닫지 않고 바로 알려 준다.
                            let problem = fs_ops::validate_name(&text).err().or_else(|| {
                                self.panels[a]
                                    .entries
                                    .iter()
                                    .any(|e| e.name != old && e.name.to_lowercase() == text.to_lowercase())
                                    .then(|| tf!("같은 이름이 이미 있습니다: {new_name}"; new_name = text))
                            });
                            if let Some(problem) = problem {
                                self.status = problem;
                                self.input_targets = targets;
                                self.input_archive = Some((zip, inner_dir));
                                cx.notify();
                                return;
                            }
                            let inner = if inner_dir.is_empty() { old } else { format!("{inner_dir}/{old}") };
                            self.rename_in_archive(zip, inner, text.clone());
                        }
                    }
                } else if let Some(from) = targets.first() {
                    if from.file_name().is_some_and(|n| n.to_string_lossy() != text) {
                        match fs_ops::rename_one(from, &text) {
                            Ok(pairs) => {
                                if classify::remap(&mut self.settings.tag_records, &pairs) > 0 {
                                    self.save_settings();
                                }
                                self.undo.push_rename(pairs);
                                self.status = tf!("이름 변경: {text}"; text);
                                self.record_completed_job(tx("이름 변경").into(), 1, from.clone(), jobs::JobState::Success, self.status.clone());
                                self.refresh_all();
                                self.panels[a].select_name(&text);
                            }
                            Err(e) => {
                                // 고친 글자를 버리지 않고 다시 고치게 둔다.
                                self.status = e;
                                self.input_targets = targets;
                                cx.notify();
                                return;
                            }
                        }
                    }
                }
            }
            InputMode::NewFolder => {
                if let Some((zip, inner)) = self.input_archive.take() {
                    if !text.is_empty() {
                        match fs_ops::validate_name(&text) {
                            Ok(()) => self.new_folder_in_archive(zip, inner, text.clone()),
                            Err(e) => self.status = e,
                        }
                    }
                } else if let (Some(dir), false) = (targets.first(), text.is_empty()) {
                    match fs_ops::validate_name(&text) {
                        Ok(()) => {
                            let dest = fs_ops::unique_dest(dir, &text);
                            self.status = match std::fs::create_dir(&dest) {
                                Ok(()) => tf!("폴더 생성: {}", dest.display()),
                                Err(e) => tf!("폴더 생성 실패: {e}"; e),
                            };
                            self.refresh_all();
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
            InputMode::ZipName => {
                self.compress_sync_field();
                let name = self.compress.name.trim().to_string();
                let problem = if targets.is_empty() || name.is_empty() {
                    Some(tx("압축 파일 이름을 입력하세요").to_string())
                } else if let Err(e) = fs_ops::validate_name(&name) {
                    Some(e)
                } else if self.compress.format == archive::CreateFormat::Tar && !self.compress.password.is_empty() {
                    Some(tx("TAR 형식은 비밀번호를 걸 수 없습니다. ZIP이나 7z를 고르세요").to_string())
                } else if self.compress.split_mb == 999
                    && self.compress.custom_mb.trim().parse::<u64>().map(|mb| mb == 0).unwrap_or(true)
                {
                    Some(tx("나눌 크기는 MB 단위 숫자로 입력하세요 (예: 30)").to_string())
                } else {
                    None
                };
                if let Some(problem) = problem {
                    // 창을 닫지 않고 고치게 둔다.
                    self.status = problem;
                    self.input_targets = targets;
                    cx.notify();
                    return;
                }
                let first = targets.first().unwrap();
                let dir = first.parent().map(PathBuf::from).unwrap_or_default();
                let split_mb = match self.compress.split_mb {
                    0 => None,
                    999 => self.compress.custom_mb.trim().parse::<u64>().ok(),
                    mb => Some(mb),
                };
                let file_name = format!("{name}.{}", self.compress.format.ext());
                let dest = if split_mb.is_some() {
                    // 조각 이름(.001)이 겹치지 않는 기본 이름을 고른다.
                    let first_part = fs_ops::unique_dest(&dir, &format!("{file_name}.001"));
                    let text = first_part.to_string_lossy().into_owned();
                    PathBuf::from(text.strip_suffix(".001").unwrap_or(&text).to_string())
                } else {
                    fs_ops::unique_dest(&dir, &file_name)
                };
                let options = archive::CreateOptions {
                    format: self.compress.format,
                    password: (!self.compress.password.is_empty()).then(|| self.compress.password.clone()),
                    split_bytes: split_mb.map(|mb| mb * 1024 * 1024),
                };
                self.archive_create(targets.clone(), dest, options);
            }
            InputMode::Path => {
                let path = fs_ops::native(std::path::Path::new(&text));
                let (h, s) = (self.show_hidden(), self.sort());
                if text == tx("내 PC") || text == mypc::SENTINEL {
                    self.panels[a].go(mypc::path(), None, h, &s);
                } else if network::parse(&text).is_some() {
                    // `\\서버`는 공유 목록, `\\서버\공유`는 그 폴더. 비동기로 접속한다.
                    self.open_unc(a, PathBuf::from(&text));
                } else if netjobs::is_remote(&path) {
                    self.open_remote(a, path);
                } else if path.is_dir() {
                    self.panels[a].go(path, None, h, &s);
                } else if archive::is_archive(&path) {
                    self.panels[a].go(path, Some(String::new()), h, &s);
                } else {
                    self.status = tf!("폴더 없음: {text}"; text);
                }
            }
            InputMode::Search => self.run_search(cx),
            InputMode::Password => {
                if let Some(path) = self.pending_archive.take() {
                    match archive::list_pw(&path, "", Some(&text)) {
                        Ok(_) => {
                            if let Ok(mut g) = ARCHIVE_PW.lock() { g.insert(path.clone(), text); }
                            if self.blocked_job.is_some() {
                                self.resume_blocked_job(None);
                            } else {
                                let (h, s) = (self.show_hidden(), self.sort());
                                self.panels[a].go(path, Some(String::new()), h, &s);
                                self.status = tx("압축 파일 열기").into();
                            }
                        }
                        Err(e) => {
                            self.status = e;
                            if self.blocked_job.is_some() {
                                self.cancel_blocked_job();
                            }
                        }
                    }
                }
            }
            InputMode::BatchRename => {
                let items = targets;
                let rules = batch_rename::Rules { pattern: text.clone(), ..Default::default() };
                let planned = batch_rename::plan(&items, &rules);
                match batch_rename::apply(&planned) {
                    Ok(pairs) => { let n = pairs.len(); let path = pairs.first().map(|(from, _)| from.clone()).unwrap_or_default(); if classify::remap(&mut self.settings.tag_records, &pairs) > 0 { self.save_settings(); } self.undo.push_rename(pairs); self.status = tf!("{n}개 일괄 이름 변경 완료 ({key} 되돌리기)"; n, key = self.keymap.label(keymap::Action::Undo)); self.record_completed_job(tx("일괄 이름 변경").into(), n, path, jobs::JobState::Success, self.status.clone()); }
                    Err(e) => { self.status = tf!("일괄 이름 변경 실패: {e}"; e); self.record_completed_job(tx("일괄 이름 변경").into(), items.len(), items.first().cloned().unwrap_or_default(), jobs::JobState::Failed, self.status.clone()); }
                }
                self.refresh_all();
            }
            InputMode::WorkspaceName => self.save_workspace(&text),
            InputMode::ExtColor => self.add_ext_rule(&text),
            InputMode::ContextGroupName => self.confirm_context_group_name(&text),
            InputMode::UserCommandName => {
                if text.is_empty() {
                    self.status = tx("사용자 명령 이름을 입력하세요").into();
                    self.input_targets = targets;
                    cx.notify();
                    return;
                }
                self.user_command_pending_name = text;
                let existing = self
                    .user_command_edit
                    .and_then(|i| self.settings.user_commands.get(i))
                    .map(|c| c.command.clone())
                    .unwrap_or_else(|| "notepad {file}".to_string());
                self.start_input(InputMode::UserCommandCommand, existing);
                cx.notify();
                return;
            }
            InputMode::UserCommandCommand => {
                match user_commands::UserCommand::new(&self.user_command_pending_name, &text) {
                    Some(command) => {
                        match self.user_command_edit {
                            Some(i) if i < self.settings.user_commands.len() => self.settings.user_commands[i] = command,
                            _ => self.settings.user_commands.push(command),
                        }
                        self.save_settings();
                        self.status = tx("사용자 명령을 저장했습니다. 우클릭 메뉴의 사용자 명령에서 실행합니다").into();
                    }
                    None => self.status = tx("실행할 명령을 입력하세요").into(),
                }
                self.user_command_edit = None;
                self.user_command_pending_name.clear();
                self.user_commands_open = true;
            }
            InputMode::Filter => self.set_filter(a, text),
            InputMode::SelectPattern => {
                if !text.is_empty() {
                    let added = self.panels[a].select_matching(&text);
                    self.status = tf!("{added}개를 더 골랐습니다 ({pattern})"; added, pattern = text);
                    self.last_pattern = text;
                }
            }
            InputMode::CleanupCount => self.confirm_cleanup_trash(),
            InputMode::SpaceSearch => self.space_query = text,
            InputMode::None | InputMode::SettingsFind | InputMode::CommandPalette | InputMode::ManualSearch => {}
        }
        self.cancel_input();
        cx.notify();
    }

    /// 패널 목록 필터를 걸거나 바꾸거나 푼다(빈 글). 상태 줄에 결과를 알린다.
    fn set_filter(&mut self, panel: usize, filter: String) {
        let sort = self.sort();
        let p = &mut self.panels[panel];
        if !p.set_filter(&filter, &sort) {
            self.status = tx("이 위치에서는 이 작업을 할 수 없습니다").into();
            return;
        }
        self.status = if p.filter.is_empty() {
            tx("필터를 풀었습니다").into()
        } else {
            let (shown, total) = (p.entries.len(), p.entries.len() + p.filtered_out.len());
            tf!("필터 {filter}: {shown}/{total}개 보임 (Esc 풀기)"; filter = p.filter, shown, total)
        };
    }

    /// 닫은 탭을 기억한다(다시 열기용).
    pub(crate) fn remember_closed_tab(&mut self, tab: Tab) {
        self.closed_tabs.push(tab);
        if self.closed_tabs.len() > CLOSED_TABS_MAX {
            self.closed_tabs.remove(0);
        }
    }

    /// 입력 글이 바뀌었다. 필터는 바로 거르고, 주소 입력은 자동 완성을 고친다.
    fn input_changed(&mut self) {
        match self.input_mode {
            InputMode::Filter => {
                let text = self.input.text.clone();
                let sort = self.sort();
                self.panels[self.active].set_filter(&text, &sort);
            }
            InputMode::Path => self.update_suggest(),
            InputMode::CommandPalette => self.palette_sel = 0,
            _ => {}
        }
    }

    /// 주소창 글에 맞춰 자동 완성을 고친다. 처음 보는 부모 폴더는 백그라운드에서 읽는다.
    fn update_suggest(&mut self) {
        let text = self.input.text.clone();
        let Some((parent, prefix)) = suggest_split(&text) else {
            self.suggest.items.clear();
            self.suggest.sel = None;
            return;
        };
        if self.suggest.parent != parent {
            let pending = self.suggest.rx.as_ref().is_some_and(|(p, _)| p == parent);
            if !pending {
                let (tx_names, rx) = std::sync::mpsc::channel();
                let dir = PathBuf::from(parent);
                let show_hidden = self.show_hidden();
                std::thread::spawn(move || {
                    let mut names: Vec<String> = std::fs::read_dir(&dir)
                        .map(|rd| {
                            rd.flatten()
                                .take(5000)
                                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                                .filter(|e| show_hidden || !panel::is_hidden(&e.file_name().to_string_lossy(), e.metadata().ok().as_ref()))
                                .map(|e| e.file_name().to_string_lossy().into_owned())
                                .collect()
                        })
                        .unwrap_or_default();
                    names.sort_by_cached_key(|n| name_key(n));
                    let _ = tx_names.send(names);
                });
                self.suggest.rx = Some((parent.to_string(), rx));
            }
            self.suggest.items.clear();
            self.suggest.sel = None;
            return;
        }
        self.suggest.items = suggest_items(parent, &self.suggest.names, prefix);
        self.suggest.sel = self.suggest.sel.filter(|&i| i < self.suggest.items.len());
    }

    /// 자동 완성 폴더 읽기가 끝났으면 받는다. 다시 그려야 하면 true.
    fn poll_suggest(&mut self) -> bool {
        let Some((parent, rx)) = &self.suggest.rx else { return false };
        let Ok(names) = rx.try_recv() else { return false };
        self.suggest.parent = parent.clone();
        self.suggest.names = names;
        self.suggest.rx = None;
        if self.input_mode == InputMode::Path {
            self.update_suggest();
        }
        true
    }

    /// 고른(없으면 첫) 제시를 주소칸에 넣는다. 이어서 그 아래 폴더를 제시하게 끝에 `\`를 붙인다.
    fn accept_suggest(&mut self) -> bool {
        let Some(item) = self.suggest.sel.or((!self.suggest.items.is_empty()).then_some(0)).and_then(|i| self.suggest.items.get(i)).cloned() else {
            return false;
        };
        self.input.set(format!("{item}\\"));
        self.suggest.sel = None;
        self.update_suggest();
        true
    }

    /// 위 검색 결과가 떠 있을 때의 키: 위·아래·PageUp/Down으로 고르고(이동 없이 미리보기),
    /// Enter는 고른 결과의 위치로, 칸의 글을 고친 뒤의 Enter는 새로 찾는다.
    fn hit_key(&mut self, key: &str, mods: Modifiers, cx: &mut Context<Self>) -> bool {
        if !self.search_open || self.search_hits.is_empty() || mods.control || mods.alt || !matches!(self.input_mode, InputMode::None | InputMode::Search) {
            return false;
        }
        let last = self.search_hits.len() - 1;
        let next = match (key, self.search_sel) {
            ("up", Some(i)) => i.saturating_sub(1),
            ("down", Some(i)) => (i + 1).min(last),
            ("home", _) => 0,
            ("end", _) => last,
            ("pageup", Some(i)) => i.saturating_sub(8),
            ("pagedown", Some(i)) => (i + 8).min(last),
            ("up" | "pageup", None) => last,
            ("down" | "pagedown", None) => 0,
            ("enter", sel) => {
                self.go_to_hit(sel.unwrap_or(0));
                self.cancel_input();
                cx.notify();
                return true;
            }
            _ => return false,
        };
        self.select_hit(next, cx);
        self.scroll_hit_into_view(next);
        cx.notify();
        true
    }

    /// 그림·PDF 미리보기 확대·축소. 배율을 돌려준다.
    pub(crate) fn zoom_preview(&mut self, step: i32) -> f32 {
        self.preview_zoom = preview::zoom_step(self.preview_zoom, step);
        if self.preview_zoom <= 1.0 {
            self.preview_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.preview_zoom
    }

    /// 다른 파일을 고르면 미리보기 배율·회전·반전·스크롤을 처음으로 되돌린다.
    pub(crate) fn reset_preview_view(&mut self) {
        self.preview_zoom = 1.0;
        self.preview_rotate = 0;
        self.preview_flip = false;
        self.preview_drag = None;
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let mods = ks.modifiers;

        // 선택 팝업: 방향키·Tab으로 박스를 옮기고 Enter로 고른 박스를 실행한다.
        let dialog_actions: Option<&[&str]> = if self.confirm_delete.is_some() {
            Some(&["delete_cancel", "delete_confirmed"])
        } else if self.pending_conflict.is_some() {
            Some(&["conflict_cancel", "conflict_skip", "conflict_keep", "conflict_replace"])
        } else if self.confirm_archive_delete.is_some() {
            Some(&["archive_delete_cancel", "archive_delete_confirmed"])
        } else if self.cleanup_confirm.is_some() && self.input_mode != InputMode::CleanupCount {
            Some(&["cleanup_trash_cancel", "cleanup_trash_confirm"])
        } else {
            None
        };
        if let Some(actions) = dialog_actions {
            if self.dialog_focus >= actions.len() {
                self.dialog_focus = actions.len() - 1;
            }
            match key {
                "tab" | "right" | "down" => {
                    self.dialog_focus = (self.dialog_focus + 1) % actions.len();
                }
                "left" | "up" => {
                    self.dialog_focus = (self.dialog_focus + actions.len() - 1) % actions.len();
                }
                "enter" => self.action(actions[self.dialog_focus], cx),
                "escape" => self.action(actions[0], cx),
                _ => {}
            }
            cx.notify();
            return;
        }

        if self.hit_key(key, mods, cx) {
            return;
        }

        // 검색 미리보기를 누른 뒤에는 Space·←/→가 재생 조작이다.
        // 검색 칸을 다시 누르면 초점이 풀려 Space가 글자 입력으로 돌아간다.
        if self.search_open
            && self.search_media_player.focused
            && !mods.control
            && !mods.alt
            && !mods.shift
            && matches!(key, "space" | "left" | "right")
        {
            match key {
                "space" => self.search_media_player.toggle(),
                "left" => self.search_media_player.seek_by(-5.0),
                _ => self.search_media_player.seek_by(5.0),
            }
            cx.notify();
            return;
        }

        if self.input_mode != InputMode::None {
            // 글자는 IME·WM_CHAR 경로(EntityInputHandler)로만 들어온다. 여기서 또 넣으면 두 번 들어간다.
            let suggesting = self.input_mode == InputMode::Path && !self.suggest.items.is_empty();
            match key {
                // 주소 자동 완성: ↓↑로 고르고 Tab으로 넣는다. 고른 채 Enter면 그 폴더로 간다.
                "down" if suggesting => {
                    let n = self.suggest.items.len();
                    self.suggest.sel = Some(self.suggest.sel.map_or(0, |i| (i + 1) % n));
                }
                "up" if suggesting => {
                    let n = self.suggest.items.len();
                    self.suggest.sel = Some(self.suggest.sel.map_or(n - 1, |i| (i + n - 1) % n));
                }
                "tab" if suggesting => {
                    self.accept_suggest();
                }
                "enter" if suggesting && self.suggest.sel.is_some() => {
                    if let Some(item) = self.suggest.sel.and_then(|i| self.suggest.items.get(i)).cloned() {
                        self.input.set(item);
                    }
                    self.confirm_input(cx);
                }
                // 필터 입력에서 Esc는 필터를 풀고 닫는다.
                "escape" if self.input_mode == InputMode::Filter => {
                    self.cancel_input();
                    self.set_filter(self.active, String::new());
                }
                "down" if self.input_mode == InputMode::CommandPalette => {
                    let n = self.palette_commands().len();
                    if n > 0 { self.palette_sel = (self.palette_sel + 1) % n; }
                }
                "up" if self.input_mode == InputMode::CommandPalette => {
                    let n = self.palette_commands().len();
                    if n > 0 { self.palette_sel = (self.palette_sel + n - 1) % n; }
                }
                "enter" if self.input_mode == InputMode::CommandPalette => self.run_palette_selection(cx),
                "escape" if self.input_mode == InputMode::CommandPalette => self.cancel_input(),
                // 설명서 검색: Enter는 첫 결과 장으로, Esc는 창을 닫는다.
                "enter" if self.input_mode == InputMode::ManualSearch => {
                    let sections = manual::sections(lang::current());
                    if let Some(&first) = manual::search(&sections, &self.input.text).first() {
                        self.manual_section = first;
                        self.manual_scroll.set_offset(point(px(0.), px(0.)));
                    }
                }
                "escape" if self.input_mode == InputMode::ManualSearch => self.close_manual(),
                // 설정 찾기는 글자를 칠 때마다 바로 걸러 보이므로 Enter가 할 일이 없다.
                "enter" if self.input_mode == InputMode::SettingsFind => {}
                "b" if mods.control && self.search_open => self.basket_add_selected(),
                "enter" if self.search_open => self.run_search(cx),
                // Tab은 검색 범위를 이 폴더 ↔ 전체로 바꾼다.
                "tab" if self.search_open => {
                    self.search_all = !self.search_all;
                    self.run_search(cx);
                }
                "tab" if self.input_mode == InputMode::ZipName => {
                    let next = if self.compress.split_mb == 999 {
                        (self.compress.field + 1) % 3
                    } else if self.compress.field == 0 {
                        1
                    } else {
                        0
                    };
                    self.compress_switch_field(next);
                }
                "enter" => self.confirm_input(cx),
                // 찾는 중이면 첫 Esc는 검색만 멈추고, 다음 Esc가 창을 닫는다.
                "escape" if self.search_open && self.search_busy => self.stop_search(),
                "escape" => {
                    self.close_search();
                }
                "backspace" => self.input.backspace(),
                "delete" => self.input.delete(),
                "left" => self.input.left(),
                "right" => self.input.right(),
                "home" => self.input.home(),
                "end" => self.input.end(),
                "v" if mods.control => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.input.replace(None, &text);
                    }
                }
                "a" if mods.control => {
                    let all = self.input.text.clone();
                    self.input.set_selected(all);
                }
                "c" | "x" if mods.control => {
                    // 고른 글자가 없으면 입력 전체를 복사한다.
                    let (_, selected, _) = self.input.parts();
                    let text = if selected.is_empty() { self.input.text.clone() } else { selected };
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    if key == "x" {
                        self.input.backspace();
                    }
                }
                _ => {}
            }
            if matches!(key, "backspace" | "delete" | "v" | "x") {
                self.input_changed();
            }
            cx.notify();
            return;
        }

        let a = self.active;
        if self.show_settings && self.capture_shortcut.is_none() {
            if key == "escape" || self.keymap.action_for(mods.control, mods.alt, mods.shift, key) == Some(keymap::Action::Settings) {
                self.show_settings = false;
                cx.notify();
            }
            return;
        }
        if let Some(act) = self.capture_shortcut.take() {
            if key != "escape" {
                let mut parts = vec![];
                if mods.control { parts.push("Ctrl"); }
                if mods.alt { parts.push("Alt"); }
                if mods.shift { parts.push("Shift"); }
                let key_name = key.to_uppercase();
                parts.push(&key_name);
                if let Some(sc) = keymap::Shortcut::parse(&parts.join("+")) {
                    self.keymap.set(act, Some(sc));
                    self.settings.shortcuts = self.keymap.overrides();
                    self.save_settings();
                    self.status = tf!("단축키 변경: {}", self.keymap.label(act));
                }
            }
            cx.notify();
            return;
        }
        // Ctrl+"+"(Shift+=)와 Ctrl+"_"도 확대·축소로 받는다. "+"는 단축키로 적을 수 없어 이렇게 맞춘다.
        let key = match key {
            "+" | "plus" if mods.control => "=",
            "_" | "underscore" if mods.control => "-",
            other => other,
        };
        if let Some(act) = self.keymap.action_for(mods.control, mods.alt, mods.shift, key) {
            self.run_key_action(act, cx);
            cx.notify();
            return;
        }
        // Ctrl+방향키는 고른 것을 두고 커서만 옮기고, Ctrl+Space로 그 줄을 고르거나 뺀다.
        if mods.control && !mods.alt {
            match key {
                "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" => {
                    self.move_cursor(key, mods.shift, true);
                    cx.notify();
                    return;
                }
                "space" => {
                    let p = &mut self.panels[a];
                    if let Some(i) = p.cursor {
                        if !p.selected.remove(&i) {
                            p.selected.insert(i);
                        }
                        p.anchor = Some(i);
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        // 예전에는 Ctrl+글자를 Shift·Alt가 섞여도 받았다(Ctrl+Shift+C도 복사). 그 동작을 지키려고,
        // 딱 맞는 키가 없으면 Shift·Alt를 뺀 Ctrl+키로 한 번 더 찾는다. Ctrl 조합은 글자 찾기로 넘기지 않는다.
        if mods.control {
            if let Some(act) = self.keymap.action_for(true, false, false, key) {
                self.run_key_action(act, cx);
            }
            cx.notify();
            return;
        }
        // Alt+Shift+←처럼 Shift가 섞여도 Alt 조합(뒤로·앞으로·위로·속성)으로 받는다.
        if mods.alt && mods.shift {
            if let Some(act) = self.keymap.action_for(false, true, false, key) {
                self.run_key_action(act, cx);
                cx.notify();
                return;
            }
        }
        if key == "space" && !mods.alt && !mods.shift && !self.search_open && !self.tools_open {
            if self.media_player.has_session() {
                self.media_player.toggle();
                cx.notify();
                return;
            }
        }
        if self.media_player.focused && !mods.alt && !mods.shift && matches!(key, "left" | "right") {
            if self.media_player.has_session() {
                self.media_player.seek_by(if key == "left" { -5.0 } else { 5.0 });
                cx.notify();
                return;
            }
        }
        match key {
            // 뒤로·앞으로·위로(Alt+방향키)와 속성(Alt+Enter)은 이제 단축키 표에 있다.
            "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" => self.move_cursor(key, mods.shift, false),
            "menu" => self.keyboard_menu(),
            "f10" if mods.shift => self.keyboard_menu(),
            "enter" => {
                if let Some(i) = self.panels[a].cursor {
                    self.open_entry(a, i);
                }
            }
            "backspace" => self.nav(a, netjobs::Nav::Up),
            "tab" => self.active = (a + 1) % self.panels.len(),
            // Delete·F2·F5·Ctrl+F5/Ctrl+F6은 단축키 표에서 처리한다. 설정에서 키를 바꾸면 옛 키는 더 이상 먹지 않는다.
            // Shift가 섞인 F키(Shift+F2 등)는 예전처럼 Shift를 뺀 키로 받는다.
            _ if mods.shift && !mods.alt && self.keymap.action_for(false, false, false, key).is_some() && key != "delete" => {
                if let Some(act) = self.keymap.action_for(false, false, false, key) {
                    self.run_key_action(act, cx);
                }
            }
            // 글자를 치면 그 이름으로 시작하는 줄로 간다. 같은 글자를 거듭 치면 다음 줄로 넘어간다.
            _ if !mods.alt && ks.key_char.as_deref().is_some_and(|c| c.chars().count() == 1 && !c.trim().is_empty()) => {
                let typed = ks.key_char.clone().unwrap_or_default().to_lowercase();
                let now = std::time::Instant::now();
                if now.duration_since(self.typeahead.1).as_millis() > 1000 {
                    self.typeahead.0.clear();
                }
                self.typeahead.1 = now;
                let repeated = !self.typeahead.0.is_empty() && self.typeahead.0.chars().all(|c| typed.starts_with(c));
                self.typeahead.0.push_str(&typed);
                let word = if repeated { typed.clone() } else { self.typeahead.0.clone() };
                let p = &mut self.panels[a];
                let n = p.entries.len();
                if n > 0 {
                    let start = p.cursor.map_or(0, |c| if repeated { c + 1 } else { c });
                    let found = (0..n).map(|k| (start + k) % n).find(|&i| p.entries[i].name.to_lowercase().starts_with(&word));
                    if let Some(i) = found {
                        p.selected.clear();
                        p.selected.insert(i);
                        p.anchor = Some(i);
                        p.cursor = Some(i);
                        p.reveal(i);
                    }
                }
            }
            "escape" => {
                // 필터가 걸려 있으면 첫 Esc는 필터만 푼다.
                if self.open_menu.is_none() && self.context_menu.is_none() && self.path_popup.is_none() && !self.panels[a].filter.is_empty() {
                    self.set_filter(a, String::new());
                    cx.notify();
                    return;
                }
                self.open_menu = None;
                self.open_submenu = None;
                self.context_menu = None;
                self.path_popup = None;
                self.tools_open = false;
                self.space_open = false;
                self.show_settings = false;
                self.search_hits.clear();
            }
            _ => {}
        }
        cx.notify();
    }
}

impl App {
    /// 지금 패널이 다 읽은 로컬 폴더면 최근 폴더에 적는다.
    fn note_recent_dir(&mut self) {
        let p = &self.panels[self.active];
        if p.is_loading() || p.error.is_some() || p.archive_inner().is_some() || p.is_mypc() {
            return;
        }
        let path = p.path();
        if self.recent_seen.as_ref() == Some(path) || network::is_server_path(path) || network::is_unc(path) || netjobs::is_remote(path) {
            return;
        }
        let path = path.clone();
        settings::push_recent_dir(&mut self.settings.recent_dirs, &path);
        self.recent_seen = Some(path);
        self.save_settings();
    }

    /// 단축키 표의 액션을 실행한다. 메뉴·키 입력이 같은 길을 쓴다.
    fn run_key_action(&mut self, act: keymap::Action, cx: &mut Context<Self>) {
        use keymap::Action::*;
        let a = self.active;
        match act {
            QuickSearch => self.open_search(false),
            FindWindow => self.open_search(true),
            Settings => self.show_settings = !self.show_settings,
            NewTab => self.action("new_tab", cx),
            CloseTab => self.action("close_tab", cx),
            NextTab => self.action("next_tab", cx),
            PrevTab => self.action("prev_tab", cx),
            ReopenTab => self.action("reopen_tab", cx),
            SelectAll => self.action("select_all", cx),
            Rename => self.action("rename", cx),
            BatchRename => self.action("batch_rename", cx),
            Delete => self.action("delete", cx),
            Edit => self.action("edit", cx),
            DeletePermanent => self.action("delete_permanent", cx),
            Undo => self.action("undo", cx),
            Redo => self.action("redo", cx),
            Copy => self.action("copy", cx),
            Cut => self.action("cut", cx),
            Paste => self.action("paste", cx),
            Refresh => self.action("refresh", cx),
            NewFolder | NewFolderAlt => self.action("new_folder", cx),
            Preview => self.action("toggle_preview", cx),
            PathInput => self.action("path_input", cx),
            CopyOther => self.action("copy_other", cx),
            MoveOther => self.action("move_other", cx),
            Back => self.nav(a, netjobs::Nav::Back),
            Forward => self.nav(a, netjobs::Nav::Fwd),
            Up => self.nav(a, netjobs::Nav::Up),
            Properties => self.action("properties", cx),
            Filter => self.action("filter", cx),
            SelectPattern => self.action("select_pattern", cx),
            InvertSelection => self.action("invert_selection", cx),
            SelectNone => self.action("select_none", cx),
            Panels1 => self.set_panel_count(1),
            Panels2 => self.set_panel_count(2),
            Panels3 => self.set_panel_count(3),
            Panels4 => self.set_panel_count(4),
            ZoomIn => {
                self.zoom_preview(1);
            }
            ZoomOut => {
                self.zoom_preview(-1);
            }
            ZoomReset => self.reset_preview_view(),
            CommandPalette => self.open_command_palette(),
            BasketAdd => self.basket_add_selected(),
            BasketOpen => self.basket_open = !self.basket_open,
        }
    }

    /// 방향키 등으로 커서를 옮긴다. `range`(Shift)는 시작점부터 고르고, `keep`(Ctrl)은 고른 것을 그대로 둔다.
    fn move_cursor(&mut self, key: &str, range: bool, keep: bool) {
        let grid = self.settings.is_grid();
        let p = &mut self.panels[self.active];
        if p.entries.is_empty() {
            return;
        }
        let grid = grid && !p.is_mypc();
        let last = p.entries.len() - 1;
        let cur = p.cursor.unwrap_or(0).min(last);
        let mut next = match key {
            "up" if grid => p.grid_neighbor(cur, false).unwrap_or(cur.saturating_sub(1)),
            "down" if grid => p.grid_neighbor(cur, true).unwrap_or((cur + 1).min(last)),
            "left" if grid => cur.saturating_sub(1),
            "right" if grid => (cur + 1).min(last),
            "left" | "right" => return,
            "up" => cur.saturating_sub(1),
            "down" => (cur + 1).min(last),
            "home" => 0,
            "end" => last,
            "pageup" => cur.saturating_sub(20),
            _ => (cur + 20).min(last),
        };
        if p.entries.get(next).is_some_and(|e| e.group_header) {
            let forward = matches!(key, "down" | "right" | "end" | "pagedown");
            if forward {
                while next < last && p.entries[next].group_header {
                    next += 1;
                }
            } else {
                while next > 0 && p.entries[next].group_header {
                    next -= 1;
                }
            }
            if p.entries.get(next).is_some_and(|e| e.group_header) {
                return;
            }
        }
        if range {
            let anchor = p.anchor.unwrap_or(cur).min(last);
            let span = anchor.min(next)..=anchor.max(next);
            if !keep {
                p.selected.clear();
            }
            p.selected.extend(span.filter(|&i| !p.entries.get(i).is_some_and(|e| e.group_header)));
        } else if !keep {
            p.selected.clear();
            p.selected.insert(next);
            p.anchor = Some(next);
        }
        p.cursor = Some(next);
        p.reveal(next);
        self.preview_page = 0;
        self.reset_preview_view();
    }

    /// 메뉴 키·Shift+F10: 커서가 있는 줄 옆에 바로 가기 메뉴를 연다.
    fn keyboard_menu(&mut self) {
        let grid = self.settings.is_grid();
        let idx = self.active;
        let p = &mut self.panels[idx];
        let grid = grid && !p.is_mypc();
        if let Some(i) = p.cursor {
            if !p.selected.contains(&i) {
                p.selected.clear();
                p.selected.insert(i);
            }
        }
        let child = p.cursor.map(|i| i + p.parent_offset());
        let at = if grid {
            let base = p.scroll.0.borrow().base_handle.clone();
            let area = base.bounds();
            let (tile_w, tile_h) = p.grid_tile;
            let cols = p.grid_cols.max(1);
            child
                .map(|c| {
                    point(
                        area.origin.x + px((c % cols) as f32 * tile_w + 20.),
                        (area.top() + base.offset().y + px((c / cols) as f32 * tile_h + 20.)).clamp(area.top(), area.bottom()),
                    )
                })
                .unwrap_or_else(|| point(area.origin.x + px(20.), area.origin.y + px(20.)))
        } else {
            let base = p.scroll.0.borrow().base_handle.clone();
            let area = base.bounds();
            let row = child.map_or(0, |c| c + 1) as f32;
            point(area.origin.x + px(60.), (area.top() + base.offset().y + px(row * ROW_H)).clamp(area.top(), area.bottom()))
        };
        self.open_menu = None;
        self.open_submenu = None;
        self.context_blank = child.is_none();
        self.context_menu = Some((f32::from(at.x), f32::from(at.y)));
    }
}

/// 한글 IME 조합 입력: EntityInputHandler로 조합 중/완성 문자를 받는다.
impl EntityInputHandler for App {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text: Vec<u16> = self.input.text.encode_utf16().collect();
        let start = range_utf16.start.min(text.len());
        let end = range_utf16.end.min(text.len()).max(start);
        *actual_range = Some(start..end);
        Some(String::from_utf16_lossy(&text[start..end]))
    }
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.input.cursor..self.input.cursor, reversed: false })
    }
    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.input.marked.clone()
    }
    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.input.marked = None;
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.input_mode != InputMode::None {
            self.input.replace(range, text);
            self.input_changed();
            cx.notify();
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.input_mode != InputMode::None {
            self.input.mark(range, new_text);
            self.input_changed();
            cx.notify();
        }
    }
    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        None
    }
    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

/// 오른쪽 미리보기의 폭.
const PREVIEW_WIDTH: f32 = 340.;
/// 파일 이름 칸에 남겨 둘 최소 폭.
const NAME_WIDTH: f32 = 90.;
/// 칸 사이 간격 (`gap_2`).
const COLUMN_GAP: f32 = 8.;
/// 목록 한 줄의 높이.
const ROW_H: f32 = 28.;
/// 메뉴 막대 높이.
const MENU_H: f32 = 30.;

/// 빈 곳 끌기가 진행 중인지. 줄에서 시작한 끌기(파일 끌어내기)와 구별하는 데 쓴다.
static BAND_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 빈 곳에서 끌어 여러 줄을 고르는 네모.
#[derive(Clone)]
struct Band {
    panel: usize,
    /// 시작한 곳: x는 창 좌표, y는 목록 안쪽 좌표.
    start: Point<Pixels>,
    /// 지금 마우스 자리 (창 좌표).
    cur: Point<Pixels>,
    /// Ctrl을 누르고 시작했을 때 먼저 골라 둔 줄.
    base: HashSet<usize>,
    /// 줄 위에서 시작했으면 그 줄. 움직이지 않고 떼면 그 줄을 누른 것으로 친다.
    row: Option<usize>,
    moved: bool,
    /// 누른 자리(창 좌표).
    origin: Point<Pixels>,
    mods: Modifiers,
}

/// 이름 옆에 붙는 칸.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Columns {
    date: bool,
    kind: bool,
    size: bool,
    created: bool,
    link: bool,
    attrs: bool,
    tags: bool,
}

/// 열 너비. 이름까지 여덟 칸이고 패널마다 따로 저장한다.
/// 순서: 이름, 수정한 날짜, 유형, 크기, 만든 날짜, 링크 대상, 속성, 태그.
#[derive(Clone, Copy)]
struct Widths {
    name: f32,
    date: f32,
    kind: f32,
    size: f32,
    created: f32,
    link: f32,
    attrs: f32,
    tags: f32,
}

impl Widths {
    fn of(w: [u32; 8]) -> Self {
        let mut v = w;
        for i in 0..8 {
            v[i] = v[i].clamp(settings::MIN_COL_WIDTHS[i], settings::MAX_COL_WIDTHS[i]);
        }
        Widths {
            name: v[0] as f32,
            date: v[1] as f32,
            kind: v[2] as f32,
            size: v[3] as f32,
            created: v[4] as f32,
            link: v[5] as f32,
            attrs: v[6] as f32,
            tags: v[7] as f32,
        }
    }

    fn others(self, shown: Columns) -> f32 {
        [
            (shown.date, self.date),
            (shown.kind, self.kind),
            (shown.size, self.size),
            (shown.created, self.created),
            (shown.link, self.link),
            (shown.attrs, self.attrs),
            (shown.tags, self.tags),
        ]
        .iter()
        .filter(|c| c.0)
        .map(|c| c.1 + COLUMN_GAP)
        .sum()
    }
}

/// 경계를 끈 뒤의 칸 너비. 오른쪽으로 끌면 그 칸이 넓어지고 왼쪽으로 끌면 좁아진다.
/// 열 번호는 이름 0부터 태그 7까지다.
fn dragged_width(column: usize, start_width: f32, from_x: f32, x: f32) -> u32 {
    let column = column.min(7);
    let min = settings::MIN_COL_WIDTHS[column] as f32;
    let max = settings::MAX_COL_WIDTHS[column] as f32;
    (start_width + x - from_x).round().clamp(min, max) as u32
}

/// 패널이 저장된 이름 너비보다 좁을 때 실제로 그릴 이름 너비.
fn effective_name_width(panel_width: f32, widths: Widths, shown: Columns) -> f32 {
    widths.name.min((panel_width - 34. - widths.others(shown)).max(NAME_WIDTH))
}

/// 설정에서 켠 칸 가운데 이 패널 폭에 들어가는 것.
/// 좁으면 링크 대상, 속성, 태그, 유형, 만든 날짜, 수정한 날짜, 크기 순서로 감춘다.
fn columns(panel_width: f32, wanted: Columns, widths: Widths) -> Columns {
    let mut room = panel_width - 34. - widths.name.max(NAME_WIDTH);
    let mut fits = |wanted: bool, width: f32| {
        let fits = wanted && room >= width + COLUMN_GAP;
        if fits {
            room -= width + COLUMN_GAP;
        }
        fits
    };
    // 자리를 먼저 잡는 순서가 남는 우선순위다.
    let size = fits(wanted.size, widths.size);
    let date = fits(wanted.date, widths.date);
    let created = fits(wanted.created, widths.created);
    let kind = fits(wanted.kind, widths.kind);
    let tags = fits(wanted.tags, widths.tags);
    let attrs = fits(wanted.attrs, widths.attrs);
    let link = fits(wanted.link, widths.link);
    Columns { date, kind, size, created, link, attrs, tags }
}

/// 단축키를 따로 보여 주는 항목은 라벨 뒤 `(Ctrl+…)` 표기를 뗀다.
/// `(다시 접속 유지)`처럼 단축키가 아닌 괄호는 그대로 둔다.
fn strip_shortcut_suffix<'a>(label: &'a str, id: &str) -> &'a str {
    if App::menu_action(id).is_some() || matches!(id, "open" | "switch_panel") {
        if let Some(at) = label.rfind(" (") {
            if label.ends_with(')') {
                return &label[..at];
            }
        }
    }
    label
}

impl App {
    /// 메뉴 항목 id에 대응하는 바꿀 수 있는 단축키. 표기는 라벨에 박지 않고
    /// 여기서 keymap 현재 값을 가져온다 (새 폴더가 Ctrl+N으로 적혀 있던 문제).
    fn menu_action(id: &str) -> Option<keymap::Action> {
        use keymap::Action::*;
        Some(match id {
            "find_here" => QuickSearch,
            "search_window" => FindWindow,
            "settings" => Settings,
            "new_tab" => NewTab,
            "close_tab" => CloseTab,
            "select_all" => SelectAll,
            "rename" => Rename,
            "batch_rename" => BatchRename,
            "delete" => Delete,
            "delete_permanent" => DeletePermanent,
            "undo" => Undo,
            "redo" => Redo,
            "copy" => Copy,
            "cut" => Cut,
            "paste" => Paste,
            "refresh" => Refresh,
            "new_folder" => NewFolder,
            "toggle_preview" => Preview,
            "copy_other" => CopyOther,
            "move_other" => MoveOther,
            "edit" => Edit,
            "next_tab" => NextTab,
            "command_palette" => CommandPalette,
            "basket_add" => BasketAdd,
            "basket_open" => BasketOpen,
            "prev_tab" => PrevTab,
            "reopen_tab" => ReopenTab,
            "path_input" => PathInput,
            "go_back" => Back,
            "go_forward" => Forward,
            "go_up" => Up,
            "properties" => Properties,
            "filter" => Filter,
            "select_pattern" => SelectPattern,
            "invert_selection" => InvertSelection,
            "select_none" => SelectNone,
            "panels_1" => Panels1,
            "panels_2" => Panels2,
            "panels_3" => Panels3,
            "panels_4" => Panels4,
            _ => return None,
        })
    }

    /// 메뉴·단추 도움말에 보일 단축키 글자. 없으면 빈 문자열.
    /// Enter·Tab처럼 keymap에 없는 고정 키도 여기서 함께 준다.
    pub(crate) fn menu_shortcut(&self, id: &str) -> String {
        match id {
            "open" => "Enter".into(),
            "switch_panel" => "Tab".into(),
            _ => Self::menu_action(id).map(|action| self.keymap.label(action)).unwrap_or_default(),
        }
    }

    /// 토글·현재 값 항목이면 켜짐 여부, 아니면 `None`.
    /// 체크 자리(✓)와 굵은 글씨로 지금 값을 보여 주는 데 쓴다.
    pub(crate) fn menu_checked(&self, id: &str) -> Option<bool> {
        let panel = &self.panels[self.active];
        Some(match id {
            "toggle_hidden" => self.settings.show_hidden,
            "toggle_ext" => self.settings.show_ext,
            "toggle_index" => self.settings.index_on,
            "toggle_parallel" => self.settings.parallel,
            "toggle_scan_cache" => self.settings.scan_cache,
            "toggle_sync" => self.settings.sync_nav,
            "toggle_folder_size" => self.settings.folder_size,
            "toggle_preview" => self.settings.preview,
            "compare_preview" => self.settings.compare_preview,
            "tools" => self.tools_open,
            "settings" => self.show_settings,
            "flat_toggle" => panel.is_flat(),
            "flat_group:" => panel.flat_group.is_empty(),
            "flat_group:date" => panel.flat_group == "date",
            "flat_group:kind" => panel.flat_group == "kind",
            "flat_group:size" => panel.flat_group == "size",
            "theme_dark" => self.settings.theme == "dark",
            "theme_light" => self.settings.theme == "light",
            _ => {
                if let Some(view) = id.strip_prefix("view_") {
                    self.settings.view == view
                } else if let Some(sort) = id.strip_prefix("sort_") {
                    panel.effective_sort(&self.settings.sort).trim_end_matches("_desc") == sort
                } else if let Some(n) = id.strip_prefix("panels_").and_then(|v| v.parse::<usize>().ok()) {
                    self.panels.len() == n
                } else {
                    return None;
                }
            }
        })
    }

    /// 지금 이 동작을 할 수 없으면 그 사유(한국어 문구 열쇠), 할 수 있으면 `None`.
    /// 메뉴와 검색 줄 명령 단추가 같은 판정을 써서 흐림·도움말이 어긋나지 않는다.
    pub(crate) fn command_reason(&self, id: &str) -> Option<&'static str> {
        let panel = &self.panels[self.active];
        let in_archive = panel.archive_inner().is_some();
        let special_place = panel.is_mypc() || network::is_server_path(panel.path());
        let has_cursor = panel.cursor.and_then(|i| panel.entries.get(i)).is_some();
        let has_selection = !panel.selected_names().is_empty();
        let has_paths = !panel.selected_paths().is_empty();
        match id {
            "open" | "properties" | "open_with" | "shell_menu" | "fav_add" | "reveal" | "copy_path" => {
                (!has_cursor && !special_place).then_some("파일을 먼저 선택하세요")
            }
            "tag_edit" => {
                if in_archive {
                    Some("압축 파일 안 항목에는 라벨·태그를 붙일 수 없습니다")
                } else if special_place || (!has_paths && !self.search_open) {
                    Some("라벨·태그를 붙일 파일이나 폴더를 먼저 고르세요")
                } else {
                    None
                }
            }
            "flat_toggle" => {
                if special_place || in_archive {
                    Some("하위 폴더 한 목록 보기는 실제 폴더에서만 쓸 수 있습니다")
                } else {
                    None
                }
            }
            "edit" => {
                if in_archive {
                    Some("압축 파일 안의 파일은 풀어서 편집하세요")
                } else if !has_selection || special_place {
                    Some("편집할 파일을 고르세요")
                } else {
                    None
                }
            }
            "copy" | "cut" => {
                if in_archive && id == "cut" {
                    Some("압축 안 항목은 반대 패널로 복사하거나 압축 풀기로 꺼내세요")
                } else if special_place {
                    Some("이 위치에서는 이 작업을 할 수 없습니다")
                } else if if in_archive { !has_selection } else { !has_paths } {
                    Some("파일을 먼저 선택하세요")
                } else {
                    None
                }
            }
            "paste" => {
                if special_place {
                    Some("이 위치에서는 이 작업을 할 수 없습니다")
                } else if self.clipboard.is_empty() && !clipboard::has_files() {
                    Some("붙여넣을 것이 없습니다")
                } else {
                    None
                }
            }
            "rename" | "batch_rename" => {
                if special_place {
                    Some("이 위치에서는 이 작업을 할 수 없습니다")
                } else if !has_cursor {
                    Some("이름을 바꿀 파일을 선택하세요")
                } else {
                    None
                }
            }
            "delete" | "delete_permanent" => {
                if special_place {
                    Some("이 위치에서는 이 작업을 할 수 없습니다")
                } else if !has_selection {
                    Some("파일을 먼저 선택하세요")
                } else {
                    None
                }
            }
            "undo" => (!self.undo.has_entries()).then_some("되돌릴 것이 없습니다"),
            "redo" => (!self.undo.has_redo()).then_some("다시 실행할 것이 없습니다"),
            "zip_create" | "archive_create_7z" | "archive_create_tar" | "zip_create_named" => {
                if in_archive {
                    Some("압축 안에서는 다시 압축할 수 없습니다. 풀어서 압축하세요")
                } else if !has_paths {
                    Some("압축할 파일을 선택하세요")
                } else {
                    None
                }
            }
            "zip_extract" | "zip_extract_folder" | "zip_extract_pick" => {
                let has_archive = in_archive || panel.selected_paths().iter().any(|p| archive::is_archive(p));
                (!has_archive).then_some("압축 파일을 선택하세요")
            }
            "zip_add" => {
                let has_zip = panel.selected_paths().iter().any(|p| archive::is_zip(p));
                (!has_zip || in_archive).then_some("압축 파일을 선택하세요")
            }
            "copy_other" | "move_other" | "compare_folders" => {
                if self.panels.len() < 2 {
                    Some("패널이 하나뿐입니다")
                } else if !has_selection {
                    Some("파일을 먼저 선택하세요")
                } else {
                    None
                }
            }
            "close_tab" => (panel.tabs.len() <= 1).then_some("마지막 탭은 닫을 수 없습니다"),
            "next_tab" | "prev_tab" => (panel.tabs.len() <= 1).then_some("탭이 하나뿐입니다"),
            "reopen_tab" => self.closed_tabs.is_empty().then_some("다시 열 탭이 없습니다"),
            "go_back" => panel.tabs[panel.tab].back.is_empty().then_some("뒤로 갈 곳이 없습니다"),
            "go_forward" => panel.tabs[panel.tab].fwd.is_empty().then_some("앞으로 갈 곳이 없습니다"),
            "go_up" => (panel.up_target().is_none() && panel.archive_inner().is_none()).then_some("더 위로 갈 곳이 없습니다"),
            "filter" => special_place.then_some("이 위치에서는 이 작업을 할 수 없습니다"),
            "filter_clear" => panel.filter.is_empty().then_some("걸린 필터가 없습니다"),
            "select_pattern" | "invert_selection" => panel.entries.is_empty().then_some("이 폴더는 비어 있습니다"),
            "select_none" => panel.selected.is_empty().then_some("고른 것이 없습니다"),
            "go_fav_none" => Some("아직 즐겨찾기가 없습니다"),
            "go_recent_none" => Some("최근 폴더가 없습니다"),
            "switch_panel" => (self.panels.len() < 2).then_some("패널이 하나뿐입니다"),
            "new_folder" | "new_text" | "terminal" => {
                (special_place || (id == "terminal" && in_archive)).then_some("이 위치에서는 이 작업을 할 수 없습니다")
            }
            "select_all" => panel.entries.is_empty().then_some("이 폴더는 비어 있습니다"),
            _ if id.starts_with("shell_verb_") => (!has_paths).then_some("파일을 먼저 선택하세요"),
            _ => None,
        }
    }

    /// 이동 메뉴 `go_fav:N`·`go_recent:N` 칸이 가리키는 경로.
    fn go_menu_path(&self, id: &str) -> Option<PathBuf> {
        let (list, n) = id.split_once(':')?;
        let n = n.parse::<usize>().ok()?;
        match list {
            "go_fav" => self.settings.sorted_favorites().get(n).cloned(),
            "go_recent" => self.settings.recent_dirs.get(n).cloned(),
            _ => None,
        }
    }

    /// 하위 메뉴에서 감출 칸: 목록보다 많은 즐겨찾기·최근 폴더 칸, 목록이 있을 때의 "없음" 칸.
    pub(crate) fn menu_hidden(&self, id: &str) -> bool {
        match id {
            "go_fav_none" => !self.settings.favorites.is_empty(),
            "go_recent_none" => !self.settings.recent_dirs.is_empty(),
            _ if id.starts_with("go_fav:") || id.starts_with("go_recent:") => self.go_menu_path(id).is_none(),
            _ => false,
        }
    }

    /// 라벨 뒤 단축키 표기를 떼고 번역한다. 단축키는 따로 칸에 보여 준다.
    fn menu_base_label(&self, label: &str, id: &str) -> String {
        lang::tx_owned(strip_shortcut_suffix(label, id))
    }

    /// 설정 미리보기처럼 한 줄로 보여 줄 때의 라벨 + 현재 단축키.
    pub(crate) fn menu_label_with_shortcut(&self, label: &str, id: &str) -> String {
        let base = self.menu_label(label, id);
        let shortcut = self.menu_shortcut(id);
        if shortcut.is_empty() {
            base
        } else {
            format!("{base} ({shortcut})")
        }
    }

    /// 메뉴에 보일 글. 압축 항목은 만들 파일 이름을 넣어 보인다.
    fn menu_label(&self, label: &str, id: &str) -> String {
        let panel = &self.panels[self.active];
        if id == "zip_create" && !panel.selected_paths().is_empty() {
            let name = panel.zip_default_name();
            return tf!("{name}.zip으로 압축하기"; name);
        }
        if id == "zip_add" {
            // zip을 골랐으면 그 zip이 넣을 곳이다. 같이 고른 것이 있으면 바로 넣고,
            // zip만 골랐으면 넣을 파일을 고르는 창을 연다.
            let selected = panel.selected_paths();
            let zips = selected.iter().filter(|p| archive::is_zip(p)).count();
            if zips == 1 {
                return if selected.len() > 1 {
                    tx("선택한 파일을 이 zip에 넣기").to_string()
                } else {
                    tx("이 zip에 파일 넣기…").to_string()
                };
            }
        }
        // 이동 메뉴의 즐겨찾기·최근 폴더 칸은 실제 경로를 보인다.
        if let Some(path) = self.go_menu_path(id) {
            return path.display().to_string();
        }
        // 사용자가 지은 그룹·명령 이름은 번역하지 않는다.
        if id.starts_with(context_groups::GROUP_ID_PREFIX) || id.starts_with("user_cmd:") {
            return label.to_string();
        }
        self.menu_base_label(label, id)
    }

    /// 설정에서 입력한 그룹 이름을 적용한다. 새 그룹이면 목록 끝에 만들고,
    /// 이름 변경이면 그 자리 그룹의 이름만 바꾼다.
    fn confirm_context_group_name(&mut self, text: &str) {
        let n = self.settings.context_profile;
        if !(1..=3).contains(&n) {
            return;
        }
        let edit = self.context_group_edit.take();
        let list = &mut self.settings.context_custom[n - 1];
        let done = match edit {
            Some(Some(at)) => context_groups::rename_group(list, at, text),
            _ => context_groups::add_group(list, text),
        };
        if done {
            // 새 그룹은 바로 항목을 넣을 수 있게 추가 대상으로 잡는다.
            if matches!(edit, Some(None) | None) {
                self.context_group_target = context_groups::group_starts(&self.settings.context_custom[n - 1]).last().copied();
            }
            self.save_settings();
        } else {
            self.status = tx("그룹 이름을 입력하세요").into();
        }
    }

    fn context_items(&self) -> Vec<(String, String)> {
        let panel = &self.panels[self.active];
        let selected = panel.selected_paths();
        let in_archive = panel.archive_inner().is_some();
        let has_archive = in_archive || selected.iter().any(|p| archive::is_archive(p));
        // "기존 zip에 넣기"는 넣을 곳인 zip을 골랐을 때만 보인다.
        // 일반 파일만 골랐을 때는 파일 메뉴의 압축 하위 메뉴에서 고른다.
        let has_zip = selected.iter().any(|p| archive::is_zip(p));
        // 먼 곳의 항목에 is_dir를 물으면 메뉴가 멈출 수 있어 목록 정보로 판단한다.
        let has_file = panel.selected.iter().any(|&i| panel.entries.get(i).is_some_and(|e| !e.is_dir))
            || (panel.selected.is_empty() && panel.cursor.and_then(|i| panel.entries.get(i)).is_some_and(|e| !e.is_dir));
        self.context_entries(has_file, has_archive, has_zip, in_archive)
    }
}

impl App {
    /// 가운데에 뜨는 검색 오버레이: 칸, 범위·종류 칩, 결과 목록, 오른쪽 미리보기.
    /// 뒤 화면을 밀지 않고 덮는다. 위·아래로 고르고 Enter로 이동, Esc로 닫는다.
    /// 검색 오버레이의 결과 줄들 (보이는 범위만).
    fn hit_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        const W_SIZE: f32 = 78.;
        const W_DATE: f32 = 132.;
        let t = self.theme.clone();
        range
            .filter_map(|i| {
                let hit = self.search_hits.get(i)?.clone();
                let name = hit.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = if hit.snippet.is_empty() {
                    hit.path.parent().map(|p| p.display().to_string()).unwrap_or_default()
                } else {
                    hit.snippet.clone()
                };
                let selected = self.search_sel == Some(i);
                let video = if !hit.is_dir && media_preview::kind_of(&hit.path) == Some(media_preview::MediaKind::Video) {
                    self.video_thumb(&hit.path.clone(), hit.secs, hit.size, cx)
                } else {
                    None
                };
                let sub = if selected { t.selected_text } else { t.muted };
                let record = classify::lookup(&hit.path);
                let label = record.as_ref().map_or(0, |r| r.label);
                let tags = record.map_or_else(String::new, |r| r.tags.join(", "));
                let size = if hit.is_dir || hit.size == 0 && hit.secs == 0 { String::new() } else { fmt_size(hit.size) };
                let date = fmt_date(hit.secs);
                Some(
                    div()
                        .id(("hit", i))
                        .h(px(44.))
                        .px_3()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .cursor_pointer()
                        .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                        .hover(|s| s.bg(if selected { t.selected_bg } else { t.hover_bg }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                if event.click_count >= 2 {
                                    this.go_to_hit(i);
                                    this.cancel_input();
                                } else {
                                    this.select_hit(i, cx);
                                }
                                cx.notify();
                            }),
                        )
                        .child(match video {
                            Some((path, duration)) => div()
                                .relative()
                                .flex_none()
                                .w(px(58.))
                                .h(px(36.))
                                .overflow_hidden()
                                .rounded(px(5.))
                                .child(img(path).w(px(58.)).h(px(36.)))
                                .child(
                                    div()
                                        .absolute()
                                        .right(px(2.))
                                        .bottom(px(2.))
                                        .px_1()
                                        .rounded(px(3.))
                                        .bg(rgba(0x000000bb))
                                        .text_color(rgb(0xffffff))
                                        .text_size(px(10.5))
                                        .child(media_preview::format_time(duration)),
                                )
                                .into_any_element(),
                            None => div().flex_none().w(px(18.)).child(ui_panel::icon(winicons::Kind::of_path(&hit.path, hit.is_dir), 16.)).into_any_element(),
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(px(20.))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.))
                                        .overflow_hidden()
                                        .when(label != 0, |d| {
                                            d.child(div().flex_none().w(px(9.)).h(px(9.)).rounded(px(4.5)).bg(rgb(classify::LABEL_COLORS[label.min(6) as usize])))
                                        })
                                        .child(div().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
                                        .when(!tags.is_empty(), |d| {
                                            d.child(div().flex_none().text_size(px(12.)).text_color(sub).child(tags.clone()))
                                        }),
                                )
                                .child(div().h(px(16.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.5)).text_color(sub).child(folder)),
                        )
                        .child(div().flex_none().w(px(W_SIZE)).text_right().text_size(px(12.5)).text_color(sub).child(size))
                        .child(div().flex_none().w(px(W_DATE)).text_size(px(12.5)).text_color(sub).child(date))
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn search_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.search_open {
            return None;
        }
        let t = self.theme.clone();
        let size = window.viewport_size();
        let width = (f32::from(size.width) - 40.).clamp(460., 1000.);
        let height = (f32::from(size.height) - 90.).clamp(300., 660.);

        let chip = |id: (&'static str, usize), label: String, on: bool| {
            div()
                .id(id)
                .px_2()
                .py(px(2.))
                .rounded(px(12.))
                .cursor_pointer()
                .border_1()
                .border_color(t.border)
                .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text).border_color(t.selected_bg))
                .when(!on, |d| d.hover(|s| s.bg(t.hover_bg)))
                .child(label)
        };
        let scope_chips = [(false, tx("이 폴더")), (true, tx("전체"))].map(|(all, label)| {
            chip(("sscope", usize::from(all)), label.to_string(), self.search_all == all).on_click(cx.listener(move |this, _, _, cx| {
                this.search_all = all;
                this.run_search(cx);
                cx.notify();
            }))
        });
        let kind_chips: Vec<_> = kinds::ALL
            .iter()
            .enumerate()
            .map(|(n, kind)| {
                let bit = kind.bit();
                chip(("skind", n), tx(kind.label()).to_string(), self.search_kinds & bit != 0).on_click(cx.listener(move |this, _, _, cx| {
                    this.search_kinds ^= bit;
                    this.run_search(cx);
                    cx.notify();
                }))
            })
            .collect();

        let preset_chips: Vec<AnyElement> = [
            ("recent_video", "최근 7일 영상"),
            ("large", "100MB 넘는 파일"),
            ("content", "문서 내용 검색"),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, (preset, label))| {
            chip(("spreset", n), tx(label).to_string(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.action(&format!("saved_search_preset:{preset}"), cx);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
        let saved_chips: Vec<AnyElement> = self
            .settings
            .saved_searches
            .iter()
            .enumerate()
            .take(24)
            .map(|(i, saved)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.))
                    .child(chip(("ssaved", i), saved.name.clone(), false).on_click(cx.listener(move |this, _, _, cx| {
                        this.action(&format!("saved_search_open:{i}"), cx);
                        cx.notify();
                    })))
                    .child(
                        div()
                            .id(("ssaved-del", i))
                            .px_1()
                            .rounded(px(8.))
                            .cursor_pointer()
                            .text_color(t.muted)
                            .hover(|s| s.bg(t.hover_bg).text_color(t.danger))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&format!("saved_search_delete:{i}"), cx);
                                cx.notify();
                            }))
                            .child("✕"),
                    )
                    .into_any_element()
            })
            .collect();

        // 열 너비: 이름은 늘어나고 나머지는 고정이다. 머리와 줄이 같은 값을 써서 어긋나지 않는다.
        const W_SIZE: f32 = 78.;
        const W_DATE: f32 = 132.;
        // 보이는 줄만 만든다 (결과가 500개여도 마찬가지다).
        let hit_count = self.search_hits.len().min(500);
        let rows = uniform_list("searchresults", hit_count, cx.processor(|this: &mut App, range: Range<usize>, _, cx| this.hit_rows(range, cx)))
            .track_scroll(&self.hit_scroll)
            .flex_1()
            .min_h(px(0.));
        let head = |col: u8, label: &'static str, w: Option<f32>, right: bool| {
            let arrow = if self.hit_sort.0 == col { if self.hit_sort.1 { " ▲" } else { " ▼" } } else { "" };
            let d = div()
                .id(("hhead", col as usize))
                .flex_none()
                .cursor_pointer()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_size(px(12.5))
                .text_color(if self.hit_sort.0 == col { t.text } else { t.muted })
                .hover(|s| s.text_color(t.text))
                .on_click(cx.listener(move |this, _, _, cx| this.set_hit_sort(col, cx)))
                .when(right, |d| d.text_right())
                .child(format!("{}{arrow}", tx(label)));
            match w {
                Some(w) => d.w(px(w)),
                None => d.flex_1().min_w(px(0.)),
            }
        };
        let table_head = div()
            .flex_none()
            .h(px(28.))
            .px_3()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .bg(t.header_bg)
            .border_b_1()
            .border_color(t.border)
            .child(div().flex_none().w(px(18.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(head(0, "이름", None, false).flex_none())
                    .child(head(3, "폴더", None, false)),
            )
            .child(head(1, "크기", Some(W_SIZE), true))
            .child(head(2, "수정한 날짜", Some(W_DATE), false));

        let status = if self.search_content && self.input.text.trim().is_empty() {
            tx("문서 내용에서 찾을 낱말을 입력하세요").to_string()
        } else if self.search_all && self.indexing.len() == 0 && !query::Query::new(&self.input.text).has_classify() {
            tx("색인이 꺼져 있거나 비어 있어 전체 검색을 쓸 수 없습니다. 설정 → 검색에서 색인을 켜세요").to_string()
        } else if self.input.text.trim().is_empty() && self.search_kinds == 0 {
            tx("찾을 이름을 입력하거나 종류를 고르세요").to_string()
        } else if self.search_busy && self.search_stopped {
            tx("검색을 멈추는 중…").to_string()
        } else if self.search_busy {
            match self.search_progress.as_ref().map(|p| p.snapshot()) {
                Some((done, total)) if total > 0 => {
                    format!(
                        "{}{}",
                        tf!("문서 내용 찾는 중… {} / {}개 파일", crate::format::fmt_count(done as u64), crate::format::fmt_count(total as u64)),
                        search::capped_note(self.search_progress.as_deref())
                    )
                }
                Some(_) => tx("문서 내용 후보 모으는 중…").to_string(),
                None => tx("찾는 중…").to_string(),
            }
        } else if self.search_stopped {
            tf!("검색을 멈췄습니다 · 그때까지 {}개", self.search_hits.len())
        } else if self.search_hits.is_empty() {
            format!("{}{}", tx("결과 없음"), search::capped_note(self.search_progress.as_deref()))
        } else if self.search_hits.len() >= if self.search_all { 300 } else { 500 } {
            tf!("{}개까지만 표시합니다 · 검색어를 좁혀 보세요", self.search_hits.len())
        } else {
            format!("{}{}", tf!("{}개", self.search_hits.len()), search::capped_note(self.search_progress.as_deref()))
        };

        let sel_hit = self.search_sel.and_then(|i| self.search_hits.get(i)).cloned();
        let pane: AnyElement = {
            let media_settings = media_ui::MediaSettings::from(&self.settings);
            let body: AnyElement = if sel_hit
                .as_ref()
                .is_some_and(|hit| !hit.is_dir && media_preview::kind_of(&hit.path).is_some())
            {
                media_ui::element(
                    &mut self.search_media_player,
                    &t,
                    media_settings,
                    "search-media",
                    326.,
                    window,
                    cx,
                    |this: &mut App| &mut this.search_media_player,
                    |this: &mut App, change, _, _| this.apply_media_change(change),
                )
            } else {
                match (sel_hit.as_ref(), &self.hit_preview) {
                    (None, _) => div().text_color(t.muted).child(tx("결과를 고르면 여기에 미리보기가 보입니다")).into_any_element(),
                    (Some(h), None) if h.is_dir => div().text_color(t.muted).child(tx("폴더입니다")).into_any_element(),
                    (Some(_), None) => div().text_color(t.muted).child(tx("읽는 중…")).into_any_element(),
                    (_, Some((_, preview::Preview::Image(path)))) => img(path.clone()).max_w(px(330.)).max_h(px(420.)).into_any_element(),
                    (_, Some((_, preview::Preview::Pdf(png, _, _)))) => img(png.clone()).max_w(px(330.)).max_h(px(420.)).into_any_element(),
                    (_, Some((_, preview::Preview::Doc(blocks)))) => docpane::cached_doc(&mut self.hit_doc_pane, blocks, &t, "hitpreviewdoc", cx),
                    (_, Some((_, preview::Preview::Media(_, _)))) => div().text_color(t.muted).child(tx("읽는 중…")).into_any_element(),
                    (_, Some((_, preview::Preview::Text(text)))) => div().id("hitpreviewtext").size_full().overflow_y_scroll().text_sm().child(text.clone()).into_any_element(),
                    (_, Some((_, preview::Preview::None(msg)))) => div().text_color(t.muted).child(msg.clone()).into_any_element(),
                }
            };
            let info = sel_hit.as_ref().map(|h| {
                let name = h.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                div().flex_none().pb_1().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name)
            });
            div()
                .w(px(350.))
                .flex_none()
                .h_full()
                .p_2()
                .flex()
                .flex_col()
                .overflow_hidden()
                .border_l_1()
                .border_color(t.border)
                .children(info)
                .child(div().flex_1().min_h(px(0.)).overflow_hidden().child(body))
                .into_any_element()
        };

        let action = |id: &'static str, label: &'static str| ui_panel::small_button(&t, id).child(tx(label));
        let panel = div()
            .id("searchpanel")
            .occlude()
            // 안을 눌러도 바깥 누름(닫기)으로 번지지 않게 한다.
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .gap(px(6.))
            .p_3()
            .rounded(px(12.))
            .bg(t.menu_bg)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(div().flex().flex_row().gap_1().children(scope_chips))
                    .child(div().flex_1())
                    .when(self.search_busy && !self.search_stopped, |d| {
                        d.child(action("search_stop", "검색 멈추기 (Esc)").on_click(cx.listener(|this, _, _, cx| {
                            this.stop_search();
                            cx.notify();
                        })))
                    })
                    .child(action("search_basket", "바구니에 담기 (Ctrl+B)").on_click(cx.listener(|this, _, _, cx| {
                        this.basket_add_selected();
                        cx.notify();
                    })))
                    .child(action("search_big", "큰 창으로 열기").on_click(cx.listener(|this, _, _, cx| {
                        this.open_search_window(cx);
                        this.close_search();
                        cx.notify();
                    })))
                    .child(action("search_close", "닫기").on_click(cx.listener(|this, _, _, cx| {
                        this.close_search();
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .w_full()
                    .h(px(34.))
                    .px_3()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(8.))
                    .bg(t.input_bg)
                    .border_1()
                    .border_color(t.selected_bg)
                    .child(input_line(&self.input, &t)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .flex_wrap()
                    .child(div().text_color(t.muted).pr_1().child(tx("종류")))
                    .children(kind_chips)
                    .child(chip(("scontent", 0), tx("문서 내용").to_string(), self.search_content).on_click(cx.listener(|this, _, _, cx| {
                        this.search_content = !this.search_content;
                        if !this.search_content {
                            // 내용 검색을 끄면 후보·문서 글이 잡았던 메모리를 돌려준다.
                            crate::memtrim::trim("content-chip-off");
                        }
                        this.run_search(cx);
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .flex_wrap()
                    .child(div().text_color(t.muted).pr_1().child(tx("자주 쓰는 검색")))
                    .children(preset_chips)
                    .child(action("search_save", "지금 검색 저장").on_click(cx.listener(|this, _, _, cx| {
                        this.action("saved_search_save", cx);
                        cx.notify();
                    })))
                    .child(action("search_tag", "라벨·태그…").on_click(cx.listener(|this, _, _, cx| {
                        this.action("tag_edit", cx);
                        cx.notify();
                    }))),
            )
            .when(!saved_chips.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .flex_wrap()
                        .child(div().text_color(t.muted).pr_1().child(tx("저장 검색")))
                        .children(saved_chips),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child(format!("{status} · {}", if self.search_all { tx("전체(색인)").to_string() } else { self.panels[self.active].display_path() })),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(t.border)
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(table_head)
                            .child(rows),
                    )
                    .child(pane),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.5))
                    .text_color(t.muted)
                    .child(tx("↑↓ 고르기 · Enter 위치로 이동 · 두 번 누르기 같음 · Tab 범위 바꾸기 · Esc 닫기")),
            );
        Some(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .justify_center()
                .pt(px(46.))
                .bg(rgba(0x00000070))
                // 바깥을 누르면 닫는다.
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.close_search();
                    cx.notify();
                }))
                .child(panel)
                .into_any_element(),
        )
    }
}

impl App {
    /// 목록 위쪽 가장자리의 창 좌표와 스크롤 양. 없으면 아직 그리지 않은 것이다.
    fn list_geometry(&self, idx: usize) -> (Pixels, Pixels) {
        let base = self.panels[idx].scroll.0.borrow().base_handle.clone();
        (base.bounds().top(), base.offset().y)
    }

    fn start_band(&mut self, idx: usize, position: Point<Pixels>, mods: Modifiers, row: Option<usize>) {
        if self.row_pressed {
            self.row_pressed = false;
            return;
        }
        if self.panels[idx].is_mypc() {
            return;
        }
        self.active = idx;
        self.cancel_input();
        self.open_menu = None;
        self.open_submenu = None;
        let base = if mods.control || mods.shift { self.panels[idx].selected.clone() } else { HashSet::new() };
        if !(mods.control || mods.shift) {
            self.panels[idx].selected.clear();
            self.panels[idx].cursor = None;
        }
        let (top, scrolled) = self.list_geometry(idx);
        BAND_ACTIVE.store(true, Ordering::SeqCst);
        self.band = Some(Band { panel: idx, start: point(position.x, position.y - top - scrolled), cur: position, base, row, moved: false, origin: position, mods });
    }

    fn move_band(&mut self, position: Point<Pixels>) {
        let Some(band) = self.band.as_mut() else { return };
        band.cur = position;
        if (f32::from(position.x) - f32::from(band.origin.x)).abs() > 3. || (f32::from(position.y) - f32::from(band.origin.y)).abs() > 3. {
            band.moved = true;
        }
        let band = band.clone();
        let (top, scrolled) = self.list_geometry(band.panel);
        let cur_y = position.y - top - scrolled;
        let (y0, y1) = if band.start.y < cur_y { (band.start.y, cur_y) } else { (cur_y, band.start.y) };
        let grid = self.settings.is_grid();
        let panel = &mut self.panels[band.panel];
        let offset = panel.parent_offset();
        if grid {
            // 칸 자리는 열 수×칸 크기로 계산한다. 네모에 닿는 행·열만 훑는다.
            let (x0, x1) = if band.start.x < position.x { (band.start.x, position.x) } else { (position.x, band.start.x) };
            let base = panel.scroll.0.borrow().base_handle.clone();
            let left = f32::from(base.bounds().left());
            let (tile_w, tile_h) = panel.grid_tile;
            let cols = panel.grid_cols.max(1);
            let col0 = (((f32::from(x0) - left) / tile_w).floor() as isize).max(0) as usize;
            let col1 = (((f32::from(x1) - left) / tile_w).floor() as isize).max(0) as usize;
            let row0 = (f32::from(y0).max(0.) / tile_h).floor() as usize;
            let row1 = (f32::from(y1).max(0.) / tile_h).floor() as usize;
            panel.selected = band.base;
            for row in row0..=row1 {
                for col in col0..=col1.min(cols - 1) {
                    let child = row * cols + col;
                    if child >= offset && child - offset < panel.entries.len() {
                        panel.selected.insert(child - offset);
                        panel.cursor = Some(child - offset);
                    }
                }
            }
            return;
        }
        let row = f32::from(px(ROW_H));
        let first = (f32::from(y0).max(0.) / row).floor() as usize;
        let last = (f32::from(y1).max(0.) / row).floor() as usize;
        panel.selected = band.base;
        for r in first..=last {
            if r >= offset && r - offset < panel.entries.len() {
                panel.selected.insert(r - offset);
                panel.cursor = Some(r - offset);
            }
        }
    }

    /// 끌어 고르는 네모를 그린다.
    fn band_overlay(&self) -> Option<AnyElement> {
        let band = self.band.as_ref()?;
        let (top, scrolled) = self.list_geometry(band.panel);
        let start = point(band.start.x, band.start.y + top + scrolled);
        let (left, right) = if start.x < band.cur.x { (start.x, band.cur.x) } else { (band.cur.x, start.x) };
        let (up, down) = if start.y < band.cur.y { (start.y, band.cur.y) } else { (band.cur.y, start.y) };
        Some(
            div()
                .absolute()
                .left(left)
                .top(up)
                .w(right - left)
                .h(down - up)
                .border_1()
                .border_color(self.theme.text)
                .bg(Rgba { a: 0.22, ..self.theme.text })
                .into_any_element(),
        )
    }
}


/// 왼쪽 버튼을 누르는 순간 열지. 떼는 순간까지 기다리면 그 사이에 손이 2px만 움직여도
/// GPUI가 끌기로 보고 클릭을 버려, 터치나 원격 접속에서는 폴더가 잘 열리지 않는다.
fn press_opens(count: usize, mods: Modifiers, same_item: bool) -> bool {
    count == 2 && same_item && !mods.control && !mods.shift
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // NTFS 색인 도우미 모드 (관리자 권한으로 다시 실행됨)
    if mft::run_helper_if_asked() {
        return;
    }
    const TITLE: &str = "R.S AllDir";
    // 업데이트 뒤 다시 켜졌으면 이전 프로세스가 끝나기를 기다린다.
    if let Some(pid) = args.iter().skip_while(|a| *a != "--wait-pid").nth(1).and_then(|p| p.parse().ok()) {
        update::wait_for_exit(pid);
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        update::remove_old_files(&dir);
    }
    if single::hand_over(TITLE) {
        return;
    }
    archive_media::cleanup_stale();
    // Windows 시작 시 실행: 트레이에 숨은 채로 켠다.
    let start_hidden = args.iter().any(|a| a == "--tray") && settings::load().tray;
    gpui_platform::application().run(move |cx| {
        let centered = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let bounds = winmemory::load().map_or(WindowBounds::Windowed(centered), |s| winmemory::restore(s, centered));
        cx.open_window(
            WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(winmemory::min_size()),
                titlebar: Some(TitlebarOptions {
                    title: Some(TITLE.into()),
                    // 시스템 타이틀바를 숨기고 메뉴 줄이 그 역할을 한다.
                    appears_transparent: true,
                    ..Default::default()
                }),
                show: !start_hidden,
                focus: !start_hidden,
                ..Default::default()
            },
            move |window, cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                if !start_hidden {
                    window.activate_window();
                }
                window.on_window_should_close(cx, |window, _cx| {
                    winmemory::save(winmemory::of(window));
                    let settings = settings::load();
                    if settings.close_to_tray && settings.tray {
                        if let Some(hwnd) = tray::main_window() {
                            tray::hide_window(hwnd);
                            return false;
                        }
                    }
                    // 파일 작업·업데이트 설치 중에는 끝내지 않는다.
                    if jobs::BUSY.load(Ordering::SeqCst) || update::INSTALLING.load(Ordering::SeqCst) || editor_window::hold_quit(_cx) {
                        return false;
                    }
                    // 편집 창이 남아 있으면 앱이 안 끝나므로 함께 끝낸다.
                    _cx.defer(|cx| cx.quit());
                    true
                });
                cx.new(|cx| {
                    let settings = settings::load();
                    classify::set_records(&settings.tag_records);
                    lang::set_current(lang::Lang::parse(&settings.language));
                    settings::FONT_SIZE.store(settings.font_size, Ordering::Relaxed);
                    parallel::set_enabled(settings.parallel);
                    memtrim::set_log(settings.mem_log);
                    let shortcuts0 = settings.shortcuts.clone();
                    let home = std::env::var("USERPROFILE")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("."));
                    let first = if settings.start_in == "home" { home.clone() } else { mypc::path() };
                    // 쓸 패널 수만큼만 만들고, 목록은 아래에서 한 번만 읽는다.
                    // 예전에는 버릴 패널과 복원 전 시작 폴더까지 읽었다.
                    let panel_count = settings.panel_count.clamp(1, settings::MAX_PANELS);
                    let panels: Vec<Panel> = (0..panel_count).map(|_| Panel::new(first.clone())).collect();
                    let index_options = index_options(&settings);
                    let show_welcome = !settings.welcome_seen;
                    let (dir_size_tx, dir_size_rx) = std::sync::mpsc::channel();
                    let mut app = App {
                        theme: Theme::load(),
                        settings,
                        panels,
                        active: 0,
                        status: String::new(),
                        status_feed: status_line::Feed::default(),
                        status_wake: false,
                        focus,
                        weak: None,
                        open_menu: None,
                        open_submenu: None,
                        open_context_submenu: None,
                        context_group_edit: None,
                        context_group_target: None,
                        context_situation: 0,
                        context_help_open: false,
                        user_commands_open: false,
                        user_command_edit: None,
                        user_command_pending_name: String::new(),
                        folder_view_paths: Vec::new(),
                        compress: CompressState::default(),
                        typeahead: (String::new(), std::time::Instant::now()),
                        band: None,
                        resizing: None,
                        session_saved: String::new(),
                        free: (PathBuf::new(), None, std::time::Instant::now()),
                        row_pressed: false,
                        on_name_text: false,
                        suppress_click: false,
                        menu_closed: None,
                        context_menu: None,
                        shell_prepared: None,
                        context_blank: false,
                        path_popup: None,
                        view_popup: None,
                        popup_closed: None,
                        last_press: None,
                        opened_by_press: false,
                        clipboard: vec![],
                        clipboard_cut: false,
                        pending_cut: None,
                        preview_ticket: 0,
                        preview_pending: None,
                        retired_images: Vec::new(),
                        sel_bytes_cache: None,
                        preview_cache: None,
                        doc_pane: None,
                        hit_doc_pane: None,
                        preview_page: 0,
                        preview_zoom: 1.0,
                        preview_rotate: 0,
                        preview_flip: false,
                        preview_scroll: gpui::ScrollHandle::new(),
                        preview_drag: None,
                        media_player: media_ui::MediaPlayer::new(),
                        search_media_player: media_ui::MediaPlayer::new(),
                        archive_media: archive_media::State::default(),
                        archive_media_ticket: 0,
                        search_media_suppressed: false,
                        input_mode: InputMode::None,
                        input: input::TextInput::default(),
                        input_targets: vec![],
                        input_archive: None,
                        job_rx: None,
                        job_control: None,
                        job_label: String::new(),
                        job_started: None,
                        job_queue: std::collections::VecDeque::new(),
                        current_job: None,
                        blocked_job: None,
                        job_history: Vec::new(),
                        next_job_id: 0,
                        jobs_open: false,
                        jobs_scroll: gpui::ScrollHandle::new(),
                        job_detail_id: None,
                        job_retry_confirm: None,
                        cleanup_confirm: None,
                        cleanup_verify_progress: None,
                        net: None,
                        tools_open: false,
                        tools_title: String::new(),
                        tools_notice: None,
                        scan_choice: None,
                        scan_scope_current: None,
                        tools_lines: Vec::new(),
                        tools_scroll: gpui::ScrollHandle::new(),
                        duplicate_state: None,
                        duplicate_progress: None,
                        duplicate_scanning: false,
                        photo_state: None,
                        photo_progress: None,
                        photo_scanning: false,
                        tools_cancel: Default::default(),
                        dir_size_running: 0,
                        net_inflight: Default::default(),
                        tools_rx: None,
                        dir_sizes: std::collections::HashMap::new(),
                        space_open: false,
                        space_large_tab: false,
                        space_root: None,
                        space_current_folder: None,
                        space_selected_folder: None,
                        space_pending_root: None,
                        space_from_index: false,
                        space_kind_filter: 0,
                        space_min_size: 0,
                        space_min_age_days: 0,
                        space_query: String::new(),
                        space_selected: std::collections::HashSet::new(),
                        space_review: false,
                        space_history: Vec::new(),
                        space_expanded: std::collections::HashSet::new(),
                        space_tree_children: std::collections::HashMap::new(),
                        space_tree_loading: std::collections::HashSet::new(),
                        space_tree_rx: None,
                        space_report: None,
                        space_progress: None,
                        space_scroll: gpui::ScrollHandle::new(),
                        dir_size_tx,
                        dir_size_rx,
                        dir_size_cancel: Default::default(),
                        dir_size_gen: 0,
                        last_paths: Vec::new(),
                        search_rx: None,
                        search_ticket: 0,
                        search_busy: false,
                        search_progress: None,
                        search_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                        search_stopped: false,
                        watch: watch::Watch::new(),
                        places: quick_places(),
                        search_hits: vec![],
                        search_sel: None,
                        search_open: false,
                        hit_sort: (0, true),
                        search_all: false,
                        search_content: false,
                        search_kinds: 0,
                        search_query: String::new(),
                        hit_scroll: UniformListScrollHandle::new(),
                        hit_preview: None,
                        hit_ticket: 0,
                        indexing: indexing::Indexing::new_background(
                            home.clone(),
                            settings::settings_path().with_file_name(index_cache::CACHE_FILE_NAME),
                            index_options,
                        ),
                        update: update::Flow::Idle,
                        update_checked_at: None,
                        update_install_pending: None,
                        window_now: None,
                        panel_widths: vec![470.],
                        panel_resize: None,
                        panel_boundary_hover: None,
                        place_on_show: start_hidden.then(|| window.window_handle()),
                        window_handle: Some(window.window_handle()),
                        window_saved: None,
                        confirm_delete: None,
                        dialog_focus: 1,
                        confirm_archive_delete: None,
                        pending_conflict: None,
                        pending_archive_copy: None,
                        pending_flat_extract: None,
                        show_settings: false,
                        settings_page: 0,
                        show_welcome,
                        welcome_dont_show: true,
                        theme_checked: std::time::Instant::now(),
                        tray: None,
                        quit_requested: false,
                        keymap: keymap::Keymap::from_pairs(&shortcuts0).0,
                        undo: undo::UndoStack::default(),
                        shell: shell::Shell::start(|| {}).inspect(|sh| {
                            if let Some(home) = std::env::var_os("USERPROFILE") {
                                sh.warm(PathBuf::from(home));
                            }
                        }),
                        hotkeys: None,
                        thumbs: thumbs::ThumbCache::default(),
                        pending_archive: None,
                        capture_shortcut: None,
                        closed_tabs: Vec::new(),
                        recent_seen: None,
                        last_pattern: "*.*".into(),
                        suggest: Suggest::default(),
                        basket_open: false,
                        basket_missing: None,
                        pending_basket_clear: None,
                        palette_sel: 0,
                        manual_open: false,
                        manual_section: 0,
                        manual_scroll: gpui::ScrollHandle::new(),
                        manual_toc_scroll: gpui::ScrollHandle::new(),
                        tag_open: false,
                        tag_label: 0,
                    };
                    app.apply_theme();
                    if app.settings.start_in == "last" {
                        app.restore_session();
                    } else {
                        let (h, sort) = (app.show_hidden(), app.sort());
                        for panel in &mut app.panels {
                            panel.reload(h, &sort);
                        }
                    }
                    if app.settings.tray {
                        app.tray = Some(tray::Tray::start());
                    }
                    if !app.settings.global_hotkey.is_empty() {
                        if let Some(b) = hotkey::Binding::parse(1, &app.settings.global_hotkey) {
                            app.hotkeys = hotkey::start(vec![b]).ok();
                            if app.hotkeys.as_ref().is_some_and(|hk| !hk.failed.is_empty()) {
                                app.status = tx("전역 단축키를 등록하지 못했습니다 (다른 프로그램이 쓰는 중일 수 있습니다)").into();
                            }
                        }
                    }
                    if app.settings.update_check {
                        app.check_update();
                    }
                    cx.spawn(async move |this, cx| loop {
                        cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
                        if this.update(cx, |this: &mut App, cx| this.tick(cx)).is_err() {
                            break;
                        }
                    })
                    .detach();
                    app.weak = Some(cx.weak_entity());
                    // 끝낼 때 아직 안 쓴 색인 변화를 적는다.
                    cx.on_app_quit(|app: &mut App, _| {
                        app.media_player.shutdown();
                        app.search_media_player.shutdown();
                        app.archive_media.cancel_and_clear();
                        archive_media::cleanup_current();
                        app.indexing.flush();
                        async {}
                    })
                    .detach();
                    cx.observe_window_bounds(window, |app: &mut App, window, _| app.window_now = Some(winmemory::of(window)))
                        .detach();
                    app
                })
            },
        )
        .detach_and_log_err(cx);
        if !start_hidden {
            cx.activate(true);
        }
    });
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// 0.17과 같은 이름이라 egui판에서 켜 둔 자동 시작이 그대로 이어진다.
const RUN_NAME: &str = "R.S AllDir";

/// 콘솔 창 없이 `reg`를 실행한다.
fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut command = std::process::Command::new("reg");
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.output()
}

pub(crate) fn autostart_registered() -> bool {
    !cfg!(test) && reg(&["query", RUN_KEY, "/v", RUN_NAME]).is_ok_and(|o| o.status.success())
}

fn index_options(s: &settings::Settings) -> indexing::Options {
    indexing::Options { on: s.index_on, ntfs: s.ntfs_index, limit: s.index_limit }
}

fn set_autostart(on: bool) {
    let exe = std::env::current_exe().map(|p| format!("\"{}\" --tray", p.display())).unwrap_or_default();
    let _ = if on {
        reg(&["add", RUN_KEY, "/v", RUN_NAME, "/t", "REG_SZ", "/d", &exe, "/f"])
    } else {
        reg(&["delete", RUN_KEY, "/v", RUN_NAME, "/f"])
    };
}

#[cfg(test)]
mod sort_tests {
    use super::nearest_in_next_row;
    #[cfg(windows)]
    use crate::panel::zip_stem;
    // `use super::*`는 gpui의 `test` 매크로까지 들여온다.
    use super::{sort_entries, sort_mark, toggled_sort, Entry};

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn a_new_zip_is_named_after_the_one_item_or_the_folder() {
        let folder = std::path::Path::new(r"C:\work\resale-radar");
        assert_eq!(zip_stem(None, folder), "resale-radar");
        assert_eq!(zip_stem(Some(("v1.2", true)), folder), "v1.2");
        assert_eq!(zip_stem(Some(("a.tar.gz", false)), folder), "a.tar");
        assert_eq!(zip_stem(Some((".env", false)), folder), ".env");
        assert_eq!(zip_stem(None, std::path::Path::new(r"D:\")), "D");
    }

    #[test]
    fn grid_up_and_down_go_to_the_closest_tile_of_the_next_row() {
        let places = [(0., 0.), (100., 0.), (200., 0.), (0., 80.), (100., 80.)];
        assert_eq!(nearest_in_next_row(&places, (100., 0.), true), Some(4));
        assert_eq!(nearest_in_next_row(&places, (200., 0.), true), Some(4));
        assert_eq!(nearest_in_next_row(&places, (100., 80.), false), Some(1));
        assert_eq!(nearest_in_next_row(&places, (0., 80.), true), None);
    }

    #[test]
    fn numbers_in_names_sort_by_value() {
        let mut v = vec!["10월", "1월", "2월", "11월", "9월", "a10", "A2", "file01", "file1"];
        v.sort_by(|a, b| crate::natural_cmp(a, b));
        assert_eq!(v, ["1월", "2월", "9월", "10월", "11월", "A2", "a10", "file1", "file01"]);
        // 장식 키도 같은 순서다.
        let mut by_key = v.clone();
        by_key.sort_by_cached_key(|n| crate::name_key(n));
        assert_eq!(by_key, v);
        for a in ["a1", "A02", " 3", "-2", "file.10", "Ä2"] {
            for b in ["a2", "a10", " 10", "-10", "file.2", "ä10"] {
                assert_eq!(crate::name_key(a).cmp(&crate::name_key(b)), crate::natural_cmp(a, b), "{a} vs {b}");
            }
        }
    }

    fn names(sort: &str) -> Vec<String> {
        let e = |name: &str, is_dir: bool, size: u64, modified: u64| Entry { name: name.into(), is_dir, size, modified, ..Default::default() };
        let mut list = vec![e("b.txt", false, 1, 30), e("z", true, 0, 1), e("a.zip", false, 9, 20), e("c.txt", false, 1, 10)];
        sort_entries(&mut list, sort);
        list.into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn a_second_press_on_a_column_reverses_it_and_folders_stay_first() {
        assert_eq!(toggled_sort("name", "size"), "size");
        assert_eq!(toggled_sort("size", "size"), "size_desc");
        assert_eq!(toggled_sort("size_desc", "size"), "size");
        assert_eq!(names("name"), ["z", "a.zip", "b.txt", "c.txt"]);
        assert_eq!(names("name_desc"), ["z", "c.txt", "b.txt", "a.zip"]);
        assert_eq!(names("size"), ["z", "b.txt", "c.txt", "a.zip"]);
        assert_eq!(names("size_desc"), ["z", "a.zip", "b.txt", "c.txt"]);
        assert_eq!(names("date"), ["z", "c.txt", "a.zip", "b.txt"]);
        assert_eq!(names("date_desc"), ["z", "b.txt", "a.zip", "c.txt"]);
        assert_eq!((sort_mark("size", "size"), sort_mark("size_desc", "size"), sort_mark("size", "name")), (Some(true), Some(false), None));
    }
}

#[cfg(test)]
mod column_tests {
    use super::{dragged_width, effective_name_width, Widths, columns, fmt_local, Columns};

    const STD: Widths = Widths { name: 160., date: 112., kind: 72., size: 64., created: 112., link: 180., attrs: 64., tags: 120. };
    const ALL: Columns = Columns { date: true, kind: true, size: true, created: false, link: false, attrs: false, tags: false };

    #[test]
    fn narrow_panels_drop_type_then_date_then_size() {
        let shown = |width| {
            let c = columns(width, ALL, STD);
            (c.date, c.kind, c.size)
        };
        assert_eq!(shown(470.), (true, true, true));
        assert_eq!(shown(400.), (true, false, true));
        assert_eq!(shown(350.), (false, true, true));
        assert_eq!(shown(235.), (false, false, false));
    }

    #[test]
    fn a_column_switched_off_leaves_room_for_the_others() {
        let c = columns(400., Columns { size: false, ..ALL }, STD);
        assert_eq!((c.date, c.kind, c.size), (true, true, false));
        let c = columns(470., Columns { date: false, ..ALL }, STD);
        assert_eq!((c.date, c.kind, c.size), (false, true, true));
    }

    #[test]
    fn dragging_a_boundary_right_widens_the_column_on_its_left() {
        assert_eq!(dragged_width(0, 160., 300., 340.), 200);
        assert_eq!(dragged_width(0, 160., 300., 260.), 120);
        assert_eq!(dragged_width(1, 112., 300., 200.), 112);
        assert_eq!(dragged_width(3, 64., 300., 900.), 400);
        assert_eq!(dragged_width(7, 120., 300., 340.), 160);
    }

    #[test]
    fn a_wide_name_column_shrinks_to_the_panel_instead_of_overlapping() {
        let wide = Widths { name: 600., ..STD };
        let shown = columns(470., ALL, wide);
        assert_eq!((shown.date, shown.kind, shown.size), (false, false, false));
        assert_eq!(effective_name_width(470., wide, shown), 436.);
        assert_eq!(effective_name_width(470., STD, ALL), 160.);
    }

    #[test]
    fn dates_show_day_and_time_of_the_given_local_seconds() {
        // 2026-12-14 20:00 UTC에 9시간을 더하면 다음 날 05:00이다.
        assert_eq!(fmt_local(1_797_278_400 + 9 * 3600), "2026-12-15 05:00");
        assert_eq!(fmt_local(0), "1970-01-01 00:00");
    }
}

#[cfg(test)]
mod press_tests {
    use super::press_opens;
    use gpui::Modifiers;

    #[test]
    fn second_press_on_the_same_item_opens_it() {
        let plain = Modifiers::default();
        assert!(press_opens(2, plain, true));
        assert!(!press_opens(1, plain, true));
        // 손가락을 여러 번 두드려 3, 4가 되어도 안쪽 폴더로 연달아 들어가지 않는다.
        assert!(!press_opens(3, plain, true));
        // 첫 번째 누름이 다른 항목이었으면 (".."를 두 번 두드린 뒤 등) 열지 않는다.
        assert!(!press_opens(2, plain, false));
        assert!(!press_opens(2, Modifiers { control: true, ..plain }, true));
        assert!(!press_opens(2, Modifiers { shift: true, ..plain }, true));
    }
}

#[cfg(test)]
mod menu_tests {
    use super::{strip_shortcut_suffix, App};
    use crate::keymap::{Action, Keymap};

    #[test]
    fn menu_shortcut_comes_from_keymap_not_the_label() {
        // 라벨에는 옛 표기(Ctrl+N)가 박혀 있지만 실제 키는 Ctrl+Shift+N이다.
        assert_eq!(strip_shortcut_suffix("새 폴더 (Ctrl+N)", "new_folder"), "새 폴더");
        assert_eq!(App::menu_action("new_folder"), Some(Action::NewFolder));
        assert_eq!(Keymap::default().label(Action::NewFolder), "Ctrl+Shift+N");
        // 단축키가 아닌 괄호는 떼지 않는다.
        assert_eq!(strip_shortcut_suffix("드라이브로 연결 (다시 접속 유지)", "net_map_keep"), "드라이브로 연결 (다시 접속 유지)");
        assert_eq!(strip_shortcut_suffix("열기 (Enter)", "open"), "열기");
    }
}

#[cfg(test)]
mod drag_tests {
    use super::ArchiveDrag;

    #[test]
    fn archive_drag_extracts_selected_entries_to_one_temp_folder() {
        let base = std::env::temp_dir().join(format!("rsalldir-drag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), "one").unwrap();
        std::fs::write(src.join("b.txt"), "two").unwrap();
        std::fs::write(src.join("sub").join("c.txt"), "three").unwrap();
        let zip = base.join("p.zip");
        crate::archive::create_zip(&[src.join("a.txt"), src.join("b.txt"), src.join("sub")], &zip).unwrap();

        // 맨 위에서 두 개를 고른 끌기: 같은 임시 폴더에 실제 파일로 풀린다.
        let drag = ArchiveDrag { zip: zip.clone(), inner: String::new(), names: vec!["a.txt".into(), "b.txt".into()], pw: None };
        let made = drag.extract_temp().unwrap();
        assert_eq!(made.len(), 2);
        assert_eq!(made[0].parent(), made[1].parent());
        assert_eq!(std::fs::read_to_string(&made[0]).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&made[1]).unwrap(), "two");
        if let Some(tmp) = made[0].parent() {
            let _ = std::fs::remove_dir_all(tmp);
        }

        // 하위 폴더 안에서 고른 끌기도 그 안쪽 경로로 풀린다.
        let drag = ArchiveDrag { zip, inner: "sub".into(), names: vec!["c.txt".into()], pw: None };
        let made = drag.extract_temp().unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(std::fs::read_to_string(&made[0]).unwrap(), "three");
        if let Some(tmp) = made[0].parent() {
            let _ = std::fs::remove_dir_all(tmp);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
