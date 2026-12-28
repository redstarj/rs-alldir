//! 패널 데이터(Entry·Tab·Panel)와 정렬. main.rs에서 분리했다.

use crate::lang::tx;
use crate::{archive, mypc, network};
use gpui::{ScrollStrategy, UniformListScrollHandle};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// 폴더 읽기를 화면 스레드에서 기다리는 최대 시간. 이 안에 끝나면 예전처럼 바로 보이고,
/// 넘기면 "읽는 중"으로 두고 백그라운드 결과를 `poll_loading`이 받아 붙인다.
/// (큰 폴더·느린 디스크·깨어나는 USB 하드에서 창이 멈추지 않게 한다.)
const SYNC_BUDGET: Duration = Duration::from_millis(120);

/// 폴더(또는 압축 안) 한 곳을 읽은 결과. 실패하면 화면에 보일 까닭.
type ReadResult = Result<Vec<Entry>, String>;

/// 새로 고침 뒤에도 지킬 것: 고른 이름들, 커서(자리·이름).
pub(crate) struct Keep {
    selected: HashSet<String>,
    cursor: Option<(usize, String)>,
}

/// 백그라운드로 넘어간 읽기.
pub(crate) struct Loading {
    rx: Receiver<ReadResult>,
    path: PathBuf,
    inner: Option<String>,
    sort: String,
    keep: Option<Keep>,
    /// 읽는 동안 또 새로 고침이 오면 끝난 뒤 한 번만 더 읽는다(폴더 감시가 몰아쳐도 끝나게).
    again: Option<(bool, String)>,
    flat: bool,
}

/// 하위 폴더 한 목록 읽기의 진행 숫자. 화면이 읽고, 취소 단추가 멈춘다.
#[derive(Default)]
pub(crate) struct FlatProgress {
    pub(crate) visited: AtomicUsize,
    pub(crate) found: AtomicUsize,
    pub(crate) capped: AtomicBool,
    pub(crate) cancelled: AtomicBool,
}

impl FlatProgress {
    pub(crate) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
    pub(crate) fn snapshot(&self) -> (usize, usize, bool) {
        (
            self.visited.load(Ordering::Relaxed),
            self.found.load(Ordering::Relaxed),
            self.capped.load(Ordering::Relaxed),
        )
    }
}

pub(crate) const FLAT_ENTRY_LIMIT: usize = 20_000;
pub(crate) const FLAT_VISIT_LIMIT: usize = 300_000;

#[derive(Clone, Default)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) is_dir: bool,
    pub(crate) size: u64,
    pub(crate) modified: u64, // 유닉스 초
    pub(crate) created: u64,
    pub(crate) attrs: u32,
    pub(crate) link_target: String,
    pub(crate) label: u8,
    pub(crate) tags: String,
    /// 그룹 머리글 줄이면 참. 파일처럼 고르거나 열면 안 된다.
    pub(crate) group_header: bool,
    /// 내 PC 화면의 줄이면 표시 정보. 이때 `name`은 전체 경로다.
    pub(crate) pc: Option<mypc::Item>,
}

impl Entry {
    pub(crate) fn attrs_text(&self) -> String {
        let mut out = String::new();
        if self.is_dir { out.push('D'); }
        if self.attrs & 0x1 != 0 { out.push('R'); }
        if self.attrs & 0x2 != 0 { out.push('H'); }
        if self.attrs & 0x4 != 0 { out.push('S'); }
        if self.attrs & 0x20 != 0 { out.push('A'); }
        if self.attrs & 0x400 != 0 || !self.link_target.is_empty() { out.push('L'); }
        out
    }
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
    /// 지금 폴더를 읽지 못했으면 그 까닭(권한 없음 등). 빈 폴더 안내 대신 보여 준다.
    pub(crate) error: Option<String>,
    /// 새로 생긴 오류라 상태 줄에 아직 안 알렸는지. 앱이 알린 뒤 끈다.
    pub(crate) error_fresh: bool,
    /// 오래 걸려 백그라운드로 넘긴 읽기.
    pub(crate) loading: Option<Loading>,
    /// 읽기가 끝나면 고를 이름(이동 직후 그 파일을 고르려는데 아직 읽는 중일 때).
    pending_select: Option<String>,
    /// 목록 필터 글(`;`로 여러 개, `*`·`?` 와일드카드, 없으면 이름에 든 글). 다른 폴더로 가면 비운다.
    pub(crate) filter: String,
    /// 필터에 걸러져 지금 안 보이는 항목. 필터를 바꾸거나 풀면 다시 합친다.
    pub(crate) filtered_out: Vec<Entry>,
    /// 필터를 건 곳(경로, 압축 안 폴더). 탭을 바꿔 다른 곳을 읽으면 필터를 푼다.
    filter_at: Option<(PathBuf, Option<String>)>,
    /// 하위 폴더 한 목록 보기의 뿌리. 지금 경로와 같을 때만 켜진 것이다.
    pub(crate) flat_root: Option<PathBuf>,
    /// "" 없음, "date", "kind", "size".
    pub(crate) flat_group: String,
    pub(crate) flat_progress: Option<Arc<FlatProgress>>,
    pub(crate) flat_capped: bool,
    pub(crate) flat_visited: usize,
}

/// `*`·`?` 와일드카드 맞추기. 대소문자는 가리지 않는다.
fn wildcard(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if let Some((sp, sn)) = star {
            p = sp + 1;
            n = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// 필터·패턴 글에 이름이 맞는지. `;`(또는 `,`)로 나눈 것 중 하나라도 맞으면 참.
/// `*`·`?`가 든 조각은 와일드카드로, 아니면 이름에 그 글이 들었는지로 본다. 빈 글은 모두 맞다.
/// 목록 필터를 한 번만 해석한다. 큰 폴더에서는 이름마다 패턴을 다시 나누고
/// 소문자로 바꾸는 비용이 이름 비교보다 커진다.
pub(crate) struct NameMatcher {
    parts: Vec<(String, Option<Vec<char>>)>,
}

impl NameMatcher {
    pub(crate) fn new(pattern: &str) -> Self {
        let parts = pattern
            .split([';', ','])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|part| {
                let part = part.to_lowercase();
                let wild = part.contains(['*', '?']).then(|| part.chars().collect());
                (part, wild)
            })
            .collect();
        Self { parts }
    }

    pub(crate) fn matches(&self, name: &str) -> bool {
        if self.parts.is_empty() {
            return true;
        }
        let lower = name.to_lowercase();
        self.parts.iter().any(|(part, wild)| match wild {
            Some(chars) => wildcard(chars, &lower.chars().collect::<Vec<_>>()),
            None => lower.contains(part),
        })
    }
}

#[cfg(test)]
pub(crate) fn name_matches(pattern: &str, name: &str) -> bool {
    NameMatcher::new(pattern).matches(name)
}

/// 윈도우 숨김·시스템 속성인지. 탐색기처럼 "숨김 파일 보기"가 꺼져 있으면 감춘다.
#[cfg(windows)]
fn hidden_by_attr(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    md.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

#[cfg(not(windows))]
fn hidden_by_attr(_md: &std::fs::Metadata) -> bool {
    false
}

/// 숨길 항목인지: 점(.)으로 시작하는 이름, 또는 숨김·시스템 속성.
pub(crate) fn is_hidden(name: &str, md: Option<&std::fs::Metadata>) -> bool {
    name.starts_with('.') || md.is_some_and(hidden_by_attr)
}

/// 폴더를 못 읽은 까닭을 화면 문구로. 권한·없는 폴더는 짧게, 나머지는 OS 문구를 붙인다.
fn describe_read_error(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => tx("이 폴더를 열 권한이 없습니다").to_string(),
        std::io::ErrorKind::NotFound => tx("폴더를 찾을 수 없습니다").to_string(),
        _ => {
            let e = e.to_string();
            tf!("폴더를 읽지 못했습니다: {e}"; e)
        }
    }
}

fn unix_secs(time: std::io::Result<std::time::SystemTime>) -> u64 {
    time.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn attrs_of(md: Option<&std::fs::Metadata>, _name: &str, link_target: &str) -> u32 {
    #[cfg(windows)]
    let mut attrs = {
        use std::os::windows::fs::MetadataExt;
        md.map(|m| m.file_attributes()).unwrap_or(0)
    };
    #[cfg(not(windows))]
    let mut attrs = {
        let mut value = 0;
        if md.is_some_and(|m| m.permissions().readonly()) { value |= 0x1; }
        if _name.starts_with('.') { value |= 0x2; }
        value
    };
    if !link_target.is_empty() {
        attrs |= 0x400;
    }
    attrs
}

fn make_entry(full: &std::path::Path, name: String, md: Option<std::fs::Metadata>, is_dir: bool, is_link: bool) -> Entry {
    // 일반 파일마다 read_link를 부르면 큰 폴더에서 시스템 호출만 수만 번 늘어난다.
    let link_target = if is_link {
        std::fs::read_link(full).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        String::new()
    };
    let record = crate::classify::lookup_summary(full);
    Entry {
        attrs: attrs_of(md.as_ref(), &name, &link_target),
        name,
        is_dir,
        size: if is_dir { 0 } else { md.as_ref().map(|m| m.len()).unwrap_or(0) },
        modified: md.as_ref().map(|m| unix_secs(m.modified())).unwrap_or(0),
        created: md.as_ref().map(|m| unix_secs(m.created())).unwrap_or(0),
        link_target,
        label: record.as_ref().map_or(0, |r| r.0),
        tags: record.map(|r| r.1).unwrap_or_default(),
        group_header: false,
        pc: None,
    }
}

/// 실제 폴더 하나를 읽는다 (백그라운드 스레드에서 부른다).
fn read_folder(path: &std::path::Path, show_hidden: bool) -> ReadResult {
    let rd = std::fs::read_dir(path).map_err(|e| describe_read_error(&e))?;
    Ok(rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let md = e.metadata().ok();
            if !show_hidden && is_hidden(&name, md.as_ref()) {
                return None;
            }
            // DirEntry::file_type는 링크를 따라가지 않는다. 링크일 때만 대상을 확인해
            // 정션·심볼릭 링크 폴더를 폴더로 잡고, 일반 파일마다 stat을 또 부르지 않는다.
            let kind = e.file_type().ok();
            let is_link = kind.as_ref().is_some_and(|k| k.is_symlink());
            let is_dir = kind.as_ref().is_some_and(|k| k.is_dir()) || (is_link && e.path().is_dir());
            Some(make_entry(&e.path(), name, md, is_dir, is_link))
        })
        .collect())
}

/// 현재 폴더 아래를 한 목록으로 펼친다. 링크 폴더는 따라가지 않아 순환을 막는다.
fn read_flat(root: &std::path::Path, show_hidden: bool, progress: Arc<FlatProgress>) -> ReadResult {
    let mut entries = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if progress.cancelled.load(Ordering::Relaxed) {
            break;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) => {
                if dir == root {
                    return Err(describe_read_error(&e));
                }
                continue;
            }
        };
        for item in rd.filter_map(|e| e.ok()) {
            visited += 1;
            if visited % 256 == 0 {
                progress.visited.store(visited, Ordering::Relaxed);
                progress.found.store(entries.len(), Ordering::Relaxed);
                if progress.cancelled.load(Ordering::Relaxed) {
                    break;
                }
            }
            if visited > FLAT_VISIT_LIMIT || entries.len() >= FLAT_ENTRY_LIMIT {
                progress.capped.store(true, Ordering::Relaxed);
                progress.visited.store(visited, Ordering::Relaxed);
                progress.found.store(entries.len(), Ordering::Relaxed);
                return Ok(entries);
            }
            let name = item.file_name().to_string_lossy().into_owned();
            let md = item.metadata().ok();
            if !show_hidden && is_hidden(&name, md.as_ref()) {
                continue;
            }
            let kind = item.file_type().ok();
            let real_dir = kind.as_ref().is_some_and(|t| t.is_dir());
            let is_link = kind.as_ref().is_some_and(|t| t.is_symlink());
            let is_dir = real_dir || (is_link && item.path().is_dir());
            let relative = item.path().strip_prefix(root).unwrap_or(&item.path()).to_string_lossy().into_owned();
            entries.push(make_entry(&item.path(), relative, md, is_dir, is_link));
            if real_dir {
                stack.push(item.path());
            }
        }
    }
    progress.visited.store(visited, Ordering::Relaxed);
    progress.found.store(entries.len(), Ordering::Relaxed);
    Ok(entries)
}

fn group_bucket(entry: &Entry, group: &str, now: u64) -> (usize, &'static str) {
    match group {
        "date" => {
            if entry.modified == 0 {
                (5, "날짜 없음")
            } else {
                let age = now.saturating_sub(entry.modified);
                if age < 86_400 { (0, "오늘") }
                else if age < 7 * 86_400 { (1, "최근 7일") }
                else if age < 30 * 86_400 { (2, "최근 30일") }
                else if age < 365 * 86_400 { (3, "최근 1년") }
                else { (4, "이전") }
            }
        }
        "size" => {
            if entry.is_dir { (0, "폴더") }
            else if entry.size < 1024 * 1024 { (1, "1MB 미만") }
            else if entry.size < 10 * 1024 * 1024 { (2, "1~10MB") }
            else if entry.size < 100 * 1024 * 1024 { (3, "10~100MB") }
            else if entry.size < 1024 * 1024 * 1024 { (4, "100MB~1GB") }
            else { (5, "1GB 이상") }
        }
        _ => {
            if entry.is_dir {
                return (0, "폴더");
            }
            let ext = entry.name.rsplit('.').next().unwrap_or("").to_lowercase();
            match ext.as_str() {
                "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "svg" | "ico" => (1, "이미지"),
                "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" => (2, "영상"),
                "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" => (3, "음성"),
                "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "cbz" | "cb7" => (4, "압축"),
                "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "hwp" | "hwpx" | "txt" | "md" => (5, "문서"),
                _ => (6, "기타"),
            }
        }
    }
}

/// 그룹 머리글을 끼워 넣는다. 원래 정렬 순서는 그룹 안에서 그대로 둔다.
pub(crate) fn group_entries(entries: Vec<Entry>, group: &str) -> Vec<Entry> {
    if group.is_empty() {
        return entries.into_iter().filter(|e| !e.group_header).collect();
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut real: Vec<Entry> = entries.into_iter().filter(|e| !e.group_header).collect();
    // sort_by_key는 비교마다 키를 다시 만든다. 날짜·확장자 계산은 항목마다 한 번만 한다.
    real.sort_by_cached_key(|e| group_bucket(e, group, now).0);
    let mut out = Vec::with_capacity(real.len() + 8);
    let mut last = None;
    for entry in real {
        let (bucket, label) = group_bucket(&entry, group, now);
        if last != Some(bucket) {
            out.push(Entry { name: label.to_string(), group_header: true, ..Default::default() });
            last = Some(bucket);
        }
        out.push(entry);
    }
    out
}

/// 압축 파일 안 한 폴더를 읽는다 (백그라운드 스레드에서 부른다).
fn read_archive(path: &std::path::Path, inner: &str, pw: Option<&str>) -> ReadResult {
    archive::list_pw(path, inner, pw)
        .map(|items| items.into_iter().map(|it| Entry { name: it.name, is_dir: it.is_dir, size: it.size, ..Default::default() }).collect())
        .map_err(|e| tf!("압축 파일을 읽지 못했습니다: {e}"; e))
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
        Text(String),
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
            "created" => Primary::Date(e.created),
            "link" => Primary::Text(e.link_target.to_lowercase()),
            "attrs" => Primary::Text(e.attrs_text()),
            "tags" => Primary::Text(e.tags.to_lowercase()),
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
            error: None,
            error_fresh: false,
            loading: None,
            pending_select: None,
            filter: String::new(),
            filtered_out: vec![],
            filter_at: None,
            flat_root: None,
            flat_group: String::new(),
            flat_progress: None,
            flat_capped: false,
            flat_visited: 0,
        }
    }
    /// 아직 백그라운드에서 읽는 중인지.
    pub(crate) fn is_loading(&self) -> bool {
        self.loading.is_some()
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
    /// 아이콘 보기 설정이 켜졌을 때 이 패널을 격자로 그릴지.
    pub(crate) fn draws_grid(&self, icon_view: bool) -> bool {
        icon_view && !self.is_mypc() && self.flat_root.is_none()
    }
    pub(crate) fn is_flat(&self) -> bool {
        self.flat_root.as_ref() == Some(self.path()) && self.archive_inner().is_none()
    }
    pub(crate) fn start_flat(&mut self, group: &str, show_hidden: bool, sort: &str) {
        if self.archive_inner().is_some() || self.is_mypc() || network::is_server_path(self.path()) {
            return;
        }
        if let Some(progress) = &self.flat_progress {
            progress.cancel();
        }
        self.flat_root = Some(self.path().clone());
        self.flat_group = group.to_string();
        self.flat_capped = false;
        self.flat_visited = 0;
        self.filter.clear();
        self.filtered_out.clear();
        self.filter_at = None;
        self.reload(show_hidden, sort);
    }
    pub(crate) fn stop_flat(&mut self, show_hidden: bool, sort: &str) {
        if let Some(progress) = &self.flat_progress {
            progress.cancel();
        }
        self.flat_root = None;
        self.flat_group.clear();
        self.flat_progress = None;
        self.flat_capped = false;
        self.flat_visited = 0;
        self.reload(show_hidden, sort);
    }
    pub(crate) fn cancel_flat(&self) {
        if let Some(progress) = &self.flat_progress {
            progress.cancel();
        }
    }
    pub(crate) fn set_flat_group(&mut self, group: &str, sort: &str) {
        self.flat_group = group.to_string();
        let selected: HashSet<String> = self.selected.iter().filter_map(|&i| self.entries.get(i)).filter(|e| !e.group_header).map(|e| e.name.clone()).collect();
        let cursor = self.cursor.and_then(|i| self.entries.get(i)).filter(|e| !e.group_header).map(|e| e.name.clone());
        let mut real: Vec<Entry> = std::mem::take(&mut self.entries).into_iter().filter(|e| !e.group_header).collect();
        sort_entries(&mut real, self.effective_sort(sort));
        self.entries = group_entries(real, &self.flat_group.clone());
        self.selected = (0..self.entries.len()).filter(|&i| !self.entries[i].group_header && selected.contains(&self.entries[i].name)).collect();
        self.cursor = cursor.and_then(|name| self.entries.iter().position(|e| e.name == name)).or_else(|| self.entries.iter().position(|e| !e.group_header));
        self.anchor = self.cursor;
        self.generation += 1;
        self.scroll_to_top();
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
        let mut real: Vec<Entry> = std::mem::take(&mut self.entries).into_iter().filter(|e| !e.group_header).collect();
        sort_entries(&mut real, sort);
        self.entries = if self.is_flat() { group_entries(real, &self.flat_group.clone()) } else { real };
        self.filtered_out.retain(|e| !e.group_header);
        sort_entries(&mut self.filtered_out, sort);
        self.selected = (0..self.entries.len()).filter(|&i| !self.entries[i].group_header && selected.contains(&self.entries[i].name)).collect();
        self.cursor = cursor.and_then(|name| self.entries.iter().position(|e| e.name == name));
        self.anchor = anchor.and_then(|name| self.entries.iter().position(|e| e.name == name));
        self.generation += 1;
    }
    pub(crate) fn reload(&mut self, show_hidden: bool, sort: &str) {
        self.load(show_hidden, sort, None);
    }
    /// 같은 폴더를 다시 읽는다. 고른 항목·커서·스크롤 위치를 지킨다.
    pub(crate) fn refresh(&mut self, show_hidden: bool, sort: &str) {
        // 같은 곳을 이미 읽는 중이면 새로 시작하지 않고, 끝난 뒤 한 번 더 읽게 적어 둔다.
        let (path, inner) = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
        if let Some(loading) = self.loading.as_mut().filter(|l| l.path == path && l.inner == inner) {
            loading.again = Some((show_hidden, sort.to_string()));
            return;
        }
        let keep = Keep {
            selected: self.selected.iter().filter_map(|&i| self.entries.get(i).map(|e| e.name.clone())).collect(),
            cursor: self.cursor.and_then(|i| self.entries.get(i).map(|e| (i, e.name.clone()))),
        };
        self.load(show_hidden, sort, Some(keep));
    }
    /// 읽기의 공통 길. `keep`이 있으면 새로 고침이라 선택·커서·스크롤을 지킨다.
    fn load(&mut self, show_hidden: bool, sort: &str, keep: Option<Keep>) {
        self.generation += 1;
        // 읽던 것은 버린다(채널을 놓으면 늦게 온 옛 결과는 무시된다).
        self.loading = None;
        let here = (self.path().clone(), self.tabs[self.tab].archive_inner.clone());
        if keep.is_none() || self.filter_at.as_ref() != Some(&here) {
            // 다른 곳으로 가거나 다른 탭을 읽으면 목록 필터는 푼다.
            self.filter.clear();
            self.filtered_out.clear();
            self.filter_at = None;
        }
        if keep.is_none() {
            // 다른 곳으로 가면 앞서 고르려던 이름은 잊는다.
            self.pending_select = None;
            if self.flat_root.as_ref().is_some_and(|root| root != self.path()) || self.archive_inner().is_some() {
                if let Some(progress) = &self.flat_progress {
                    progress.cancel();
                }
                self.flat_root = None;
                self.flat_group.clear();
                self.flat_progress = None;
            }
        }
        if self.is_mypc() {
            let entries = mypc::items()
                .into_iter()
                .map(|(path, item)| Entry { name: path.to_string_lossy().into_owned(), is_dir: true, size: item.total, pc: Some(item), ..Default::default() })
                .collect();
            self.apply(Ok(entries), None, keep);
            return;
        }
        // `\\서버`는 실제 폴더가 아니다. 받아 둔 공유 폴더 목록을 그린다(다시 묻지 않는다).
        if let Some(server) = network::server_of(self.path()) {
            let entries = network::cached(&server)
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
                    ..Default::default()
                })
                .collect();
            self.apply(Ok(entries), None, keep);
            return;
        }
        let path = self.path().clone();
        let inner = self.tabs[self.tab].archive_inner.clone();
        let sort = self.effective_sort(sort).to_string();
        let pw = if inner.is_some() { crate::archive_password(&path) } else { None };
        let flat = self.is_flat();
        let progress = flat.then(|| {
            let progress = Arc::new(FlatProgress::default());
            self.flat_progress = Some(progress.clone());
            progress
        });
        let sync_progress = progress.clone();
        let (sender, rx) = mpsc::channel();
        {
            let (path, inner) = (path.clone(), inner.clone());
            std::thread::spawn(move || {
                let result = match &inner {
                    Some(inner) => read_archive(&path, inner, pw.as_deref()),
                    None if flat => read_flat(&path, show_hidden, progress.unwrap()),
                    None => read_folder(&path, show_hidden),
                };
                let _ = sender.send(result);
            });
        }
        match rx.recv_timeout(SYNC_BUDGET) {
            Ok(result) => {
                if let Some(progress) = &sync_progress {
                    let (visited, _, capped) = progress.snapshot();
                    self.flat_visited = visited;
                    self.flat_capped = capped;
                }
                self.apply(result, Some(&sort), keep)
            }
            Err(RecvTimeoutError::Disconnected) => self.apply(Err(tx("폴더 읽기가 중단되었습니다").to_string()), None, keep),
            Err(RecvTimeoutError::Timeout) => {
                // 오래 걸린다. 다른 폴더로 왔으면 옛 목록을 지우고 "읽는 중"을 보이고,
                // 새로 고침이면 지금 목록을 그대로 둔 채 결과를 기다린다.
                if keep.is_none() {
                    self.entries.clear();
                    self.cursor = None;
                    self.selected.clear();
                    self.anchor = None;
                    self.error = None;
                    self.error_fresh = false;
                    self.scroll_to_top();
                }
                self.loading = Some(Loading { rx, path, inner, sort, keep, again: None, flat });
            }
        }
    }
    /// 읽은 결과를 목록에 붙인다. `sort`가 있으면 정렬한다(내 PC·공유 목록은 받은 순서 그대로).
    fn apply(&mut self, result: ReadResult, sort: Option<&str>, keep: Option<Keep>) {
        match result {
            Ok(mut entries) => {
                entries.retain(|e| !e.group_header);
                if let Some(sort) = sort {
                    sort_entries(&mut entries, sort);
                }
                if self.filter.is_empty() {
                    self.filtered_out.clear();
                } else {
                    let matcher = NameMatcher::new(&self.filter);
                    let (shown, hidden): (Vec<Entry>, Vec<Entry>) = entries.into_iter().partition(|e| matcher.matches(&e.name));
                    entries = shown;
                    self.filtered_out = hidden;
                }
                if self.is_flat() && !self.flat_group.is_empty() {
                    entries = group_entries(entries, &self.flat_group.clone());
                }
                self.entries = entries;
                self.error = None;
                self.error_fresh = false;
            }
            Err(reason) => {
                self.entries.clear();
                self.filtered_out.clear();
                // 같은 오류가 새로 고침마다 상태 줄을 덮지 않게, 바뀌었을 때만 알린다.
                self.error_fresh = keep.is_none() || self.error.as_deref() != Some(reason.as_str());
                self.error = Some(reason);
            }
        }
        match keep {
            Some(keep) => {
                self.selected = (0..self.entries.len()).filter(|&i| !self.entries[i].group_header && keep.selected.contains(&self.entries[i].name)).collect();
                if let Some((old, name)) = keep.cursor {
                    self.cursor = self.entries.iter().position(|e| !e.group_header && e.name == name)
                        .or_else(|| self.entries.iter().rposition(|e| !e.group_header).map(|l| old.min(l)))
                        .or_else(|| self.entries.iter().position(|e| !e.group_header));
                } else if self.cursor.is_none_or(|c| c >= self.entries.len() || self.entries.get(c).is_some_and(|e| e.group_header)) {
                    self.cursor = self.entries.iter().position(|e| !e.group_header);
                }
                self.anchor = self.cursor;
            }
            None => {
                self.cursor = self.entries.iter().position(|e| !e.group_header);
                self.selected.clear();
                self.anchor = self.cursor;
                self.scroll_to_top();
            }
        }
        if let Some(name) = self.pending_select.take() {
            self.select_name(&name);
        }
    }
    /// 백그라운드 읽기가 끝났으면 붙인다. 화면을 다시 그려야 하면 true.
    pub(crate) fn poll_loading(&mut self) -> bool {
        let Some(loading) = &self.loading else { return false };
        let result = match loading.rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err(tx("폴더 읽기가 중단되었습니다").to_string()),
        };
        let Some(loading) = self.loading.take() else { return false };
        // 그사이 다른 곳으로 갔으면(채널을 버렸어야 하지만 혹시 몰라) 버린다.
        if loading.path != *self.path() || loading.inner != self.tabs[self.tab].archive_inner {
            return false;
        }
        if loading.flat {
            if let Some(progress) = &self.flat_progress {
                let (visited, _, capped) = progress.snapshot();
                self.flat_visited = visited;
                self.flat_capped = capped;
            }
        }
        self.generation += 1;
        self.apply(result, Some(&loading.sort), loading.keep);
        if let Some((show_hidden, sort)) = loading.again {
            self.refresh(show_hidden, &sort);
        }
        true
    }
    /// 시험용: 백그라운드 읽기가 끝날 때까지 기다린다.
    #[cfg(test)]
    pub(crate) fn wait_for_load(&mut self) {
        while self.loading.is_some() {
            if !self.poll_loading() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    /// 이 이름의 항목을 하나만 고른다. 아직 읽는 중이면 끝난 뒤에 고른다.
    pub(crate) fn select_name(&mut self, name: &str) {
        if self.loading.is_some() {
            self.pending_select = Some(name.to_string());
            return;
        }
        if let Some(pos) = self.entries.iter().position(|e| e.name == name) {
            self.selected.clear();
            self.selected.insert(pos);
            self.cursor = Some(pos);
            self.anchor = Some(pos);
            self.reveal(pos);
        }
    }
    /// 내 PC가 맨 위다. 드라이브의 뿌리에서도 한 단계 위가 있다(내 PC).
    pub(crate) fn has_parent(&self) -> bool {
        !self.is_mypc()
    }
    /// 목록에서 ".." 줄이 차지하는 칸 수. 숨기면 0이라 커서·선택 계산이 그대로 맞는다.
    pub(crate) fn parent_offset(&self) -> usize {
        usize::from(self.show_parent && self.has_parent() && !self.is_flat())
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
    /// 필터를 걸거나 바꾸거나 푼다(빈 글). 다시 읽지 않고 들고 있는 항목만 거른다.
    /// 고른 항목·커서는 이름으로 따라가고, 걸러져 안 보이게 된 것은 고른 것에서 빠진다.
    /// 내 PC·공유 폴더 목록에서는 걸지 않는다(false).
    pub(crate) fn set_filter(&mut self, filter: &str, sort: &str) -> bool {
        let filter = filter.trim();
        if self.is_mypc() || network::is_server_path(self.path()) {
            return false;
        }
        if filter == self.filter {
            return true;
        }
        let selected: HashSet<String> = self.selected.iter().filter_map(|&i| self.entries.get(i).map(|e| e.name.clone())).collect();
        let cursor = self.cursor.and_then(|i| self.entries.get(i).map(|e| e.name.clone()));
        let sort = self.effective_sort(sort).to_string();
        let mut all: Vec<Entry> = std::mem::take(&mut self.entries).into_iter().filter(|e| !e.group_header).collect();
        all.append(&mut self.filtered_out);
        all.retain(|e| !e.group_header);
        sort_entries(&mut all, &sort);
        self.filter = filter.to_string();
        self.filter_at = (!self.filter.is_empty()).then(|| (self.path().clone(), self.tabs[self.tab].archive_inner.clone()));
        if self.filter.is_empty() {
            self.entries = all;
        } else {
            let matcher = NameMatcher::new(filter);
            let (shown, hidden): (Vec<Entry>, Vec<Entry>) = all.into_iter().partition(|e| matcher.matches(&e.name));
            self.entries = shown;
            self.filtered_out = hidden;
        }
        if self.is_flat() && !self.flat_group.is_empty() {
            self.entries = group_entries(std::mem::take(&mut self.entries), &self.flat_group.clone());
        }
        self.selected = (0..self.entries.len()).filter(|&i| !self.entries[i].group_header && selected.contains(&self.entries[i].name)).collect();
        self.cursor = cursor.and_then(|name| self.entries.iter().position(|e| !e.group_header && e.name == name)).or_else(|| self.entries.iter().position(|e| !e.group_header));
        self.anchor = self.cursor;
        self.generation += 1;
        self.scroll_to_top();
        true
    }
    /// 이름이 패턴에 맞는 파일을 고른 것에 더한다(폴더는 빼고). 더한 수.
    pub(crate) fn select_matching(&mut self, pattern: &str) -> usize {
        let matcher = NameMatcher::new(pattern);
        let mut added = 0;
        for (i, e) in self.entries.iter().enumerate() {
            if !e.group_header && !e.is_dir && e.pc.is_none() && matcher.matches(&e.name) && self.selected.insert(i) {
                added += 1;
            }
        }
        if added > 0 && self.cursor.is_none_or(|c| !self.selected.contains(&c)) {
            self.cursor = self.selected.iter().min().copied();
            self.anchor = self.cursor;
        }
        added
    }
    /// 고른 것을 뒤집는다(보이는 항목 안에서).
    pub(crate) fn invert_selection(&mut self) {
        let n = self.entries.len();
        self.selected = (0..n).filter(|i| !self.entries[*i].group_header && !self.selected.contains(i)).collect();
        if let Some(first) = self.selected.iter().min().copied() {
            if self.cursor.is_none_or(|c| !self.selected.contains(&c)) {
                self.cursor = Some(first);
            }
        }
        self.anchor = self.cursor;
    }
    pub(crate) fn selected_names(&self) -> Vec<String> {
        let mut idx: Vec<usize> = if self.selected.is_empty() {
            self.cursor.into_iter().collect()
        } else {
            self.selected.iter().copied().collect()
        };
        idx.sort();
        idx.into_iter()
            .filter_map(|i| self.entries.get(i).filter(|e| !e.group_header).map(|e| e.name.clone()))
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

    /// "내 PC"는 묶음 제목이 있는 줄 목록이라, 아이콘 보기에서도 칸 모양으로 그리지 않는다.
    /// (칸 모양 줄을 세로 목록에 넣으면 드라이브 이름이 왼쪽으로 잘려 나갔다.)
    #[test]
    fn my_pc_is_never_drawn_as_a_grid() {
        assert!(!Panel::new(mypc::path()).draws_grid(true));
        assert!(Panel::new(std::env::temp_dir()).draws_grid(true));
        assert!(!Panel::new(std::env::temp_dir()).draws_grid(false));
    }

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
        panel.wait_for_load();
        let names: Vec<String> = panel.entries.iter().map(|e| e.name.clone()).collect();
        assert_eq!(panel.parent_offset(), 0);
        for want in [".git", ".hidden", ".gitignore", "normal"] {
            assert!(names.iter().any(|n| n == want), "show_hidden=true, show_parent=false인데 {want} 없음: {names:?}");
        }

        // ".." 줄을 켜도 항목 자체는 같고 자리만 한 칸 밀린다.
        panel.show_parent = true;
        panel.reload(true, "name");
        panel.wait_for_load();
        assert_eq!(panel.parent_offset(), 1);
        assert_eq!(panel.entries.len(), names.len());

        // 숨김 보기를 끄면 점 항목만 빠진다.
        panel.show_parent = false;
        panel.reload(false, "name");
        panel.wait_for_load();
        let names: Vec<&str> = panel.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["normal"]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 못 읽는 폴더는 빈 폴더로 보이지 않고 까닭이 남아야 한다.
    #[test]
    fn unreadable_folder_reports_error_instead_of_empty() {
        let dir = std::env::temp_dir().join(format!("rsalldir-panel-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut panel = Panel::new(dir.clone());
        panel.reload(false, "name");
        panel.wait_for_load();
        assert!(panel.entries.is_empty());
        assert!(panel.error.is_some(), "없는 폴더인데 오류가 없음");
        assert!(panel.error_fresh, "처음 난 오류는 상태 줄에 알려야 함");

        // 폴더가 생기면 새로 고침이 오류를 지운다.
        std::fs::create_dir_all(dir.join("a")).unwrap();
        panel.refresh(false, "name");
        panel.wait_for_load();
        assert!(panel.error.is_none());
        assert_eq!(panel.entries.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 이동 직후 고르려는 이름은 읽기가 끝난 뒤에도 골라진다.
    #[test]
    fn filter_patterns() {
        assert!(name_matches("*.jpg", "Photo.JPG"));
        assert!(!name_matches("*.jpg", "photo.jpeg"));
        assert!(name_matches("*.jpg; *.png", "a.png"));
        assert!(name_matches("rep", "Report 2026.docx"));
        assert!(name_matches("a?c*", "abcdef"));
        assert!(!name_matches("a?c", "abcd"));
        assert!(name_matches("  ", "무엇이든"));
        assert!(name_matches("보고*", "보고서.hwp"));
    }

    #[test]
    fn filter_hides_and_restores_entries() {
        let dir = std::env::temp_dir().join(format!("rs-alldir-filter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.jpg", "b.png", "c.jpg", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let mut p = Panel::new(dir.clone());
        p.reload(true, "name");
        p.wait_for_load();
        assert_eq!(p.entries.len(), 4);
        p.selected.insert(p.entries.iter().position(|e| e.name == "c.jpg").unwrap());
        assert!(p.set_filter("*.jpg", "name"));
        let names: Vec<&str> = p.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a.jpg", "c.jpg"]);
        assert_eq!(p.selected_names(), ["c.jpg"], "고른 것은 이름으로 따라간다");
        p.refresh(true, "name");
        p.wait_for_load();
        assert_eq!(p.entries.len(), 2, "새로 고침해도 필터는 남는다");
        p.set_filter("", "name");
        assert_eq!(p.entries.len(), 4);
        assert_eq!(p.selected_names(), ["c.jpg"], "필터를 풀어도 고른 것은 남는다");
        p.selected.clear();
        assert_eq!(p.select_matching("*.png;*.txt"), 2);
        p.invert_selection();
        assert_eq!(p.selected_names(), ["a.jpg", "c.jpg"]);
        p.set_filter("note", "name");
        p.tabs.push(Tab { path: dir.join(".."), archive_inner: None, back: vec![], fwd: vec![] });
        p.tab = 1;
        p.refresh(true, "name");
        p.wait_for_load();
        assert!(p.filter.is_empty(), "다른 탭으로 바꾸면 필터를 푼다");
        p.tab = 0;
        p.set_filter("note", "name");
        p.go(dir.join("..").canonicalize().unwrap(), None, true, "name");
        p.wait_for_load();
        assert!(p.filter.is_empty(), "다른 폴더로 가면 필터를 푼다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flat_view_flattens_groups_and_caps() {
        let dir = std::env::temp_dir().join(format!("rsalldir-flat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("a/one.txt"), b"x").unwrap();
        std::fs::write(dir.join("a/b/two.mp4"), b"xx").unwrap();
        let progress = Arc::new(FlatProgress::default());
        let entries = read_flat(&dir, true, progress.clone()).unwrap();
        assert!(entries.iter().any(|e| e.name.contains("one.txt")));
        assert!(entries.iter().any(|e| e.name.contains("two.mp4")));
        let grouped = group_entries(entries, "kind");
        assert!(grouped.iter().any(|e| e.group_header && e.name == "영상"));
        progress.cancel();
        assert!(read_flat(&dir, true, progress).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn select_name_after_load() {
        let dir = std::env::temp_dir().join(format!("rsalldir-panel-select-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let mut panel = Panel::new(dir.clone());
        panel.reload(false, "name");
        panel.select_name("b.txt");
        panel.wait_for_load();
        let cursor = panel.cursor.and_then(|i| panel.entries.get(i)).map(|e| e.name.as_str());
        assert_eq!(cursor, Some("b.txt"));
        assert_eq!(panel.selected.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
