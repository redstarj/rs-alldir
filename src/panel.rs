//! 패널 데이터(Entry·Tab·Panel)와 정렬. main.rs에서 분리했다.

use crate::lang::tx;
use crate::{archive, mypc, network, ARCHIVE_PW};
use gpui::{ScrollStrategy, UniformListScrollHandle};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) is_dir: bool,
    pub(crate) size: u64,
    pub(crate) modified: u64, // 유닉스 초
    /// 내 PC 화면의 줄이면 표시 정보. 이때 `name`은 전체 경로다.
    pub(crate) pc: Option<mypc::Item>,
}

#[derive(Clone)]
pub(crate) struct Tab {
    pub(crate) path: PathBuf,
    /// 압축 파일 안이면 (zip 경로, 내부 폴더). path는 zip 파일 경로.
    pub(crate) archive_inner: Option<String>,
    pub(crate) back: Vec<(PathBuf, Option<String>)>,
    pub(crate) fwd: Vec<(PathBuf, Option<String>)>,
}

pub(crate) struct Panel {
    pub(crate) tabs: Vec<Tab>,
    pub(crate) tab: usize,
    pub(crate) entries: Vec<Entry>,
    pub(crate) cursor: Option<usize>,
    pub(crate) selected: HashSet<usize>,
    pub(crate) anchor: Option<usize>,
    pub(crate) scroll: UniformListScrollHandle,
    /// 아이콘 보기에서 한 줄에 몇 칸인지와 칸 크기. 그릴 때 맞춘다.
    /// (격자도 행 단위 uniform_list라 스크롤은 `scroll` 하나를 나눠 쓴다.)
    pub(crate) grid_cols: usize,
    pub(crate) grid_tile: (f32, f32),
    /// 지금 격자로 그리는 중인지. 그릴 때 맞춘다.
    pub(crate) grid_mode: bool,
    /// 목록을 다시 읽을 때마다 는다. 선택 용량 캐시가 낡았는지 가른다.
    pub(crate) generation: u64,
    /// 열 머리글로 고른 정렬. 비어 있으면 설정의 기본 정렬.
    pub(crate) sort: String,
    /// ".." 줄을 그릴지. 설정에서 가져와 그릴 때 맞춘다.
    pub(crate) show_parent: bool,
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

pub(crate) fn sort_entries(entries: &mut [Entry], sort: &str) {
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
pub(crate) fn toggled_sort(current: &str, key: &str) -> String {
    if current == key { format!("{key}_desc") } else { key.to_string() }
}

/// 지금 `key`로 정렬 중이면 오름차순인지.
pub(crate) fn sort_mark(sort: &str, key: &str) -> Option<bool> {
    if sort == key {
        Some(true)
    } else {
        (sort.strip_suffix("_desc") == Some(key)).then_some(false)
    }
}

impl Panel {
    pub(crate) fn new(path: PathBuf) -> Self {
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
    pub(crate) fn effective_sort<'a>(&'a self, default: &'a str) -> &'a str {
        if self.sort.is_empty() { default } else { &self.sort }
    }
    pub(crate) fn path(&self) -> &PathBuf {
        &self.tabs[self.tab].path
    }
    pub(crate) fn archive_inner(&self) -> Option<&str> {
        self.tabs[self.tab].archive_inner.as_deref()
    }
    pub(crate) fn is_mypc(&self) -> bool {
        mypc::is(self.path())
    }
    pub(crate) fn display_path(&self) -> String {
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
    /// 목록 맨 위로 굴린다. 이미 맨 위여도 확정한다(strict).
    /// 숨김·".." 줄 토글처럼 맨 위 항목 구성이 바뀌면, 굴린 위치가 남아
    /// 점 폴더처럼 맨 위에 새로 생긴 항목이 화면 밖에 가려질 수 있다.
    pub(crate) fn scroll_to_top(&self) {
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
    }
    /// 그 줄(칸)이 보이게 굴린다. 격자에서는 칸이 든 행으로 굴린다.
    pub(crate) fn reveal(&self, i: usize) {
        let child = i + self.parent_offset();
        let item = if self.grid_mode { child / self.grid_cols.max(1) } else { child };
        self.scroll.scroll_to_item(item, ScrollStrategy::Nearest);
    }
    /// 아이콘 보기에서 위(`down`이 거짓)나 아래 줄의 가장 가까운 칸.
    pub(crate) fn grid_neighbor(&self, i: usize, down: bool) -> Option<usize> {
        let cols = self.grid_cols.max(1);
        let offset = self.parent_offset();
        let place = |n: usize| (((n + offset) % cols) as f32, ((n + offset) / cols) as f32);
        let places: Vec<(f32, f32)> = (0..self.entries.len()).map(place).collect();
        Some(nearest_in_next_row(&places, place(i), down).unwrap_or(i))
    }
    /// 다시 읽지 않고 지금 항목만 다시 정렬한다. 고른 항목·커서는 이름으로 따라간다.
    pub(crate) fn resort(&mut self, sort: &str) {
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
    pub(crate) fn reload(&mut self, show_hidden: bool, sort: &str) {
        self.generation += 1;
        if self.is_mypc() {
            self.entries = mypc::items()
                .into_iter()
                .map(|(path, item)| Entry { name: path.to_string_lossy().into_owned(), is_dir: true, size: item.total, modified: 0, pc: Some(item) })
                .collect();
            self.cursor = if self.entries.is_empty() { None } else { Some(0) };
            self.selected.clear();
            self.anchor = self.cursor;
            self.scroll_to_top();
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
                        drive: mypc::DriveKind::Network,
                    }),
                })
                .collect();
            self.cursor = if self.entries.is_empty() { None } else { Some(0) };
            self.selected.clear();
            self.anchor = self.cursor;
            self.scroll_to_top();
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
        self.scroll_to_top();
    }
    /// 같은 폴더를 다시 읽는다. 고른 항목·커서·스크롤 위치를 지킨다.
    pub(crate) fn refresh(&mut self, show_hidden: bool, sort: &str) {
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
    pub(crate) fn has_parent(&self) -> bool {
        !self.is_mypc()
    }
    /// 목록에서 ".." 줄이 차지하는 칸 수. 숨기면 0이라 커서·선택 계산이 그대로 맞는다.
    pub(crate) fn parent_offset(&self) -> usize {
        usize::from(self.show_parent && self.has_parent())
    }
    pub(crate) fn go(&mut self, path: PathBuf, inner: Option<String>, show_hidden: bool, sort: &str) {
        let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
        if cur.0 != path || cur.1 != inner {
            self.tabs[self.tab].back.push(cur);
            self.tabs[self.tab].fwd.clear();
        }
        self.tabs[self.tab].path = path;
        self.tabs[self.tab].archive_inner = inner;
        self.reload(show_hidden, sort);
    }
    pub(crate) fn go_back(&mut self, show_hidden: bool, sort: &str) {
        if let Some((path, inner)) = self.tabs[self.tab].back.pop() {
            let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
            self.tabs[self.tab].fwd.push(cur);
            self.tabs[self.tab].path = path;
            self.tabs[self.tab].archive_inner = inner;
            self.reload(show_hidden, sort);
        }
    }
    pub(crate) fn go_fwd(&mut self, show_hidden: bool, sort: &str) {
        if let Some((path, inner)) = self.tabs[self.tab].fwd.pop() {
            let cur = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
            self.tabs[self.tab].back.push(cur);
            self.tabs[self.tab].path = path;
            self.tabs[self.tab].archive_inner = inner;
            self.reload(show_hidden, sort);
        }
    }
    /// 위로 가면 닿을 곳. 압축 안이면 None(그쪽 규칙으로 간다).
    /// 문서·다운로드 같은 알려진 폴더에서는 계정 폴더가 아니라 내 PC로 간다.
    pub(crate) fn up_target(&self) -> Option<PathBuf> {
        if self.archive_inner().is_some() || self.is_mypc() {
            return None;
        }
        if mypc::is_known_folder(self.path()) {
            return Some(mypc::path());
        }
        if let Some(up) = network::up(self.path()) {
            return Some(up);
        }
        Some(self.path().parent().map(|p| p.to_path_buf()).unwrap_or_else(mypc::path))
    }
    pub(crate) fn go_up(&mut self, show_hidden: bool, sort: &str) {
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
    pub(crate) fn selected_names(&self) -> Vec<String> {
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
    pub(crate) fn zip_default_name(&self) -> String {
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
    pub(crate) fn selected_paths(&self) -> Vec<PathBuf> {
        // 내 PC와 공유 폴더 목록의 줄은 지우기·옮기기 대상이 되면 안 된다.
        if self.archive_inner().is_some() || self.is_mypc() || network::is_server_path(self.path()) {
            return vec![];
        }
        self.selected_names().iter().map(|n| self.path().join(n)).collect()
    }
}

/// 하나만 골랐으면 그 이름(파일은 확장자를 뺀다), 여럿이면 지금 폴더 이름. 드라이브 뿌리는 드라이브 글자.
pub(crate) fn zip_stem(single: Option<(&str, bool)>, folder: &std::path::Path) -> String {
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
pub(crate) fn nearest_in_next_row(places: &[(f32, f32)], from: (f32, f32), down: bool) -> Option<usize> {
    let beyond = |y: f32| if down { y > from.1 + 1. } else { y < from.1 - 1. };
    let row = places.iter().map(|p| p.1).filter(|&y| beyond(y)).min_by(|a, b| (a - from.1).abs().total_cmp(&(b - from.1).abs()))?;
    places
        .iter()
        .enumerate()
        .filter(|(_, p)| (p.1 - row).abs() <= 1.)
        .min_by(|a, b| (a.1 .0 - from.0).abs().total_cmp(&(b.1 .0 - from.0).abs()))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 숨김 보기 켬 + ".." 줄 끔에서도 점 폴더가 목록에 남아야 한다.
    /// (증상: 두 설정을 그렇게 두면 .git 등이 전부 사라져 보였다.)
    #[test]
    fn hidden_entries_survive_without_parent_row() {
        let dir = std::env::temp_dir().join(format!("rsalldir-panel-hidden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for name in [".git", ".hidden", "normal"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::write(dir.join(".gitignore"), b"x").unwrap();

        let mut panel = Panel::new(dir.clone());
        panel.show_parent = false;
        panel.reload(true, "name");
        let names: Vec<String> = panel.entries.iter().map(|e| e.name.clone()).collect();
        assert_eq!(panel.parent_offset(), 0);
        for want in [".git", ".hidden", ".gitignore", "normal"] {
            assert!(names.iter().any(|n| n == want), "show_hidden=true, show_parent=false인데 {want} 없음: {names:?}");
        }

        // ".." 줄을 켜도 항목 자체는 같고 자리만 한 칸 밀린다.
        panel.show_parent = true;
        panel.reload(true, "name");
        assert_eq!(panel.parent_offset(), 1);
        assert_eq!(panel.entries.len(), names.len());

        // 숨김 보기를 끄면 점 항목만 빠진다.
        panel.show_parent = false;
        panel.reload(false, "name");
        let names: Vec<&str> = panel.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["normal"]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
