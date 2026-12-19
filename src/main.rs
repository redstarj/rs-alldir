#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
mod lang;
mod strings;
mod archive;
mod batch_rename;
mod hotkey;
mod keymap;
mod shell;
mod thumbs;
mod undo;
// 볼륨 전체 대신 watch.rs가 열린 폴더만 본다.
#[allow(dead_code)]
mod clipboard;
mod fs_ops;
mod mft;
mod ntfs;
mod preview;
mod search;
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
mod usn;
mod ui_settings;
mod winicons;
mod docview;
mod legacy;
mod editor;
mod editor_window;
mod textfile;
mod mypc;
mod network;
mod netjobs;
mod tools;
mod tooljobs;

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

static ARCHIVE_PW: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// `img(path)`로 넣은 그림을 gpui 자산 캐시에서 뺀다. 안 빼면 본 그림이 계속 쌓인다.
pub(crate) fn release_image(cx: &mut gpui::App, path: &std::path::Path) {
    cx.remove_asset::<ImgResourceLoader>(&Resource::Path(std::sync::Arc::from(path)));
}

/// 문서 구조 조각들을 그린다. 표·시트는 칸이 보이는 표 형태로, 제목은 크게.
pub(crate) fn doc_element(blocks: &[docview::Block], t: &Theme, id: &'static str) -> AnyElement {
    fn table(rows: &[Vec<String>], t: &Theme, header: bool) -> AnyElement {
        let shown = rows.len().min(200);
        let mut out = div().flex().flex_col().border_1().border_color(t.border).rounded(px(4.)).overflow_hidden();
        for (r, row) in rows.iter().take(shown).enumerate() {
            let mut line = div().flex().flex_row();
            if header && r == 0 {
                line = line.bg(t.header_bg).font_weight(FontWeight::SEMIBOLD);
            } else if r % 2 == 1 {
                line = line.bg(t.hover_bg);
            }
            for cell in row.iter().take(12) {
                line = line.child(
                    div()
                        .flex_1()
                        .min_w(px(48.))
                        .px_1()
                        .py(px(2.))
                        .border_r_1()
                        .border_color(t.border)
                        .overflow_hidden()
                        .child(cell.clone()),
                );
            }
            out = out.child(line);
        }
        if rows.len() > shown {
            out = out.child(div().px_1().text_color(t.muted).child(tf!("… 외 {}줄", rows.len() - shown)));
        }
        out.into_any_element()
    }
    let mut out = div().id(id).size_full().overflow_y_scroll().flex().flex_col().gap_1().text_sm();
    for block in blocks.iter().take(500) {
        out = match block {
            docview::Block::Heading(level, text) => out.child(
                div()
                    .pt_2()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(match level {
                        1 => 20.,
                        2 => 20.,
                        3 => 15.,
                        _ => 12.5,
                    }))
                    .child(text.clone()),
            ),
            docview::Block::Para(text) => out.child(div().child(text.clone())),
            docview::Block::Item(level, text) => out.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .pl(px(8. + *level as f32 * 14.))
                    .child(div().text_color(t.muted).child("•"))
                    .child(div().flex_1().min_w(px(0.)).child(text.clone())),
            ),
            docview::Block::Table(rows) => out.child(table(rows, t, true)),
            docview::Block::Sheet(name, rows) => out
                .child(div().pt_2().font_weight(FontWeight::BOLD).text_size(px(12.5)).child(name.clone()))
                .child(table(rows, t, true)),
        };
    }
    if blocks.len() > 500 {
        out = out.child(div().text_color(t.muted).child(tf!("… 외 {}개 조각", blocks.len() - 500)));
    }
    out.into_any_element()
}
#[derive(Clone)]
struct Entry {
    name: String,
    is_dir: bool,
    size: u64,
    modified: u64, // 유닉스 초
    /// 내 PC 화면의 줄이면 표시 정보. 이때 `name`은 전체 경로다.
    pc: Option<mypc::Item>,
}

#[derive(Clone)]
struct Tab {
    path: PathBuf,
    /// 압축 파일 안이면 (zip 경로, 내부 폴더). path는 zip 파일 경로.
    archive_inner: Option<String>,
    back: Vec<(PathBuf, Option<String>)>,
    fwd: Vec<(PathBuf, Option<String>)>,
}

struct Panel {
    tabs: Vec<Tab>,
    tab: usize,
    entries: Vec<Entry>,
    cursor: Option<usize>,
    selected: HashSet<usize>,
    anchor: Option<usize>,
    scroll: UniformListScrollHandle,
    /// 아이콘 보기에서 한 줄에 몇 칸인지와 칸 크기. 그릴 때 맞춘다.
    /// (격자도 행 단위 uniform_list라 스크롤은 `scroll` 하나를 나눠 쓴다.)
    grid_cols: usize,
    grid_tile: (f32, f32),
    /// 지금 격자로 그리는 중인지. 그릴 때 맞춘다.
    grid_mode: bool,
    /// 목록을 다시 읽을 때마다 는다. 선택 용량 캐시가 낡았는지 가른다.
    generation: u64,
    /// 열 머리글로 고른 정렬. 비어 있으면 설정의 기본 정렬.
    sort: String,
    /// ".." 줄을 그릴지. 설정에서 가져와 그릴 때 맞춘다.
    show_parent: bool,
}

/// `sort`는 "name"·"size"·"date"·"ext", 거꾸로면 뒤에 "_desc". 폴더는 늘 앞에 둔다.
/// 탐색기처럼 이름을 비교한다: 대소문자를 무시하고, 숫자 덩어리는 크기로 비교한다(2 < 10).
#[cfg(test)]
pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(&c) = it.peek() {
                        if !c.is_ascii_digit() {
                            break;
                        }
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (m, n) = (run(&mut x), run(&mut y));
                let (mt, nt) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let order = mt.len().cmp(&nt.len()).then_with(|| mt.cmp(nt)).then_with(|| m.len().cmp(&n.len()));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(p), Some(q)) => {
                let order = p.to_lowercase().cmp(q.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// 자연 정렬 키: 이름 하나에서 한 번만 만든다. 비교마다 소문자 변환·숫자 덩어리
/// 할당을 하지 않기 위해서다. 순서는 [`natural_cmp`]와 같다.
#[derive(Clone, PartialEq, Eq)]
enum NameTok {
    Ch(char),
    /// 숫자 덩어리: (앞 0을 뗀 길이, 앞 0을 뗀 글자, 원래 길이)
    Num(usize, String, usize),
}

impl PartialOrd for NameTok {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NameTok {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (NameTok::Ch(a), NameTok::Ch(b)) => a.cmp(b),
            (NameTok::Num(al, at, ar), NameTok::Num(bl, bt, br)) => {
                al.cmp(bl).then_with(|| at.cmp(bt)).then_with(|| ar.cmp(br))
            }
            // 숫자 덩어리는 '0'..='9' 자리에 있다.
            (NameTok::Ch(c), NameTok::Num(..)) => {
                if *c < '0' { Ordering::Less } else { Ordering::Greater }
            }
            (NameTok::Num(..), NameTok::Ch(c)) => {
                if *c < '0' { Ordering::Greater } else { Ordering::Less }
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NameKey(Vec<NameTok>);

pub(crate) fn name_key(name: &str) -> NameKey {
    let mut toks = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut run = String::from(c);
            while let Some(&d) = chars.peek() {
                if !d.is_ascii_digit() {
                    break;
                }
                run.push(d);
                chars.next();
            }
            let trimmed = run.trim_start_matches('0');
            toks.push(NameTok::Num(trimmed.len(), trimmed.to_string(), run.len()));
        } else {
            toks.extend(c.to_lowercase().map(NameTok::Ch));
        }
    }
    NameKey(toks)
}

fn sort_entries(entries: &mut [Entry], sort: &str) {
    let (key, desc) = match sort.strip_suffix("_desc") {
        Some(key) => (key, true),
        None => (sort, false),
    };
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    enum Primary {
        Name(NameKey),
        Size(u64),
        Date(u64),
        Ext(String),
    }
    // 거꾸로 정렬은 기준값만 뒤집고, 폴더 먼저·이름 순서는 그대로 둔다.
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    enum Directed {
        Asc(Primary),
        Desc(std::cmp::Reverse<Primary>),
    }
    entries.sort_by_cached_key(|e| {
        let name = name_key(&e.name);
        let primary = match key {
            "size" => Primary::Size(e.size),
            "date" => Primary::Date(e.modified),
            "ext" => Primary::Ext(e.name.rsplit('.').next().unwrap_or("").to_lowercase()),
            _ => Primary::Name(name.clone()),
        };
        let directed = if desc { Directed::Desc(std::cmp::Reverse(primary)) } else { Directed::Asc(primary) };
        (std::cmp::Reverse(e.is_dir), directed, name)
    });
}

/// 같은 열을 다시 누르면 순서가 뒤집히고, 다른 열은 오름차순부터다.
fn toggled_sort(current: &str, key: &str) -> String {
    if current == key { format!("{key}_desc") } else { key.to_string() }
}

/// 지금 `key`로 정렬 중이면 오름차순인지.
fn sort_mark(sort: &str, key: &str) -> Option<bool> {
    if sort == key {
        Some(true)
    } else {
        (sort.strip_suffix("_desc") == Some(key)).then_some(false)
    }
}

impl Panel {
    fn new(path: PathBuf) -> Self {
        Panel {
            tabs: vec![Tab { path, archive_inner: None, back: vec![], fwd: vec![] }],
            tab: 0,
            entries: vec![],
            cursor: None,
            selected: HashSet::new(),
            anchor: None,
            scroll: UniformListScrollHandle::new(),
            grid_cols: 1,
            grid_tile: (110., 114.),
            grid_mode: false,
            generation: 0,
            sort: String::new(),
            show_parent: true,
        }
    }
    fn effective_sort<'a>(&'a self, default: &'a str) -> &'a str {
        if self.sort.is_empty() { default } else { &self.sort }
    }
    fn path(&self) -> &PathBuf {
        &self.tabs[self.tab].path
    }
    fn archive_inner(&self) -> Option<&str> {
        self.tabs[self.tab].archive_inner.as_deref()
    }
    fn is_mypc(&self) -> bool {
        mypc::is(self.path())
    }
    fn display_path(&self) -> String {
        if self.is_mypc() {
            return tx("내 PC").to_string();
        }
        match self.archive_inner() {
            Some(inner) if !inner.is_empty() => {
                format!("{}\\{}", self.path().display(), inner.replace('/', "\\"))
            }
            Some(_) => format!("{}\\", self.path().display()),
            None => self.path().display().to_string(),
        }
    }
    /// 그 줄(칸)이 보이게 굴린다. 격자에서는 칸이 든 행으로 굴린다.
    fn reveal(&self, i: usize) {
        let child = i + self.parent_offset();
        let item = if self.grid_mode { child / self.grid_cols.max(1) } else { child };
        self.scroll.scroll_to_item(item, ScrollStrategy::Nearest);
    }
    /// 아이콘 보기에서 위(`down`이 거짓)나 아래 줄의 가장 가까운 칸.
    fn grid_neighbor(&self, i: usize, down: bool) -> Option<usize> {
        let cols = self.grid_cols.max(1);
        let offset = self.parent_offset();
        let place = |n: usize| (((n + offset) % cols) as f32, ((n + offset) / cols) as f32);
        let places: Vec<(f32, f32)> = (0..self.entries.len()).map(place).collect();
        Some(nearest_in_next_row(&places, place(i), down).unwrap_or(i))
    }
    /// 다시 읽지 않고 지금 항목만 다시 정렬한다. 고른 항목·커서는 이름으로 따라간다.
    fn resort(&mut self, sort: &str) {
        if self.is_mypc() || network::is_server_path(self.path()) {
            return;
        }
        let selected: HashSet<String> = self.selected.iter().filter_map(|&i| self.entries.get(i).map(|e| e.name.clone())).collect();
        let cursor = self.cursor.and_then(|i| self.entries.get(i).map(|e| e.name.clone()));
        let anchor = self.anchor.and_then(|i| self.entries.get(i).map(|e| e.name.clone()));
        sort_entries(&mut self.entries, sort);
        self.selected = (0..self.entries.len()).filter(|&i| selected.contains(&self.entries[i].name)).collect();
        self.cursor = cursor.and_then(|name| self.entries.iter().position(|e| e.name == name));
        self.anchor = anchor.and_then(|name| self.entries.iter().position(|e| e.name == name));
        self.generation += 1;
    }
    fn reload(&mut self, show_hidden: bool, sort: &str) {
        self.generation += 1;
        if self.is_mypc() {
            self.entries = mypc::items()
                .into_iter()
                .map(|(path, item)| Entry { name: path.to_string_lossy().into_owned(), is_dir: true, size: item.total, modified: 0, pc: Some(item) })
                .collect();
            self.cursor = if self.entries.is_empty() { None } else { Some(0) };
            self.selected.clear();
            self.anchor = self.cursor;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            return;
        }
        // `\\서버`는 실제 폴더가 아니다. 받아 둔 공유 폴더 목록을 그린다(다시 묻지 않는다).
        if let Some(server) = network::server_of(self.path()) {
            self.entries = network::cached(&server)
                .unwrap_or_default()
                .into_iter()
                .map(|share| Entry {
                    name: share.name.clone(),
                    is_dir: true,
                    size: 0,
                    modified: 0,
                    pc: Some(mypc::Item {
                        label: share.name,
                        kind: if share.comment.is_empty() { tx("공유 폴더").into() } else { share.comment },
                        total: 0,
                        free: 0,
                        group: 2,
                    }),
                })
                .collect();
            self.cursor = if self.entries.is_empty() { None } else { Some(0) };
            self.selected.clear();
            self.anchor = self.cursor;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            return;
        }
        let mut entries: Vec<Entry> = if let Some(inner) = self.archive_inner().map(|s| s.to_string()) {
            archive::list_pw(self.path(), &inner, ARCHIVE_PW.lock().ok().and_then(|g| g.clone()).as_deref())
                .unwrap_or_default()
                .into_iter()
                .map(|it| Entry { name: it.name, is_dir: it.is_dir, size: it.size, modified: 0, pc: None })
                .collect()
        } else {
            std::fs::read_dir(self.path())
                .map(|r| {
                    r.filter_map(|e| e.ok())
                        .filter(|e| show_hidden || !e.file_name().to_string_lossy().starts_with('.'))
                        .map(|e| {
                            let md = e.metadata().ok();
                            let modified = md
                                .as_ref()
                                .and_then(|m| m.modified().ok())
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            Entry {
                                name: e.file_name().to_string_lossy().into_owned(),
                                is_dir: md.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                                size: md.map(|m| m.len()).unwrap_or(0),
                                modified,
                                pc: None,
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        sort_entries(&mut entries, self.effective_sort(sort));
        self.entries = entries;
        self.cursor = if self.entries.is_empty() { None } else { Some(0) };
        self.selected.clear();
        self.anchor = self.cursor;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    /// 같은 폴더를 다시 읽는다. 고른 항목·커서·스크롤 위치를 지킨다.
    fn refresh(&mut self, show_hidden: bool, sort: &str) {
        let selected: HashSet<String> = self.selected.iter().filter_map(|&i| self.entries.get(i).map(|e| e.name.clone())).collect();
        let cursor = self.cursor.and_then(|i| self.entries.get(i).map(|e| (i, e.name.clone())));
        let scroll = std::mem::replace(&mut self.scroll, UniformListScrollHandle::new());
        self.reload(show_hidden, sort);
        self.scroll = scroll;
        self.selected = (0..self.entries.len()).filter(|&i| selected.contains(&self.entries[i].name)).collect();
        if let Some((old, name)) = cursor {
            let last = self.entries.len().checked_sub(1);
            self.cursor = self.entries.iter().position(|e| e.name == name).or(last.map(|l| old.min(l)));
            self.anchor = self.cursor;
        }
    }
    /// 내 PC가 맨 위다. 드라이브의 뿌리에서도 한 단계 위가 있다(내 PC).
    fn has_parent(&self) -> bool {
        !self.is_mypc()
    }
    /// 목록에서 ".." 줄이 차지하는 칸 수. 숨기면 0이라 커서·선택 계산이 그대로 맞는다.
    fn parent_offset(&self) -> usize {
        usize::from(self.show_parent && self.has_parent())
    }
    fn go(&mut self, path: PathBuf, inner: Option<String>, show_hidden: bool, sort: &str) {
        let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
        if cur.0 != path || cur.1 != inner {
            self.tabs[self.tab].back.push(cur);
            self.tabs[self.tab].fwd.clear();
        }
        self.tabs[self.tab].path = path;
        self.tabs[self.tab].archive_inner = inner;
        self.reload(show_hidden, sort);
    }
    fn go_back(&mut self, show_hidden: bool, sort: &str) {
        if let Some((path, inner)) = self.tabs[self.tab].back.pop() {
            let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
            self.tabs[self.tab].fwd.push(cur);
            self.tabs[self.tab].path = path;
            self.tabs[self.tab].archive_inner = inner;
            self.reload(show_hidden, sort);
        }
    }
    fn go_fwd(&mut self, show_hidden: bool, sort: &str) {
        if let Some((path, inner)) = self.tabs[self.tab].fwd.pop() {
            let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
            self.tabs[self.tab].back.push(cur);
            self.tabs[self.tab].path = path;
            self.tabs[self.tab].archive_inner = inner;
            self.reload(show_hidden, sort);
        }
    }
    /// 위로 가면 닿을 곳. 압축 안이면 None(그쪽 규칙으로 간다).
    fn up_target(&self) -> Option<PathBuf> {
        if self.archive_inner().is_some() || self.is_mypc() {
            return None;
        }
        if let Some(up) = network::up(self.path()) {
            return Some(up);
        }
        Some(self.path().parent().map(|p| p.to_path_buf()).unwrap_or_else(mypc::path))
    }
    fn go_up(&mut self, show_hidden: bool, sort: &str) {
        if let Some(inner) = self.archive_inner().map(|s| s.to_string()) {
            if inner.is_empty() {
                // 압축 밖으로: zip이 있는 폴더
                if let Some(parent) = self.path().parent().map(|p| p.to_path_buf()) {
                    self.go(parent, None, show_hidden, sort);
                }
            } else {
                let parent = match inner.rfind('/') {
                    Some(i) => inner[..i].to_string(),
                    None => String::new(),
                };
                let zip = self.path().clone();
                self.go(zip, Some(parent), show_hidden, sort);
            }
        } else if self.is_mypc() {
        } else if let Some(up) = self.up_target() {
            self.go(up, None, show_hidden, sort);
        }
    }
    fn selected_names(&self) -> Vec<String> {
        let mut idx: Vec<usize> = if self.selected.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.selected.iter().copied().collect()
        };
        idx.sort();
        idx.into_iter()
            .filter_map(|i| self.entries.get(i).map(|e| e.name.clone()))
            .collect()
    }
    /// 압축 파일의 기본 이름(확장자 없이).
    fn zip_default_name(&self) -> String {
        // 메뉴를 그릴 때마다 부르므로 고른 것이 많아도 한 줄만 본다.
        let only = match self.selected.len() {
            0 => self.cursor,
            1 => self.selected.iter().next().copied(),
            _ => None,
        };
        let single = only.and_then(|i| self.entries.get(i)).map(|e| (e.name.as_str(), e.is_dir));
        zip_stem(single, self.path())
    }
    /// 실제 파일 경로 (압축 안이면 빈 벡터)
    fn selected_paths(&self) -> Vec<PathBuf> {
        // 내 PC와 공유 폴더 목록의 줄은 지우기·옮기기 대상이 되면 안 된다.
        if self.archive_inner().is_some() || self.is_mypc() || network::is_server_path(self.path()) {
            return vec![];
        }
        self.selected_names().iter().map(|n| self.path().join(n)).collect()
    }
}

/// 하나만 골랐으면 그 이름(파일은 확장자를 뺀다), 여럿이면 지금 폴더 이름. 드라이브 뿌리는 드라이브 글자.
fn zip_stem(single: Option<(&str, bool)>, folder: &std::path::Path) -> String {
    match single {
        Some((name, true)) => name.to_string(),
        Some((name, false)) => match name.rfind('.') {
            Some(dot) if dot > 0 => name[..dot].to_string(),
            _ => name.to_string(),
        },
        None => match folder.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => {
                let drive: String = folder.to_string_lossy().chars().filter(|c| c.is_alphanumeric()).collect();
                if drive.is_empty() { tx("압축").to_string() } else { drive }
            }
        },
    }
}

/// 칸들의 왼쪽 위 자리 가운데, `from`의 바로 윗줄(아랫줄)에서 가로로 가장 가까운 것.
fn nearest_in_next_row(places: &[(f32, f32)], from: (f32, f32), down: bool) -> Option<usize> {
    let beyond = |y: f32| if down { y > from.1 + 1. } else { y < from.1 - 1. };
    let row = places.iter().map(|p| p.1).filter(|&y| beyond(y)).min_by(|a, b| (a - from.1).abs().total_cmp(&(b - from.1).abs()))?;
    places
        .iter()
        .enumerate()
        .filter(|(_, p)| (p.1 - row).abs() <= 1.)
        .min_by(|a, b| (a.1 .0 - from.0).abs().total_cmp(&(b.1 .0 - from.0).abs()))
        .map(|(i, _)| i)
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
}

/// 앱 안 끌기가 시작되면 지켜본다. 마우스를 누른 채 커서가 창 밖으로 나가면
/// Windows 끌어 놓기로 바꿔, 탐색기나 다른 프로그램에 파일을 놓을 수 있게 한다.
/// 끌기는 자체 메시지 반복을 돌리므로 앱 상태를 빌리지 않은 비동기 작업에서 부른다.
pub(crate) fn watch_drag_out(app: WeakEntity<App>, paths: Vec<PathBuf>, cx: &mut gpui::App) {
    let Some(hwnd) = tray::main_window() else { return };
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

    /// 실을 경로. 처음 부를 때 한 번만 만들고 그 뒤로는 같은 것을 돌려준다.
    fn paths(&self, app: &App) -> Vec<PathBuf> {
        let mut slot = self.inner.resolved.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(paths) = &*slot {
            return paths.clone();
        }
        let paths = match self.inner.source {
            Some((panel, i, selected)) => match app.panels.get(panel) {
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
}

impl Render for DragPaths {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if self.label.is_empty() {
            return div().size_0();
        }
        div().px_2().py_1().bg(rgb(0x313244)).text_color(rgb(0xcdd6f4)).child(self.label.clone())
    }
}

struct App {
    theme: Theme,
    settings: settings::Settings,
    panels: Vec<Panel>,
    active: usize,
    status: String,
    focus: FocusHandle,
    weak: Option<WeakEntity<App>>,
    open_menu: Option<usize>,
    /// 파일 메뉴에서 펼쳐 둔 하위 메뉴 id.
    open_submenu: Option<&'static str>,
    /// 목록에서 글자를 쳐서 이름으로 찾아가는 입력(글자, 마지막으로 친 때).
    typeahead: (String, std::time::Instant),
    /// 너비를 바꾸는 중인 칸: (칸 번호, 누른 x, 그때 너비).
    resizing: Option<(usize, f32, f32)>,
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
    /// 설정의 바로 가기 메뉴 미리보기가 보여 줄 상황: 0 파일, 1 압축 파일.
    ctx_scene: usize,
    context_menu: Option<(f32, f32)>,
    /// Windows 메뉴를 미리 만들어 둔 우클릭 메뉴 (자리, 빈 곳인지, 패널).
    shell_prepared: Option<(f32, f32, bool, usize)>,
    /// 우클릭 메뉴가 빈 곳에서 열렸는지.
    context_blank: bool,
    /// 주소창 ▼ 목록: (패널, 누른 자리).
    path_popup: Option<(usize, Point<Pixels>)>,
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
    /// 늦게 끝난 옛 미리보기가 새것을 덮지 않게 하는 번호.
    preview_ticket: u64,
    /// 지금 백그라운드에서 읽는 중인 미리보기 열쇠.
    preview_pending: Option<String>,
    /// 자산 캐시에서 빼고 임시 파일을 지울 그림들. 그릴 때 비운다.
    retired_images: Vec<PathBuf>,
    /// 선택 용량 캐시: (패널, 목록 세대, 고른 수, 지문, 용량)
    sel_bytes_cache: Option<(usize, u64, usize, u64, u64)>,
    preview_page: usize,
    input_mode: InputMode,
    input: input::TextInput,
    /// 입력을 시작할 때 고른 대상. 도중에 선택이 바뀌어도 이것만 바꾼다.
    input_targets: Vec<PathBuf>,
    /// 이름 변경·새 폴더 입력이 압축 파일 안에서 시작됐으면 (zip 경로, 내부 폴더).
    input_archive: Option<(PathBuf, String)>,
    job_rx: Option<Receiver<jobs::JobDone>>,
    /// 네트워크 접속을 기다리는 중이면 그 채널(netjobs.rs).
    net: Option<netjobs::NetWait>,
    /// 도구 창(동기 탐색·작업공간·내보내기·중복·비교)이 열려 있는지.
    tools_open: bool,
    tools_title: String,
    tools_lines: Vec<String>,
    tools_scroll: gpui::ScrollHandle,
    tools_rx: Option<Receiver<tooljobs::Done>>,
    /// 도구 작업 취소 표시. 새 작업마다 새로 만든다.
    tools_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// 지금 도는 폴더 크기 계산 수.
    dir_size_running: usize,
    /// 지금 도는 네트워크 작업 수 (버려진 기다림의 스레드 포함).
    net_inflight: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 폴더 크기 캐시: 경로 → (크기, 본 때). 크기가 None이면 계산 중.
    dir_sizes: std::collections::HashMap<PathBuf, (Option<u64>, std::time::Instant)>,
    dir_size_tx: std::sync::mpsc::Sender<(PathBuf, u64)>,
    dir_size_rx: Receiver<(PathBuf, u64)>,
    /// 동기 탐색이 보는 지난 패널 경로들.
    last_paths: Vec<PathBuf>,
    search_rx: Option<Receiver<(u64, String, Vec<search::SearchHit>)>>,
    /// 늦게 끝난 옛 검색이 새 결과를 덮지 않게 하는 번호.
    search_ticket: u64,
    search_busy: bool,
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
    /// 마지막으로 본 창 상태와, 파일에 적은 상태.
    window_now: Option<winstate::WindowState>,
    /// 지금 창에서 패널 하나의 폭. 좁으면 목록의 날짜·크기 칸을 감춘다.
    panel_width: f32,
    /// 숨긴 채 연 창. GPUI는 `activate_window`를 부를 때에야 저장한 크기를 적용한다.
    place_on_show: Option<AnyWindowHandle>,
    /// 주 창의 GPUI 핸들. 트레이에서 열 때 앞으로 가져오는 데 쓴다.
    window_handle: Option<AnyWindowHandle>,
    window_saved: Option<winstate::WindowState>,
    confirm_delete: Option<(Vec<PathBuf>, bool)>,
    /// 압축 안에서 지우기 전에 물을 때의 (zip 경로, 내부 경로들). 휴지통이 없어 항상 묻는다.
    confirm_archive_delete: Option<(PathBuf, Vec<String>)>,
    show_settings: bool,
    settings_page: usize,
    theme_checked: std::time::Instant,
    tray: Option<tray::Tray>,
    quit_requested: bool,
    keymap: keymap::Keymap,
    undo: undo::UndoStack,
    shell: Option<shell::Shell>,
    hotkeys: Option<hotkey::Hotkeys>,
    thumbs: thumbs::ThumbCache,
    archive_pw: Option<String>,
    pending_archive: Option<PathBuf>,
    capture_shortcut: Option<keymap::Action>,
}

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
        Columns { date: self.settings.col_date, kind: self.settings.col_type, size: self.settings.col_size }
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
        self.save_settings();
    }
    fn refresh_all(&mut self) {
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
            if std::fs::write(file, &text).is_ok() {
                self.session_saved = text;
            }
        }
    }

    fn restore_session(&mut self) {
        let file = settings::settings_path().with_file_name(session::FILE_NAME);
        let Ok(text) = std::fs::read_to_string(file) else { return };
        let (h, s) = (self.show_hidden(), self.sort());
        for (panel, (current, tabs)) in self.panels.iter_mut().zip(session::decode(&text)) {
            // 없어졌거나 끊긴 곳은 뺀다. 보던 탭이 빠지면 첫 탭을 본다.
            let wanted = tabs.get(current).cloned();
            let open: Vec<PathBuf> = tabs.into_iter().filter(|p| session::openable(p)).collect();
            if open.is_empty() {
                continue;
            }
            panel.tab = wanted.and_then(|w| open.iter().position(|p| *p == w)).unwrap_or(0);
            panel.tabs = open.into_iter().map(|path| Tab { path, archive_inner: None, back: vec![], fwd: vec![] }).collect();
            panel.reload(h, &s);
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
                let tmp = std::env::temp_dir().join("rs-alldir-gpui-open");
                let _ = std::fs::create_dir_all(&tmp);
                match archive::extract_to_pw(&zip, &inner_path, &tmp, ARCHIVE_PW.lock().ok().and_then(|g| g.clone()).as_deref()) {
                    Ok(out) => {
                        self.status = match fs_ops::open_path(&out) {
                            Ok(()) => tf!("{} 열기 (임시 폴더)", entry.name),
                            Err(e) => e,
                        };
                    }
                    Err(e) => self.status = tf!("열기 실패: {e}"; e),
                }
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
            if archive::needs_password(&path) && self.archive_pw.is_none() {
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
        self.active = panel;
        self.context_menu = None;
        self.open_menu = None;
        self.open_submenu = None;
        self.preview_page = 0;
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
                p.selected = (lo..=hi).collect();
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
            let pending = cut.then(|| paths.clone());
            if self.add_to_archive(paths, zip, inner, cut) {
                self.pending_cut = pending;
            }
            return;
        }
        let dest = self.panels[panel].path().clone();
        // 잘라낸 것은 한 번만 옮긴다. 시작하지 못했거나 실패하면 그대로 둬 다시 붙일 수 있게 한다.
        let pending = cut.then(|| paths.clone());
        if self.transfer(paths, dest, cut) {
            self.pending_cut = pending;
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
                        match id { 1 => self.action("zip_create", cx), 2 => self.action("zip_extract", cx), 3 => self.action("zip_create_named", cx), _ => {} }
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
        if self.poll_job() {
            cx.notify();
        }
        if self.poll_net() {
            cx.notify();
        }
        if self.poll_tools() {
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
        self.input_mode = InputMode::None;
        self.input.clear();
        self.input_targets.clear();
        self.input_archive = None;
    }

    /// 검색 창을 연다. 빠른 검색 칸에 적어 둔 말이 있으면 그대로 넘겨 준다.
    /// 가운데 검색 오버레이를 연다. `all`이면 범위가 전체(색인), 아니면 지금 탭의 폴더.
    fn open_search(&mut self, all: bool) {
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

    fn close_search(&mut self) {
        self.search_ticket += 1;
        self.search_busy = false;
        self.search_open = false;
        self.cancel_input();
        self.search_hits.clear();
        self.search_sel = None;
        self.clear_hit_preview();
        self.search_query.clear();
    }

    /// 칸의 글, 범위, 종류 조건으로 다시 찾는다. 전체(색인)도 폴더처럼 백그라운드에서
    /// 찾는다: 색인이 수십만 개라 화면 스레드에서 훑으면 글자를 칠 때마다 멈췄다.
    /// 입력은 120ms 기다렸다가 시작하고, 그 사이 새 입력이 오면 옛것은 버린다.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        let text = self.input.text.trim().to_string();
        self.search_query = text.clone();
        self.search_rx = None;
        self.search_ticket += 1;
        let ticket = self.search_ticket;
        self.search_busy = false;
        let kinds = self.search_kinds;
        let content = self.search_content;
        if text.is_empty() && (kinds == 0 || content) {
            self.search_hits.clear();
            self.search_sel = None;
            self.clear_hit_preview();
            return;
        }
        if self.search_all {
            self.search_busy = true;
            let shared = self.indexing.shared_index();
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
                                indexing::content_candidates(&index, 5_000)
                            };
                            search::search_contents_in(candidates, &text, 300)
                        } else {
                            let index = shared.read().unwrap_or_else(|e| e.into_inner());
                            indexing::search_in(&index, &text, kinds, &[], 300)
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
            let (sender, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let hits = if content {
                    search::search_contents_walk(&[here], &text, 500)
                } else {
                    search::search_walk_kinds(&[here], &text, kinds, 500)
                };
                let _ = sender.send((ticket, text, hits));
            });
            self.search_rx = Some(rx);
        }
    }

    /// 위 검색 결과 한 줄을 고른다. 이동하지 않고 미리보기만 바꾼다.
    /// 검색 미리보기를 비우고, 보던 그림은 자산 캐시에서 빼도록 줄 세운다.
    fn clear_hit_preview(&mut self) {
        if let Some((_, preview)) = self.hit_preview.take() {
            if let Some(path) = preview.image_path() {
                self.retired_images.push(path.to_path_buf());
            }
            preview.remove_temp();
        }
    }

    fn select_hit(&mut self, i: usize, cx: &mut Context<Self>) {
        self.search_sel = Some(i);
        self.hit_ticket += 1;
        self.clear_hit_preview();
        let Some(hit) = self.search_hits.get(i).filter(|h| !h.is_dir) else { return };
        let path = hit.path.clone();
        let ticket = self.hit_ticket;
        cx.spawn(async move |this, cx| {
            let target = path.clone();
            let loaded = cx.background_executor().spawn(async move { preview::load_page(&target, 0) }).await;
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
            if let Some(pos) = self.panels[a].entries.iter().position(|e| e.name == name) {
                self.panels[a].selected.clear();
                self.panels[a].selected.insert(pos);
                self.panels[a].cursor = Some(pos);
            }
        }
        self.search_open = false;
        self.search_hits.clear();
        self.search_sel = None;
        self.clear_hit_preview();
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

    fn action(&mut self, id: &str, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.open_submenu = None;
        self.context_menu = None;
        let a = self.active;
        // 공유 폴더 목록에서는 열기·연결·즐겨찾기·경로 복사만 된다. 나머지는 공유를 지우거나 고치는 일이 되면 안 된다.
        if network::is_server_path(self.panels[a].path())
            && !matches!(id, "open" | "tools" | "toggle_sync" | "toggle_folder_size" | "export_csv" | "export_txt" | "export_html" | "net_map" | "net_map_keep" | "fav_add" | "copy_path" | "refresh" | "select_all" | "settings" | "quit" | "new_tab" | "close_tab" | "switch_panel" | "toggle_preview" | "preview_side" | "toggle_hidden" | "theme_dark" | "theme_light" | "find_here" | "search_window" | "search_big" | "help" | "compare_preview")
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
            "tools" => self.tools_open = !self.tools_open,
            "toggle_sync" => self.toggle_sync_nav(),
            "toggle_folder_size" => self.toggle_folder_size(),
            "export_csv" => self.export_list("csv"),
            "export_txt" => self.export_list("txt"),
            "export_html" => self.export_list("html"),
            "find_duplicates" => self.find_duplicates(),
            "compare_folders" => self.compare_folders(),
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
            "settings" => self.show_settings = !self.show_settings,
            "new_tab" => {
                let tab = self.panels[a].tabs[self.panels[a].tab].clone();
                self.panels[a].tabs.push(Tab { back: vec![], fwd: vec![], ..tab });
                self.panels[a].tab = self.panels[a].tabs.len() - 1;
                self.refresh_panel(a);
            }
            "close_tab" => {
                if self.panels[a].tabs.len() > 1 {
                    let ti = self.panels[a].tab;
                    self.panels[a].tabs.remove(ti);
                    self.panels[a].tab = self.panels[a].tab.min(self.panels[a].tabs.len() - 1);
                    self.refresh_panel(a);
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
            "delete" => {
                if !self.panels[a].selected_names().is_empty() {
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
                            self.confirm_archive_delete = Some((zip, inners));
                        }
                    } else if self.settings.trash && !self.settings.confirm_trash {
                        self.delete(self.panels[a].selected_paths(), false);
                    } else {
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
            "copy" | "cut" => {
                if self.panels[a].archive_inner().is_some() {
                    self.status = tx("압축 안 항목은 반대 패널로 복사(F5)하거나 압축 풀기로 꺼내세요").into();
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
            "zip_create" | "zip_create_named" => {
                let targets = self.panels[a].selected_paths();
                if targets.is_empty() {
                    self.status = tx("압축할 파일을 선택하세요").into();
                } else {
                    let name = self.panels[a].zip_default_name();
                    if id == "zip_create" {
                        let dest = fs_ops::unique_dest(self.panels[a].path(), &format!("{name}.zip"));
                        self.zip_create(targets, dest);
                    } else {
                        self.start_input(InputMode::ZipName, name);
                    }
                }
            }
            "zip_name_ok" => self.confirm_input(cx),
            "zip_name_cancel" => self.cancel_input(),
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
                self.settings_page = 7;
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
                        shell::OwnItem::new(1, self.menu_label("zip으로 압축", "zip_create")),
                        shell::OwnItem::new(3, tx("R.S AllDir로 압축하기…")),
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
                    self.save_settings();
                } else if id == "toggle_view" {
                    self.settings.view = if self.settings.is_grid() { "list".into() } else { "grid".into() };
                    self.save_settings();
                }
            }
        }
        cx.notify();
    }

    fn set_panel_count(&mut self, n: usize) {
        let n = n.clamp(1, 4);
        self.settings.panel_count = n;
        self.save_settings();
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
                                self.undo.push_rename(pairs);
                                self.status = tf!("이름 변경: {text}"; text);
                                self.refresh_all();
                                if let Some(i) = self.panels[a].entries.iter().position(|e| e.name == text) {
                                    self.panels[a].cursor = Some(i);
                                    self.panels[a].selected = [i].into();
                                }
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
                if let (Some(first), false) = (targets.first(), text.is_empty()) {
                    match fs_ops::validate_name(&text) {
                        Ok(()) => {
                            let dir = first.parent().map(PathBuf::from).unwrap_or_default();
                            let dest = fs_ops::unique_dest(&dir, &format!("{text}.zip"));
                            self.zip_create(targets.clone(), dest);
                        }
                        // 창을 닫지 않고 이름을 고치게 둔다.
                        Err(e) => {
                            self.status = e;
                            self.input_targets = targets;
                            cx.notify();
                            return;
                        }
                    }
                }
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
                            self.archive_pw = Some(text.clone());
                            if let Ok(mut g) = ARCHIVE_PW.lock() { *g = Some(text); }
                            let (h, s) = (self.show_hidden(), self.sort());
                            self.panels[a].go(path, Some(String::new()), h, &s);
                            self.status = tx("압축 파일 열기").into();
                        }
                        Err(e) => self.status = e,
                    }
                }
            }
            InputMode::BatchRename => {
                let items = targets;
                let rules = batch_rename::Rules { pattern: text.clone(), ..Default::default() };
                let planned = batch_rename::plan(&items, &rules);
                match batch_rename::apply(&planned) {
                    Ok(pairs) => { let n = pairs.len(); self.undo.push_rename(pairs); self.status = tf!("{n}개 일괄 이름 변경 완료 (Ctrl+Z 되돌리기)"; n); }
                    Err(e) => self.status = tf!("일괄 이름 변경 실패: {e}"; e),
                }
                self.refresh_all();
            }
            InputMode::WorkspaceName => self.save_workspace(&text),
            InputMode::ExtColor => self.add_ext_rule(&text),
            InputMode::None | InputMode::SettingsFind => {}
        }
        self.cancel_input();
        cx.notify();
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

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let key = ks.key.as_str();
        let mods = ks.modifiers;

        if self.confirm_delete.is_some() {
            if key == "enter" {
                self.action("delete_confirmed", cx);
            } else if key == "escape" {
                self.action("delete_cancel", cx);
            }
            return;
        }
        if self.confirm_archive_delete.is_some() {
            if key == "enter" {
                self.action("archive_delete_confirmed", cx);
            } else if key == "escape" {
                self.action("archive_delete_cancel", cx);
            }
            return;
        }

        if self.hit_key(key, mods, cx) {
            return;
        }

        if self.input_mode != InputMode::None {
            // 글자는 IME·WM_CHAR 경로(EntityInputHandler)로만 들어온다. 여기서 또 넣으면 두 번 들어간다.
            match key {
                // 설정 찾기는 글자를 칠 때마다 바로 걸러 보이므로 Enter가 할 일이 없다.
                "enter" if self.input_mode == InputMode::SettingsFind => {}
                "enter" if self.search_open => self.run_search(cx),
                // Tab은 검색 범위를 이 폴더 ↔ 전체로 바꾼다.
                "tab" if self.search_open => {
                    self.search_all = !self.search_all;
                    self.run_search(cx);
                }
                "enter" => self.confirm_input(cx),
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
        if let Some(act) = self.keymap.action_for(mods.control, mods.alt, mods.shift, key) {
            use keymap::Action::*;
            match act {
                QuickSearch => self.open_search(false),
                FindWindow => self.open_search(true),
                Settings => self.show_settings = !self.show_settings,
                NewTab => self.action("new_tab", cx),
                CloseTab => self.action("close_tab", cx),
                NextTab => { self.panels[a].tab = (self.panels[a].tab + 1) % self.panels[a].tabs.len(); self.refresh_panel(a); }
                SelectAll => self.action("select_all", cx),
                Rename => self.action("rename", cx),
                BatchRename => self.action("batch_rename", cx),
                Delete => self.action("delete", cx),
                Edit => self.action("edit", cx),
                DeletePermanent => {
                    if self.panels[a].archive_inner().is_some() {
                        self.action("delete", cx);
                    } else {
                        let paths = self.panels[a].selected_paths();
                        if !paths.is_empty() { self.confirm_delete = Some((paths, true)); }
                    }
                }
                Undo => self.action("undo", cx),
                Copy => self.action("copy", cx),
                Cut => self.action("cut", cx),
                Paste => self.action("paste", cx),
                Refresh => self.action("refresh", cx),
                NewFolder => self.action("new_folder", cx),
                Preview => self.action("toggle_preview", cx),
                PathInput => { let path = self.panels[a].display_path(); self.start_input(InputMode::Path, path); }
                CopyOther => self.action("copy_other", cx),
                MoveOther => self.action("move_other", cx),
            }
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
        if mods.control {
            match key {
                "c" => self.action("copy", cx),
                "x" => self.action("cut", cx),
                "v" => self.action("paste", cx),
                "a" => self.action("select_all", cx),
                "t" => self.action("new_tab", cx),
                "w" => self.action("close_tab", cx),
                "n" => self.action("new_folder", cx),
                "r" => self.action("refresh", cx),
                "p" => self.action("toggle_preview", cx),
                "f" => self.open_search(false),
                "l" => {
                    let path = self.panels[a].display_path();
                    self.start_input(InputMode::Path, path);
                }
                "1" | "2" | "3" | "4" => {
                    if let Ok(n) = key.parse::<usize>() {
                        self.set_panel_count(n);
                    }
                }
                _ => {}
            }
            cx.notify();
            return;
        }

        match key {
            // Alt+←/→/↑: 탐색기처럼 뒤로, 앞으로, 위로. Alt+Enter: 속성.
            "left" if mods.alt => self.nav(a, netjobs::Nav::Back),
            "right" if mods.alt => self.nav(a, netjobs::Nav::Fwd),
            "up" if mods.alt => self.nav(a, netjobs::Nav::Up),
            "enter" if mods.alt => self.action("properties", cx),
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
            "delete" => {
                if mods.shift && self.panels[a].archive_inner().is_none() {
                    let paths = self.panels[a].selected_paths();
                    if !paths.is_empty() {
                        self.confirm_delete = Some((paths, true));
                    }
                } else {
                    self.action("delete", cx);
                }
            }
            "f2" => self.action("rename", cx),
            "f5" => self.action("copy_other", cx),
            "f6" => self.action("move_other", cx),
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
                self.open_menu = None;
                self.open_submenu = None;
                self.context_menu = None;
                self.path_popup = None;
                self.tools_open = false;
                self.show_settings = false;
                self.search_hits.clear();
            }
            _ => {}
        }
        cx.notify();
    }
}

impl App {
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
        let next = match key {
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
        if range {
            let anchor = p.anchor.unwrap_or(cur).min(last);
            let span = anchor.min(next)..=anchor.max(next);
            if !keep {
                p.selected.clear();
            }
            p.selected.extend(span);
        } else if !keep {
            p.selected.clear();
            p.selected.insert(next);
            p.anchor = Some(next);
        }
        p.cursor = Some(next);
        p.reveal(next);
        self.preview_page = 0;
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

fn input_line(input: &input::TextInput, t: &Theme) -> AnyElement {
    let (before, selected, after) = input.parts();
    div()
        .flex()
        .flex_row()
        .whitespace_nowrap()
        .child(before)
        .child(div().bg(t.selected_bg).child(selected))
        .child(after)
        .into_any_element()
}

fn fmt_size(size: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// 목록의 수정한 날짜: 이 PC의 시간대로 "2026-12-15 05:00".
fn fmt_date(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    fmt_local(secs.saturating_add_signed(utc_offset(secs)))
}

/// 시간대를 이미 더한 유닉스 초를 날짜와 시각 글로 바꾼다.
fn fmt_local(secs: u64) -> String {
    let (mut y, mut d) = (1970u64, secs / 86400);
    let leap = |y: u64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    while d >= 365 + leap(y) as u64 {
        d -= 365 + leap(y) as u64;
        y += 1;
    }
    let mut m = 1;
    for days in [31, 28 + leap(y) as u64, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if d < days {
            break;
        }
        d -= days;
        m += 1;
    }
    format!("{y:04}-{m:02}-{:02} {:02}:{:02}", d + 1, secs % 86400 / 3600, secs % 3600 / 60)
}

/// 그 시각에 이 PC의 시간대가 UTC와 벌어진 초 (서머타임 포함).
#[cfg(windows)]
fn utc_offset(secs: u64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    /// 1601년부터 1970년까지의 초.
    const EPOCH: u64 = 11_644_473_600;
    let ticks = secs.saturating_add(EPOCH).saturating_mul(10_000_000);
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc_time, mut local_time, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let converted = unsafe {
        FileTimeToSystemTime(&utc, &mut utc_time).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc_time, &mut local_time).is_ok()
            && SystemTimeToFileTime(&local_time, &mut local).is_ok()
    };
    if !converted {
        return 0;
    }
    let local = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    // SYSTEMTIME은 밀리초까지만 담으므로 초 단위로 반올림한다.
    (local as i64 - ticks as i64 + 5_000_000).div_euclid(10_000_000)
}

#[cfg(not(windows))]
fn utc_offset(_secs: u64) -> i64 {
    0
}

fn tab_label(tab: &Tab) -> String {
    if mypc::is(&tab.path) {
        return tx("내 PC").into();
    }
    if tab.archive_inner.is_some() {
        return tab
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tx("압축").into());
    }
    tab.path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| tab.path.to_string_lossy().into_owned())
}

/// 미리보기 위치 설정값의 화면 이름.
fn side_text(side: &str) -> &'static str {
    match side {
        "bottom" => tx("아래"),
        "off" => tx("끔"),
        _ => tx("오른쪽"),
    }
}

/// 기본 글꼴 대신 쓸 글꼴. 한국어·영어는 기본 글꼴.
fn ui_font(language: lang::Lang) -> Option<&'static str> {
    match language {
        lang::Lang::Ja => Some("Yu Gothic UI"),
        lang::Lang::Zh => Some("Microsoft YaHei UI"),
        _ => None,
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
#[derive(Clone, Copy)]
struct Columns {
    date: bool,
    kind: bool,
    size: bool,
}

/// 날짜·유형·크기 칸의 너비.
#[derive(Clone, Copy)]
struct Widths {
    date: f32,
    kind: f32,
    size: f32,
}

impl Widths {
    fn of(w: [u32; 3]) -> Self {
        Widths { date: w[0] as f32, kind: w[1] as f32, size: w[2] as f32 }
    }
}

/// 설정에서 켠 칸 가운데 이 패널 폭에 들어가는 것. 좁으면 유형, 날짜, 크기 순서로 감춘다.
fn columns(panel_width: f32, wanted: Columns, widths: Widths) -> Columns {
    let mut room = panel_width - 34. - NAME_WIDTH;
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
    let kind = fits(wanted.kind, widths.kind);
    Columns { date, kind, size }
}

impl App {
    /// 메뉴에 보일 글. 압축 항목은 만들 파일 이름을 넣어 보인다.
    fn menu_label(&self, label: &'static str, id: &str) -> String {
        let panel = &self.panels[self.active];
        if id == "zip_create" && !panel.selected_paths().is_empty() {
            let name = panel.zip_default_name();
            return tf!("{name}.zip으로 압축하기"; name);
        }
        tx(label).to_string()
    }

    fn context_items(&self) -> Vec<(&'static str, &'static str)> {
        let panel = &self.panels[self.active];
        let selected = panel.selected_paths();
        let in_archive = panel.archive_inner().is_some();
        let has_archive = in_archive || selected.iter().any(|p| archive::is_archive(p));
        // 먼 곳의 항목에 is_dir를 물으면 메뉴가 멈출 수 있어 목록 정보로 판단한다.
        let has_file = panel.selected.iter().any(|&i| panel.entries.get(i).is_some_and(|e| !e.is_dir))
            || (panel.selected.is_empty() && panel.cursor.and_then(|i| panel.entries.get(i)).is_some_and(|e| !e.is_dir));
        self.context_entries(has_file, has_archive, in_archive)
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
                let hit = self.search_hits.get(i)?;
                let name = hit.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = if hit.snippet.is_empty() {
                    hit.path.parent().map(|p| p.display().to_string()).unwrap_or_default()
                } else {
                    hit.snippet.clone()
                };
                let selected = self.search_sel == Some(i);
                let sub = if selected { t.selected_text } else { t.muted };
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
                        .child(div().flex_none().w(px(18.)).child(ui_panel::icon(winicons::Kind::of(&name, hit.is_dir), 16.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .child(div().h(px(20.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
                                .child(div().h(px(16.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.5)).text_color(sub).child(folder)),
                        )
                        .child(div().flex_none().w(px(W_SIZE)).text_right().text_size(px(12.5)).text_color(sub).child(size))
                        .child(div().flex_none().w(px(W_DATE)).text_size(px(12.5)).text_color(sub).child(date))
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn search_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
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

        let status = if self.search_all && self.indexing.len() == 0 {
            tx("색인이 꺼져 있거나 비어 있어 전체 검색을 쓸 수 없습니다. 설정 → 검색에서 색인을 켜세요").to_string()
        } else if self.input.text.trim().is_empty() && self.search_kinds == 0 {
            tx("찾을 이름을 입력하거나 종류를 고르세요").to_string()
        } else if self.search_hits.is_empty() && self.search_busy {
            tx("찾는 중…").to_string()
        } else {
            tf!("{}개", self.search_hits.len())
        };

        let sel_hit = self.search_sel.and_then(|i| self.search_hits.get(i));
        let pane: AnyElement = {
            let body: AnyElement = match (sel_hit, &self.hit_preview) {
                (None, _) => div().text_color(t.muted).child(tx("결과를 고르면 여기에 미리보기가 보입니다")).into_any_element(),
                (Some(h), None) if h.is_dir => div().text_color(t.muted).child(tx("폴더입니다")).into_any_element(),
                (Some(_), None) => div().text_color(t.muted).child(tx("읽는 중…")).into_any_element(),
                (_, Some((_, preview::Preview::Image(path)))) => img(path.clone()).max_w(px(330.)).max_h(px(420.)).into_any_element(),
                (_, Some((_, preview::Preview::Pdf(png, _, _)))) => img(png.clone()).max_w(px(330.)).max_h(px(420.)).into_any_element(),
                (_, Some((_, preview::Preview::Doc(blocks)))) => doc_element(blocks, &t, "hitpreviewdoc"),
                (_, Some((_, preview::Preview::Text(text)))) => div().id("hitpreviewtext").size_full().overflow_y_scroll().text_sm().child(text.clone()).into_any_element(),
                (_, Some((_, preview::Preview::None(msg)))) => div().text_color(t.muted).child(msg.clone()).into_any_element(),
            };
            let info = sel_hit.map(|h| {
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
                        this.run_search(cx);
                        cx.notify();
                    }))),
            )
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

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 보지 않게 된 그림은 자산 캐시에서 뺀다 (원본·축소본 누적 방지).
        for path in std::mem::take(&mut self.retired_images) {
            release_image(cx, &path);
        }
        self.prepare_shell_menu();
        let t = self.theme.clone();

        let mut dropdown: Option<AnyElement> = self.open_menu.map(|mi| {
            let items: Vec<AnyElement> = theme::MENUS[mi]
                .items
                .iter()
                .enumerate()
                .map(|(ii, (label, id))| {
                    let id = *id;
                    if id.is_empty() {
                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                    }
                    if let Some(sub) = theme::submenu(id) {
                        let open = self.open_submenu == Some(id);
                        let flyout: Option<AnyElement> = open.then(|| {
                            let items: Vec<AnyElement> = sub
                                .iter()
                                .enumerate()
                                .map(|(si, (label, id))| {
                                    let id = *id;
                                    div()
                                        .id(("submenuitem", mi * 1000 + ii * 100 + si))
                                        .px_3()
                                        .py_1()
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.hover_bg))
                                        .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                                        .child(self.menu_label(label, id))
                                        .into_any_element()
                                })
                                .collect();
                            div()
                                .absolute()
                                .top(px(-5.))
                                .left(px(212.))
                                .min_w(px(240.))
                                .whitespace_nowrap()
                                .rounded(px(10.))
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .p_1()
                                .bg(t.menu_bg)
                                .border_1()
                                .border_color(t.border)
                                .occlude()
                                .children(items)
                                .into_any_element()
                        });
                        return div()
                            .id(("menuitem", mi * 100 + ii))
                            .relative()
                            .px_3()
                            .py_1()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .when(open, |d| d.bg(t.hover_bg))
                            .hover(|s| s.bg(t.hover_bg))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered && this.open_submenu != Some(id) {
                                    this.open_submenu = Some(id);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_submenu = if this.open_submenu == Some(id) { None } else { Some(id) };
                                cx.notify();
                            }))
                            .child(div().flex_1().child(tx(label)))
                            .child(div().font_family(winicons::FONT).text_color(t.muted).child("\u{E76C}"))
                            .children(flyout.map(|f| deferred(f).with_priority(2)))
                            .into_any_element();
                    }
                    div()
                        .id(("menuitem", mi * 100 + ii))
                        .px_3()
                        .py_1()
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover_bg))
                        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                            if *hovered && this.open_submenu.is_some() {
                                this.open_submenu = None;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                        .child(self.menu_label(label, id))
                        .into_any_element()
                })
                .collect();
            div()
                .absolute()
                .top(px(MENU_H - 4.))
                .left(px(0.))
                .min_w(px(220.))
                .whitespace_nowrap()
                .rounded(px(10.))
                .shadow_lg()
                .flex()
                .flex_col()
                .py_1()
                .bg(t.menu_bg)
                .border_1()
                .border_color(t.border)
                .occlude()
                // 메뉴 밖을 누르면 닫는다. 맨 위 메뉴 줄은 제목을 누르는 쪽이 여닫는다.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.menu_closed = this.open_menu.map(|m| (m, std::time::Instant::now()));
                    this.open_menu = None;
                    cx.notify();
                }))
                .children(items)
                .into_any_element()
        });
        let mut menu_bar: Vec<AnyElement> = Vec::new();
        for (mi, menu) in theme::MENUS.iter().enumerate() {
            menu_bar.push(
                div()
                    .id(("menu", mi))
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .when(self.open_menu == Some(mi), |d| d.bg(t.selected_bg))
                    .hover(|s| s.bg(t.hover_bg))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        // 열려 있던 같은 제목을 누르면 닫기만 한다(바깥 누름 처리가 먼저 닫아 둔다).
                        let just_closed = this.menu_closed.take().is_some_and(|(m, at)| m == mi && at.elapsed().as_millis() < 300);
                        this.open_menu = if just_closed || this.open_menu == Some(mi) { None } else { Some(mi) };
                        this.open_submenu = None;
                        cx.notify();
                    }))
                    // 하나라도 열려 있으면 다른 제목 위로 마우스를 옮기는 것만으로 그 메뉴가 열린다.
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered && this.open_menu.is_some() && this.open_menu != Some(mi) {
                            this.open_menu = Some(mi);
                            this.open_submenu = None;
                            cx.notify();
                        }
                    }))
                    .relative()
                    .when(self.open_menu == Some(mi), |d| match dropdown.take() {
                        Some(menu) => d.child(deferred(menu).with_priority(1)),
                        None => d,
                    })
                    .child(match menu.title { "파일" => lang::t("menu.file"), "편집" => lang::t("menu.edit"), "보기" => lang::t("menu.view"), "설정" => lang::t("menu.settings"), _ => lang::t("menu.help") })
                    .into_any_element(),
            );
        }
        let search_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .pt_1()
            .child(
                div()
                    .id("searchbox")
                    .w(px(320.))
                    .h(px(26.))
                    .px_2()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(6.))
                    .bg(t.input_bg)
                    .border_1()
                    .border_color(t.border)
                    .cursor_text()
                    .hover(|s| s.border_color(t.selected_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_search(false);
                        cx.notify();
                    }))
                    .child(ui_panel::glyph(winicons::SEARCH, t.muted)).child(div().whitespace_nowrap().text_color(t.muted).child(tx("이 폴더에서 찾기…"))),
            )
            .child(
                ui_panel::small_button(&t, "searchwindow")
                    .bg(t.selected_bg)
                    .text_color(t.selected_text)
                    .flex().flex_row().items_center().gap_1()
                    .child(ui_panel::glyph(winicons::SEARCH, t.selected_text))
                    .child(tx("전체 검색"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_search(true);
                        cx.notify();
                    })),
            )
            .child(div().text_size(px(12.5)).text_color(t.muted).child(format!("{} · {}", self.keymap.label(keymap::Action::QuickSearch), self.keymap.label(keymap::Action::FindWindow))))
            .child(
                ui_panel::small_button(&t, "previewtoggle")
                    .when(self.settings.preview, |d| d.bg(t.header_active_bg).text_color(t.accent))
                    .child(tx("미리보기"))
                    .on_click(cx.listener(|this, _, _, cx| this.action("toggle_preview", cx))),
            )
            .child(div().flex_1())
            .child(ui_panel::global_tool(&t, "newfolder", winicons::NEW_FOLDER, "새 폴더").on_click(cx.listener(|this, _, _, cx| this.action("new_folder", cx))))
            .child(ui_panel::global_tool(&t, "view", if self.settings.is_grid() { winicons::LIST } else { winicons::PICTURES }, "보기 방식 바꾸기").on_click(cx.listener(|this, _, _, cx| this.action("toggle_view", cx))))
            .child(ui_panel::global_tool(&t, "refresh", winicons::REFRESH, "새로 고침").on_click(cx.listener(|this, _, _, cx| this.action("refresh", cx))));


        let context: Option<AnyElement> = self.context_menu.map(|(x, y)| {
            let panel = &self.panels[self.active];
            let cursor_pc_group = panel.cursor.and_then(|i| panel.entries.get(i)).and_then(|e| e.pc.as_ref()).map(|i| i.group);
            let entries: Vec<(&'static str, &'static str)> = if !self.context_blank && network::is_server_path(panel.path()) {
                // 공유 폴더: 열기·드라이브 연결(유지 옵션 포함)·즐겨찾기·경로 복사.
                vec![
                    ("열기 (Enter)", "open"),
                    ("", ""),
                    ("드라이브로 연결", "net_map"),
                    ("드라이브로 연결 (다시 접속 유지)", "net_map_keep"),
                    ("", ""),
                    ("즐겨찾기에 추가", "fav_add"),
                    ("경로 복사", "copy_path"),
                ]
            } else if !self.context_blank && panel.is_mypc() && cursor_pc_group == Some(2) {
                // 네트워크 드라이브: 열기·연결 해제·즐겨찾기·경로 복사.
                vec![
                    ("열기 (Enter)", "open"),
                    ("", ""),
                    ("드라이브 연결 해제", "net_unmap"),
                    ("", ""),
                    ("즐겨찾기에 추가", "fav_add"),
                    ("경로 복사", "copy_path"),
                ]
            } else if self.context_blank {
                // egui판의 빈 곳 메뉴와 같은 항목. 빈 id는 구분선이다.
                let mut list = Vec::new();
                if self.panels[self.active].archive_inner().is_none() {
                    list.extend([("새 폴더", "new_folder"), ("새 텍스트 파일", "new_text")]);
                    list.extend(shellnew::kinds().iter().map(|k| (k.label, k.id)));
                    list.extend([("", ""), ("붙여넣기 (Ctrl+V)", "paste"), ("", "")]);
                } else {
                    list.extend([("새 폴더", "new_folder"), ("붙여넣기 (Ctrl+V)", "paste"), ("", "")]);
                }
                list.extend([("새로 고침", "refresh"), ("모두 선택 (Ctrl+A)", "select_all"), ("", "")]);
                if network::parse(&self.panels[self.active].path().to_string_lossy()).is_some_and(|u| u.share.is_some() && u.rest.is_empty()) {
                    list.extend([("드라이브로 연결", "net_map"), ("드라이브로 연결 (다시 접속 유지)", "net_map_keep"), ("", "")]);
                }
                list.extend([("정렬: 이름", "sort_name"), ("정렬: 크기", "sort_size"), ("정렬: 수정일", "sort_date"), ("정렬: 종류", "sort_ext")]);
                if self.panels[self.active].archive_inner().is_none() {
                    list.extend([
                        ("", ""),
                        ("목록 내보내기 CSV", "export_csv"),
                        ("중복 파일 찾기", "find_duplicates"),
                        ("폴더 비교 (반대 패널과)", "compare_folders"),
                        ("작업공간·도구…", "tools"),
                    ]);
                }
                if self.panels[self.active].archive_inner().is_none() {
                    list.extend([("", ""), ("터미널 열기", "terminal"), ("속성", "folder_properties"), ("Windows 메뉴 더 보기", "folder_shell_menu")]);
                }
                list
            } else {
                self.context_items()
            };
            let items: Vec<AnyElement> = entries
                .into_iter()
                .enumerate()
                .map(|(ii, (label, id))| {
                    if id.is_empty() {
                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                    }
                    div()
                        .id(("ctxitem", ii))
                        .px_3()
                        .py(px(3.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover_bg))
                        .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                        .child(self.menu_label(label, id))
                        .into_any_element()
                })
                .collect();
            anchored()
                .position(point(px(x), px(y)))
                .snap_to_window()
                .child(
                    div()
                        .id("context")
                        .occlude()
                        // 창보다 긴 메뉴는 안에서 굴려 본다.
                        .max_h(window.viewport_size().height - px(16.))
                        .overflow_y_scroll()
                        .min_w(px(220.))
                        .flex()
                        .flex_col()
                        .p_1()
                        .rounded(px(10.))
                        .bg(t.menu_bg)
                        .border_1()
                        .border_color(t.border)
                        .shadow_lg()
                        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            this.context_menu = None;
                            cx.notify();
                        }))
                        .children(items),
                )
                .into_any_element()
        });

        let search_overlay = self.search_overlay(window, cx);
        let tools_overlay = self.tools_overlay(window, cx);

        // 미리보기 (오른쪽/아래/끔)
        let preview_panel: Option<AnyElement> = if self.settings.preview && self.settings.preview_side != "off" {
            let a = self.active;
            let entry = self.panels[a]
                .cursor
                .and_then(|i| self.panels[a].entries.get(i).cloned());
            let body: AnyElement = match entry {
                Some(e) if !e.is_dir => {
                    let key = if let Some(inner) = self.panels[a].archive_inner() {
                        format!("zip:{}:{inner}/{}:{}", self.panels[a].path().display(), e.name, self.preview_page)
                    } else {
                        format!("{}:{}", self.panels[a].path().join(&e.name).display(), self.preview_page)
                    };
                    // 렌더 중에는 읽지 않는다. 백그라운드에서 읽고 티켓으로 낡은 결과를 버린다.
                    let ready = self.preview_cache.as_ref().is_some_and(|(k, _)| k == &key);
                    if !ready && self.preview_pending.as_deref() != Some(key.as_str()) {
                        self.preview_ticket += 1;
                        let ticket = self.preview_ticket;
                        self.preview_pending = Some(key.clone());
                        let inner = self.panels[a].archive_inner().map(|x| x.to_string());
                        let base = self.panels[a].path().clone();
                        let (name, page) = (e.name.clone(), self.preview_page);
                        cx.spawn(async move |this, cx| {
                            let loaded = cx
                                .background_executor()
                                .spawn(async move {
                                    if let Some(inner) = inner {
                                        let inner_path = if inner.is_empty() { name.clone() } else { format!("{inner}/{name}") };
                                        match archive::read_pw(&base, &inner_path, 8 * 1024 * 1024, ARCHIVE_PW.lock().ok().and_then(|g| g.clone()).as_deref()) {
                                            Ok(bytes) => preview::from_bytes(&name, &bytes),
                                            Err(err) => preview::Preview::None(err),
                                        }
                                    } else {
                                        preview::load_page(&base.join(&name), page)
                                    }
                                })
                                .await;
                            let _ = this.update(cx, |this: &mut App, cx| {
                                if this.preview_ticket == ticket {
                                    this.preview_pending = None;
                                    if let Some((_, old)) = this.preview_cache.take() {
                                        if let Some(path) = old.image_path() {
                                            this.retired_images.push(path.to_path_buf());
                                        }
                                        old.remove_temp();
                                    }
                                    this.preview_cache = Some((key, loaded));
                                    cx.notify();
                                } else {
                                    loaded.remove_temp();
                                }
                            });
                        })
                        .detach();
                    }
                    if !ready {
                        div().text_color(t.muted).child(tx("읽는 중…")).into_any_element()
                    } else {
                    match &self.preview_cache.as_ref().unwrap().1 {
                        preview::Preview::Image(path) => {
                            let path = path.clone();
                            // 비교 그림은 선택 항목에서 바로 찾고 축소본 썸네일로 보인다.
                            let second = if self.settings.compare_preview {
                                let panel = &self.panels[a];
                                let cursor = panel.cursor;
                                let found = panel
                                    .selected
                                    .iter()
                                    .filter(|&&i| Some(i) != cursor)
                                    .filter_map(|&i| panel.entries.get(i))
                                    .find(|other| !other.is_dir && thumbs::is_image(std::path::Path::new(&other.name)))
                                    .map(|other| (panel.path().join(&other.name), other.modified, other.size));
                                found.and_then(|(p, m, size)| self.thumb_path(&p, m, size, 320, cx))
                            } else {
                                None
                            };
                            match second {
                                Some(other) => div().flex().flex_row().gap_1()
                                    .child(img(path).max_w(px(160.)).max_h(px(480.)))
                                    .child(img(other).max_w(px(160.)).max_h(px(480.)))
                                    .into_any_element(),
                                None => img(path).max_w(px(320.)).max_h(px(480.)).into_any_element(),
                            }
                        }
                        preview::Preview::Pdf(png, page, total) => div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(img(png.clone()).max_w(px(320.)).max_h(px(440.)).into_any_element())
                            .when(*total > 1, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap_2()
                                        .items_center()
                                        .child(
                                            div()
                                                .id("pdfprev")
                                                .px_2()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(t.hover_bg))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.preview_page = this.preview_page.saturating_sub(1);
                                                    cx.notify();
                                                }))
                                                .child(tx("◀ 이전")),
                                        )
                                        .child(tf!("{} / {}쪽", page + 1, total))
                                        .child(
                                            div()
                                                .id("pdfnext")
                                                .px_2()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(t.hover_bg))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.preview_page += 1;
                                                    cx.notify();
                                                }))
                                                .child(tx("다음 ▶")),
                                        ),
                                )
                            })
                            .into_any_element(),
                        preview::Preview::Doc(blocks) => doc_element(blocks, &t, "previewdoc"),
                        preview::Preview::Text(text) => div()
                            .id("previewtext")
                            .overflow_y_scroll()
                            .text_sm()
                            .child(text.clone())
                            .into_any_element(),
                        preview::Preview::None(msg) => {
                            div().text_color(t.muted).child(msg.clone()).into_any_element()
                        }
                    }
                    }
                }
                Some(e) => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .p_4()
                    .text_color(t.muted)
                    .child(ui_panel::icon(winicons::Kind::Folder, 32.))
                    .child(tf!("{}\n폴더는 미리보기가 없습니다", e.name))
                    .into_any_element(),
                None => div().text_color(t.muted).child(tx("파일을 선택하세요")).into_any_element(),
            };
            let bottom_side = self.settings.preview_side == "bottom";
            Some(
                div()
                    .when(bottom_side, |d| d.h(px(240.)).border_t_1())
                    .when(!bottom_side, |d| d.w(px(PREVIEW_WIDTH)).border_l_1())
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .bg(t.panel_bg)
                    .border_color(t.border)
                    .child(div().px_3().py_2().bg(t.header_bg).text_color(t.muted).child(if self.settings.compare_preview { tx("미리보기 (비교: 2개 선택 시 나란히)") } else { tx("미리보기") }))
                    .child(div().flex_1().p_2().overflow_hidden().child(body))
                    .into_any_element(),
            )
        } else {
            None
        };

        let delete_dialog: Option<AnyElement> = self.confirm_delete.as_ref().map(|(paths, permanent)| {
            let names: Vec<AnyElement> = paths
                .iter()
                .take(8)
                .map(|p| div().child(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).into_any_element())
                .collect();
            let button = |id: &'static str, label: &'static str, danger: bool, cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .px_3()
                    .py_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(danger, |d| d.bg(t.danger).text_color(rgb(0xffffff)).font_weight(FontWeight::SEMIBOLD))
                    .when(!danger, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                    .child(label)
            };
            // 뒤의 목록은 눌리지 않는다.
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(460.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_1()
                        .border_color(t.danger)
                        .child(if *permanent {
                            div().text_color(t.danger).child(tf!("{}개를 영구 삭제할까요? 되돌릴 수 없습니다.", paths.len()))
                        } else {
                            div().child(tf!("{}개를 휴지통으로 보낼까요?", paths.len()))
                        })
                        .children(names)
                        .when(paths.len() > 8, |d| d.child(tf!("… 외 {}개", paths.len() - 8)))
                        .child(div().flex().flex_row().justify_between().gap_2().pt_2().child(button("delete_cancel", tx("취소 (Esc)"), false, cx)).child(button("delete_confirmed", if *permanent { tx("영구 삭제 (Enter)") } else { tx("휴지통으로 (Enter)") }, *permanent, cx))),
                )
                .into_any_element()
        });

        let archive_delete_dialog: Option<AnyElement> = self.confirm_archive_delete.as_ref().map(|(_, inners)| {
            let names: Vec<AnyElement> = inners
                .iter()
                .take(8)
                .map(|inner| div().child(inner.rsplit('/').next().unwrap_or(inner).to_string()).into_any_element())
                .collect();
            let button = |id: &'static str, label: &'static str, danger: bool, cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .px_3()
                    .py_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(danger, |d| d.bg(t.danger).text_color(rgb(0xffffff)).font_weight(FontWeight::SEMIBOLD))
                    .when(!danger, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                    .child(label)
            };
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(460.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_1()
                        .border_color(t.danger)
                        .child(
                            div()
                                .text_color(t.danger)
                                .child(tf!("압축 파일 안에서 {}개를 삭제할까요? 휴지통에 보관되지 않고 되돌릴 수 없습니다.", inners.len())),
                        )
                        .children(names)
                        .when(inners.len() > 8, |d| d.child(tf!("… 외 {}개", inners.len() - 8)))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .gap_2()
                                .pt_2()
                                .child(button("archive_delete_cancel", tx("취소 (Esc)"), false, cx))
                                .child(button("archive_delete_confirmed", tx("삭제 (Enter)"), true, cx)),
                        ),
                )
                .into_any_element()
        });

        let zip_dialog: Option<AnyElement> = (self.input_mode == InputMode::ZipName).then(|| {
            let button = |id: &'static str, label: &'static str, cx: &mut Context<Self>| {
                ui_panel::small_button(&t, id).child(label).on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
            };
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(460.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(10.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_1()
                        .border_color(t.border)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tx("R.S AllDir로 압축하기")))
                        .child(div().child(tf!("{}개를 압축합니다", self.input_targets.len())))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(6.))
                                        .bg(t.input_bg)
                                        .border_1()
                                        .border_color(t.accent)
                                        .child(input_line(&self.input, &t)),
                                )
                                .child(".zip"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap_2()
                                .child(button("zip_name_ok", tx("압축하기 (Enter)"), cx))
                                .child(button("zip_name_cancel", tx("취소 (Esc)"), cx)),
                        ),
                )
                .into_any_element()
        });

        let bottom: AnyElement = if !matches!(self.input_mode, InputMode::None | InputMode::Rename | InputMode::Search | InputMode::Path | InputMode::SettingsFind | InputMode::ZipName) {
            let label = match self.input_mode {
                InputMode::Search => tx("검색"),
                InputMode::Rename => tx("이름 변경"),
                InputMode::NewFolder => tx("새 폴더"),
                InputMode::Path => tx("경로"),
                InputMode::ZipName => tx("압축 파일 이름"),
                InputMode::Password => tx("압축 암호"),
                InputMode::BatchRename => tx("일괄 이름 패턴 {name}_{n}"),
                InputMode::WorkspaceName => tx("작업공간 이름"),
                InputMode::ExtColor => tx("확장자 색상 규칙 (예: jpg,png=#e5c07b)"),
                InputMode::None | InputMode::SettingsFind => "",
            };
            div()
                .px_3()
                .py_2()
                .bg(t.input_bg)
                .flex()
                .flex_row()
                .child(format!("{label}: "))
                .child(if self.input_mode == InputMode::Password {
                    div().child(format!("{}▏", "●".repeat(self.input.text.chars().count()))).into_any_element()
                } else {
                    input_line(&self.input, &t)
                })
                .child(tx("  (Enter 확인 · Esc 취소)"))
                .into_any_element()
        } else {
            let index = if !self.settings.index_on {
                tx("색인 꺼짐").to_string()
            } else if self.indexing.is_scanning() {
                tf!("{}개 · 읽는 중", self.indexing.len())
            } else {
                tf!("인덱싱 완료: {}개 파일", self.indexing.len())
            };
            let selected = self.panels[self.active].selected.len();
            let total = self.panels[self.active].entries.len();
            // 왼쪽: 알림이 있으면 알림, 없으면 항목·선택 수. 오른쪽: 색인 상태(흐리게).
            let message = if self.status.is_empty() {
                tf!("{}개", total)
            } else {
                self.status.clone()
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(26.))
                .flex_none()
                .border_t_1()
                .border_color(t.border)
                .text_size(px(12.5))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().text_ellipsis().child(message))
                .when(self.settings.index_on && !self.indexing.is_scanning() && self.indexing.len() >= self.settings.index_limit, |d| {
                    d.child(div().text_color(t.danger).child(tx("(색인 한도에 닿음: 설정 → 검색에서 늘릴 수 있습니다)")))
                })
                .when(selected > 0, |d| {
                    // 선택이 그대로면 용량을 다시 합산하지 않는다.
                    let panel = &self.panels[self.active];
                    let fingerprint = panel.selected.iter().fold(0u64, |acc, &i| acc ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23));
                    let key = (self.active, panel.generation, selected, fingerprint);
                    let bytes = match self.sel_bytes_cache {
                        Some((a, g, n, f, bytes)) if (a, g, n, f) == key => bytes,
                        _ => {
                            let bytes: u64 = panel.selected.iter().filter_map(|&i| panel.entries.get(i)).filter(|e| !e.is_dir).map(|e| e.size).sum();
                            self.sel_bytes_cache = Some((key.0, key.1, key.2, key.3, bytes));
                            bytes
                        }
                    };
                    d.child(div().child(tf!("선택 {}개 · {}", selected, fmt_size(bytes))))
                })
                .when_some(self.free.1, |d, free| d.child(div().text_color(t.muted).child(tf!("남은 공간 {}", fmt_size(free)))))
                .child(div().text_color(t.muted).child(index))
                .into_any_element()
        };

        // IME 입력 핸들러 등록용 캔버스 (보이지 않음)
        let weak = self.weak.clone();
        let focus = self.focus.clone();
        let ime_canvas = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if let Some(entity) = weak.as_ref().and_then(|w| w.upgrade()) {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                }
            },
        )
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w(px(1.))
        .h(px(1.));

        let panel_count = self.panels.len();
        let side = if self.settings.preview && !matches!(self.settings.preview_side.as_str(), "off" | "bottom") { PREVIEW_WIDTH } else { 0. };
        self.panel_width = (f32::from(window.viewport_size().width) - side - 8.) / panel_count.max(1) as f32 - 8.;
        let mut panel_row: Vec<AnyElement> = Vec::new();
        for i in 0..panel_count {
            panel_row.push(ui_panel::render_panel(self, i, cx).into_any_element());
        }
        let preview_bottom = self.settings.preview_side == "bottom";
        let (preview_panel, preview_panel_bottom) = if preview_bottom {
            (None, preview_panel)
        } else {
            (preview_panel, None)
        };
        let settings_overlay = if self.show_settings {
            Some(self.render_settings(f32::from(window.viewport_size().width), f32::from(window.viewport_size().height), cx))
        } else {
            None
        };

        let path_popup = ui_panel::path_popup(self, cx);

        div()
            .id("root")
            // 일본어·중국어는 그 언어의 글꼴을 써야 글자 간격과 자형이 맞는다.
            .when_some(ui_font(lang::current()), |d, font| d.font_family(font))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_key(event, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _: &MouseDownEvent, _, cx| {
                let a = this.active;
                this.nav(a, netjobs::Nav::Back);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _: &MouseDownEvent, _, cx| {
                let a = this.active;
                this.nav(a, netjobs::Nav::Fwd);
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if event.modifiers.control {
                    let dy = match event.delta {
                        ScrollDelta::Pixels(p) => f32::from(p.y),
                        ScrollDelta::Lines(l) => l.y,
                    };
                    if dy != 0. {
                        this.settings.zoom_view(dy > 0.);
                        this.save_settings();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((column, from, width)) = this.resizing {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.settings.col_widths[column] = (width + from - f32::from(event.position.x)).clamp(40., 400.) as u32;
                    } else {
                        this.resizing = None;
                        this.save_settings();
                    }
                    cx.notify();
                }
                if this.band.is_some() {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.move_band(event.position);
                    } else {
                        this.band = None;
                        BAND_ACTIVE.store(false, Ordering::SeqCst);
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| {
                this.row_pressed = false;
                if this.resizing.take().is_some() {
                    this.save_settings();
                }
                BAND_ACTIVE.store(false, Ordering::SeqCst);
                if let Some(band) = this.band.take() {
                    // 움직이지 않고 떼면 줄을 한 번 누른 것이다(이름 칸이 아닌 곳도 탐색기처럼 선택된다).
                    if !band.moved {
                        if let Some(i) = band.row {
                            this.click(band.panel, i, 1, band.mods, cx);
                        }
                    }
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(crate::settings::font_px()))
            .child(div().flex().flex_row().items_center().h(px(MENU_H)).flex_shrink_0().px_1().children(menu_bar))
            .child(search_row)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .gap_2()
                    .p_2()
                    .overflow_hidden()
                    .children(panel_row)
                    .when_some(if preview_bottom { None } else { preview_panel }, |d, p| d.child(p)),
            )
            .when_some(if preview_bottom { preview_panel_bottom } else { None }, |d, p| d.child(p))
            .child(bottom)
            .child(ime_canvas)
            .when_some(self.band_overlay(), |d, p| d.child(p))
            .when_some(context, |d, p| d.child(p))
            .when_some(path_popup, |d, p| d.child(p))
            .when_some(settings_overlay, |d, p| d.child(p))
            .when_some(search_overlay, |d, p| d.child(p))
            .when_some(tools_overlay, |d, p| d.child(p))
            .when_some(delete_dialog, |d, p| d.child(p))
            .when_some(archive_delete_dialog, |d, p| d.child(p))
            .when_some(zip_dialog, |d, p| d.child(p))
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
                    lang::set_current(lang::Lang::parse(&settings.language));
                    settings::FONT_SIZE.store(settings.font_size, Ordering::Relaxed);
                    let shortcuts0 = settings.shortcuts.clone();
                    let home = std::env::var("USERPROFILE")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| PathBuf::from("."));
                    let first = if settings.start_in == "home" { home.clone() } else { mypc::path() };
                    let mut panels = vec![Panel::new(first.clone()), Panel::new(first)];
                    for p in &mut panels {
                        p.reload(settings.show_hidden, &settings.sort);
                    }
                    let (dir_size_tx, dir_size_rx) = std::sync::mpsc::channel();
                    let mut app = App {
                        theme: Theme::load(),
                        settings,
                        panels,
                        active: 0,
                        status: String::new(),
                        focus,
                        weak: None,
                        open_menu: None,
                        open_submenu: None,
                        typeahead: (String::new(), std::time::Instant::now()),
                        band: None,
                        resizing: None,
                        session_saved: String::new(),
                        free: (PathBuf::new(), None, std::time::Instant::now()),
                        row_pressed: false,
                        on_name_text: false,
                        suppress_click: false,
                        menu_closed: None,
                        ctx_scene: 0,
                        context_menu: None,
                        shell_prepared: None,
                        context_blank: false,
                        path_popup: None,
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
                        preview_page: 0,
                        input_mode: InputMode::None,
                        input: input::TextInput::default(),
                        input_targets: vec![],
                        input_archive: None,
                        job_rx: None,
                        net: None,
                        tools_open: false,
                        tools_title: String::new(),
                        tools_lines: Vec::new(),
                        tools_scroll: gpui::ScrollHandle::new(),
                        tools_cancel: Default::default(),
                        dir_size_running: 0,
                        net_inflight: Default::default(),
                        tools_rx: None,
                        dir_sizes: std::collections::HashMap::new(),
                        dir_size_tx,
                        dir_size_rx,
                        last_paths: Vec::new(),
                        search_rx: None,
                        search_ticket: 0,
                        search_busy: false,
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
                            index_options(&settings::load()),
                        ),
                        update: update::Flow::Idle,
                        window_now: None,
                        panel_width: 470.,
                        place_on_show: start_hidden.then(|| window.window_handle()),
                        window_handle: Some(window.window_handle()),
                        window_saved: None,
                        confirm_delete: None,
                        confirm_archive_delete: None,
                        show_settings: false,
                        settings_page: 0,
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
                        archive_pw: None,
                        pending_archive: None,
                        capture_shortcut: None,
                    };
                    app.apply_theme();
                    let n = app.settings.panel_count;
                    app.set_panel_count(n);
                    if app.settings.start_in == "last" {
                        app.restore_session();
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
    use super::{nearest_in_next_row, zip_stem};
    // `use super::*`는 gpui의 `test` 매크로까지 들여온다.
    use super::{sort_entries, sort_mark, toggled_sort, Entry};

    #[test]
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
        let e = |name: &str, is_dir: bool, size: u64, modified: u64| Entry { name: name.into(), is_dir, size, modified, pc: None };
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
    use super::{Widths, columns, fmt_local, Columns};

    const STD: Widths = Widths { date: 104., kind: 88., size: 68. };
    const ALL: Columns = Columns { date: true, kind: true, size: true };

    #[test]
    fn narrow_panels_drop_type_then_date_then_size() {
        let shown = |width| {
            let c = columns(width, ALL, STD);
            (c.date, c.kind, c.size)
        };
        assert_eq!(shown(470.), (true, true, true));
        assert_eq!(shown(313.), (true, false, true));
        assert_eq!(shown(235.), (false, false, true));
        assert_eq!(shown(150.), (false, false, false));
    }

    #[test]
    fn a_column_switched_off_leaves_room_for_the_others() {
        let c = columns(313., Columns { size: false, ..ALL }, STD);
        assert_eq!((c.date, c.kind, c.size), (true, false, false));
        let c = columns(470., Columns { date: false, ..ALL }, STD);
        assert_eq!((c.date, c.kind, c.size), (false, true, true));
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
