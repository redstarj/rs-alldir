//! 백그라운드 파일 인덱서 (Everything식 즉시 검색용).
//!
//! 홈 디렉터리를 `walkdir`로 순회하면서 경로를 모아 채널로 보낸다.
//! UI 스레드는 채널을 비우고 `App::index`에 쌓는다.
//! 무거운 캐시 디렉터리는 건너뛰고, 심볼릭 링크는 따라가지 않는다.
//!
//! 4단계: `notify`로 홈 디렉터리를 감시해 파일 생성/삭제/이름 변경/이동이
//! 일어나면 `WatchOp`으로 바꿔 인덱스를 실시간 갱신한다. 이벤트는 UI에서
//! 700ms 단위로 묶어서 처리한다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::index_store::Index;
use std::thread;

use crate::index_cache::meta_from;

/// 설정에서 고를 수 있는 색인 상한의 가장 작은 값.
pub const MAX_INDEXED_FILES: usize = 600_000;

/// 인덱서 스레드가 UI로 보내는 메시지.
pub enum IndexMsg {
    /// 경로와 (크기, 수정시간 초, 나노초). 화면 스레드가 디스크를 다시 읽지 않게 함께 보낸다.
    Batch(Vec<(Arc<Path>, (u64, u64, u32))>),
    /// 관리자 확인이 끝나 도우미가 읽기 시작했다. (NTFS 빠른 색인, Windows에서만 보낸다.)
    #[cfg_attr(not(windows), allow(dead_code))]
    ScanStarted,
    /// NTFS 빠른 색인을 못 써서 일반 방식으로 읽는다.
    NtfsFailed,
    /// 색인할 곳을 모두 NTFS 빠른 색인으로 읽었다 (일반 방식으로 돈 곳이 없다).
    FastRead,
    /// 변경 기록으로 다시 읽은 폴더들. 이어 읽을 수 없으면 None (처음부터 읽어야 한다).
    Changes(Option<Box<Delta>>),
    /// 읽기가 끝났다. 몇 개인지는 받는 쪽이 색인에서 센다.
    Done,
}

/// 폴더 목록의 항목 하나.
pub struct Listed {
    pub name: std::ffi::OsString,
    pub is_dir: bool,
    pub meta: (u64, u64, u32),
}

/// 꺼져 있던 동안 바뀐 곳의 지금 모습.
pub struct Delta {
    pub listings: Vec<(PathBuf, Vec<Listed>)>,
    /// 새 이름·새 자리를 얻은 폴더 (안을 통째로 다시 읽는다).
    pub moved: Vec<PathBuf>,
    pub cursors: Vec<crate::usn::Cursor>,
}

/// 색인 범위: 홈과 고른 드라이브, 제외 목록.
#[derive(Clone)]
pub struct Scope {
    pub home: PathBuf,
    pub drives: Vec<PathBuf>,
    pub rules: Vec<String>,
    /// 전체 읽기가 권한과 상관없이 모든 폴더를 보는지 (NTFS 빠른 색인).
    pub all_readable: bool,
}

/// `root`에서 `dir`까지 목록을 읽으며 내려갈 수 있는지. 일반 방식의 전체 읽기는 목록을 못 읽는
/// 폴더 아래로는 들어가지 못한다 (예: `WindowsApps`는 거부되지만 그 안의 패키지는 열린다).
fn reachable(dir: &Path, root: &Path, mut listable: impl FnMut(&Path) -> bool) -> bool {
    dir.ancestors().take_while(|a| *a != root).all(&mut listable)
}

impl Scope {
    fn root_of<'a>(&'a self, path: &Path) -> &'a Path {
        self.drives.iter().find(|r| path.starts_with(r) && !path.starts_with(&self.home)).map_or(&self.home, |r| r)
    }

    /// 색인에 들어 있어야 하는 항목인지. 전체 읽기와 같은 규칙이다.
    fn wants(&self, path: &Path, is_dir: bool) -> bool {
        // 드라이브를 읽을 때 홈은 건너뛰지만, 홈 자체는 색인에 있다.
        if path == self.home {
            return true;
        }
        // 건너뛰는 이름은 폴더에만 해당한다. 파일은 깊이만 본다.
        let ranged = if is_dir { path.to_path_buf() } else { path.with_file_name("_") };
        is_watched(&self.home, &self.drives, &ranged) && !excluded(&self.rules, self.root_of(path), path)
    }

    /// 안의 항목이 색인되는 폴더인지.
    fn lists(&self, dir: &Path) -> bool {
        dir == self.home || self.drives.iter().any(|d| d == dir) || self.wants(dir, true)
    }

    /// 파일 번호에서 얻은 경로의 맨 앞을 설정에 적힌 글자 그대로로 바꾼다 (대소문자가 다르면 다른 항목이 된다).
    fn respell(&self, path: &Path) -> PathBuf {
        let text = path.to_string_lossy();
        for root in std::iter::once(&self.home).chain(&self.drives) {
            let root_text = root.to_string_lossy();
            let n = root_text.len();
            if text.len() >= n && text.is_char_boundary(n) && text[..n].eq_ignore_ascii_case(&root_text) && (root_text.ends_with('\\') || text[n..].is_empty() || text[n..].starts_with('\\')) {
                return PathBuf::from(format!("{root_text}{}", &text[n..]));
            }
        }
        path.to_path_buf()
    }

    /// 폴더의 지금 목록. 다 읽지 못하면 None: 그 폴더는 건드리지 않는다.
    fn list(&self, dir: &Path) -> Option<Vec<Listed>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).ok()? {
            let entry = entry.ok()?;
            let is_dir = entry.file_type().ok()?.is_dir();
            if self.wants(&dir.join(entry.file_name()), is_dir) {
                let meta = entry.metadata().ok().and_then(|m| meta_from(&m)).unwrap_or((0, 0, 0));
                found.push(Listed { name: entry.file_name(), is_dir, meta });
            }
        }
        Some(found)
    }
}

/// 변경 기록을 읽어 바뀐 폴더의 지금 목록을 보낸다. 관리자 권한은 쓰지 않는다.
pub fn start_catch_up(scope: Scope, from: Vec<crate::usn::Cursor>) -> Receiver<IndexMsg> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        lower_priority();
        let delta = crate::usn::changes(&from).map(|changes| {
            let listings = changes
                .listings
                .iter()
                .map(|dir| scope.respell(dir))
                .filter(|dir| scope.lists(dir))
                .filter(|dir| scope.all_readable || reachable(dir, scope.root_of(dir), |a| std::fs::read_dir(a).is_ok()))
                .filter_map(|dir| scope.list(&dir).map(|items| (dir, items)))
                .collect();
            let moved = changes.moved.iter().map(|dir| scope.respell(dir)).collect();
            Box::new(Delta { listings, moved, cursors: changes.cursors })
        });
        let _ = tx.send(IndexMsg::Changes(delta));
    });
    rx
}

/// 새로 생긴(옮겨 온) 폴더들 안을 읽는다.
pub fn start_walk(scope: Scope, dirs: Vec<PathBuf>) -> Receiver<IndexMsg> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        lower_priority();
        let mut batch = Vec::with_capacity(512);
        for dir in dirs {
            if scope.wants(&dir, true) {
                let meta = std::fs::metadata(&dir).ok().and_then(|m| meta_from(&m)).unwrap_or((0, 0, 0));
                batch.push((Arc::from(dir.as_path()), meta));
            }
            let walker = walkdir::WalkDir::new(&dir)
                .follow_links(false)
                .min_depth(1)
                .into_iter()
                .filter_entry(|e| scope.wants(e.path(), e.file_type().is_dir()));
            for entry in walker.flatten() {
                let meta = entry.metadata().ok().and_then(|m| meta_from(&m)).unwrap_or((0, 0, 0));
                batch.push((Arc::from(entry.path()), meta));
                if batch.len() >= 512 && tx.send(IndexMsg::Batch(std::mem::take(&mut batch))).is_err() {
                    return;
                }
            }
        }
        if !batch.is_empty() {
            let _ = tx.send(IndexMsg::Batch(batch));
        }
        let _ = tx.send(IndexMsg::Done);
    });
    rx
}

/// 다시 읽은 목록에 색인을 맞춘다. (안을 더 읽어야 하는 새 폴더, 색인이 달라졌는지)를 돌려준다.
pub fn reconcile(index: &mut Index, delta: &Delta) -> (Vec<PathBuf>, bool) {
    let dirs: HashSet<PathBuf> = delta.listings.iter().map(|(dir, _)| dir.clone()).collect();
    // 옮겨 온 폴더는 먼저 비워서 새 폴더로 다시 읽게 한다. 부모를 못 읽었으면 그대로 둔다.
    let moved: HashSet<PathBuf> = delta.moved.iter().filter(|p| p.parent().is_some_and(|d| dirs.contains(d))).cloned().collect();
    let mut changed = index.remove_under(&moved);
    let mut current = index.children(&dirs);
    let mut gone = HashSet::new();
    for (dir, items) in &delta.listings {
        let now: HashSet<&std::ffi::OsStr> = items.iter().map(|i| i.name.as_os_str()).collect();
        for name in current.get(dir).into_iter().flatten() {
            if !now.contains(name.as_os_str()) {
                gone.insert(dir.join(name));
            }
        }
    }
    changed |= index.remove_under(&gone);
    let mut fresh = Vec::new();
    for (dir, items) in &delta.listings {
        let had: HashSet<std::ffi::OsString> = current.remove(dir).unwrap_or_default().into_iter().collect();
        for item in items.iter().filter(|i| !had.contains(&i.name)) {
            let path = dir.join(&item.name);
            changed |= index.insert(&path, item.meta.0, item.meta.1);
            if item.is_dir {
                fresh.push(path);
            }
        }
    }
    (fresh, changed)
}

pub const SKIP_DIRS: &[&str] = &[
    // 프로그램이 쉬지 않고 쓰는 폴더들: 인덱싱·감시하면 디스크를 계속 읽게 된다.
    "AppData",
    "Application Data",
    "Local Settings",
    ".claude",
    ".npm",
    ".nuget",
    ".gradle",
    ".m2",
    ".vscode",
    ".docker",
    "$RECYCLE.BIN",
    "System Volume Information",
    ".cache",
    ".cargo",
    ".rustup",
    "node_modules",
    ".git",
    "target",
    "__pycache__",
];

pub(crate) fn should_skip(dir_name: &str) -> bool {
    SKIP_DIRS.contains(&dir_name) || dir_name.eq_ignore_ascii_case("$RECYCLE.BIN")
}

/// 경로가 인덱싱 범위 안에 있는지 검사한다.
/// 홈 아래, 깊이 8 이하, 건너뛸 디렉터리(`.cache` 등)를 포함하지 않아야 한다.
pub fn is_indexed_path(home: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    if rel.as_os_str().is_empty() {
        return false; // 홈 자체
    }
    if rel.components().count() > 8 {
        return false;
    }
    for comp in rel.components() {
        if let std::path::Component::Normal(name) = comp {
            if let Some(s) = name.to_str() {
                if should_skip(s) {
                    return false;
                }
            }
        }
    }
    true
}

/// 추가 드라이브 `root` 안에서 색인·감시 범위인지. 홈은 따로 본다. 깊이 12, 맨 위 Windows 폴더 제외.
fn in_drive(home: &Path, root: &Path, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    if rel.as_os_str().is_empty() || path.starts_with(home) || rel.components().count() > 12 {
        return false;
    }
    let mut names = rel.components().filter_map(|c| c.as_os_str().to_str()).peekable();
    if names.peek().is_some_and(|first| first.eq_ignore_ascii_case("Windows")) {
        return false;
    }
    !names.any(should_skip)
}

/// 홈이나 감시 중인 추가 드라이브에서 색인하는 경로인지.
pub fn is_watched(home: &Path, drives: &[PathBuf], path: &Path) -> bool {
    is_indexed_path(home, path) || drives.iter().any(|root| in_drive(home, root, path))
}

/// 실시간 감시를 걸어도 되는 곳인지. USB 메모리는 감시하면 안전 제거가 막히고,
/// 네트워크 드라이브는 멈추거나 알림을 놓칠 수 있어 고정 디스크만 감시한다.
pub fn watchable(root: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        const DRIVE_FIXED: u32 = 3;
        let Some(std::path::Component::Prefix(prefix)) = root.components().next() else {
            return false;
        };
        let drive: Vec<u16> = prefix.as_os_str().encode_wide().chain([b'\\' as u16, 0]).collect();
        // SAFETY: 0으로 끝나는 문자열을 넘긴다.
        root.is_dir() && unsafe { GetDriveTypeW(drive.as_ptr()) } == DRIVE_FIXED
    }
    #[cfg(not(windows))]
    {
        root.is_dir()
    }
}

/// 사용자가 검색에서 빼기로 한 것인지. `rules`의 각 줄은 전체 경로(그 아래 전부)이거나
/// 폴더·파일 이름이다. 이름 규칙은 색인 시작점 `root` 아래에서만 본다. 대소문자는 구분하지 않는다.
pub fn excluded(rules: &[String], root: &Path, path: &Path) -> bool {
    if rules.is_empty() {
        return false;
    }
    let norm = |t: &str| t.to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string();
    let full = norm(&path.to_string_lossy());
    let below = path.strip_prefix(root).unwrap_or(path);
    rules.iter().any(|rule| {
        let r = norm(rule);
        if r.contains(['\\', ':']) {
            full.strip_prefix(&r).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
        } else {
            below.components().any(|c| c.as_os_str().to_string_lossy().to_lowercase() == r)
        }
    })
}

/// 색인하는 동안에도 다른 프로그램이 느려지지 않게 이 스레드의 순위를 낮춘다.
fn lower_priority() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        }
        const BELOW_NORMAL: i32 = -1;
        unsafe { SetThreadPriority(GetCurrentThread(), BELOW_NORMAL) };
    }
}

/// 홈 디렉터리와, 사용자가 더 고른 드라이브의 인덱싱을 시작한다. 홈을 먼저 읽는다.
pub fn start_indexing(home: PathBuf, extras: Vec<PathBuf>, rules: Vec<String>, limit: usize, ntfs: bool) -> Receiver<IndexMsg> {
    let (tx, rx): (Sender<IndexMsg>, Receiver<IndexMsg>) = channel();
    thread::spawn(move || {
        lower_priority();
        let mut batch = Vec::with_capacity(512);
        let mut total: usize = 0;
        // NTFS 빠른 색인: 읽은 곳은 건너뛰고, 못 읽은 곳(NTFS 아님, 권한 거절)만 아래에서 돈다.
        let mut only: Option<Vec<PathBuf>> = None;
        if ntfs {
            let request = crate::mft::Request { home: home.clone(), extras: extras.clone(), rules: rules.clone(), limit };
            match crate::mft::scan(&request, &tx) {
                Ok((sent, skipped)) => {
                    if skipped.is_empty() {
                        let _ = tx.send(IndexMsg::FastRead);
                    }
                    total = sent;
                    only = Some(skipped);
                }
                Err(_) => {
                    let _ = tx.send(IndexMsg::NtfsFailed);
                }
            }
        }
        let roots = std::iter::once((&home, 8, false)).chain(extras.iter().map(|r| (r, 12, true)));
        'roots: for (root, depth, is_drive) in roots {
            if only.as_ref().is_some_and(|list| !list.contains(root)) {
                continue;
            }
            let walker = walkdir::WalkDir::new(root)
                .follow_links(false)
                .max_depth(depth)
                .into_iter()
                .filter_entry(|e| {
                    if e.depth() > 0 && excluded(&rules, root, e.path()) {
                        return false;
                    }
                    if e.depth() == 0 || !e.file_type().is_dir() {
                        return true;
                    }
                    let name = e.file_name().to_str().unwrap_or("");
                    // 홈은 따로 읽었고, 드라이브 맨 위의 Windows 폴더는 색인하지 않는다.
                    let system = is_drive && e.depth() == 1 && name.eq_ignore_ascii_case("Windows");
                    !(should_skip(name) || system || (is_drive && e.path() == home))
                });
            for entry in walker {
                if total >= limit {
                    break 'roots;
                }
                let Ok(entry) = entry else { continue };
                // Windows에서는 폴더를 읽을 때 얻은 정보라 추가 비용이 거의 없다.
                let meta = entry.metadata().ok().and_then(|m| meta_from(&m)).unwrap_or((0, 0, 0));
                batch.push((Arc::from(entry.path()), meta));
                total += 1;
                if batch.len() >= 512 {
                    let chunk = std::mem::take(&mut batch);
                    if tx.send(IndexMsg::Batch(chunk)).is_err() {
                        return;
                    }
                }
            }
        }
        if !batch.is_empty() {
            let _ = tx.send(IndexMsg::Batch(batch));
        }
        let _ = tx.send(IndexMsg::Done);
    });
    rx
}

// ---------------------------------------------------------------------------
// 4단계: 파일 변경 감시 (notify)
// ---------------------------------------------------------------------------

/// 감시 이벤트를 인덱스에 적용할 때 쓰는 연산 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchOp {
    /// 경로(파일이면 그 파일, 폴더면 안의 파일까지)를 인덱스에 추가한다.
    Add(PathBuf),
    /// 경로(폴더면 하위 포함)를 인덱스에서 제거한다.
    Remove(PathBuf),
    /// `from`을 제거하고 `to`를 추가한다 (이름 변경/이동).
    Rename(PathBuf, PathBuf),
}

/// `notify` 이벤트 하나를 인덱스 연산 목록으로 바꾼다.
/// 인덱싱 범위 밖의 경로는 버리고, 접근(Access) 이벤트는 무시한다.
pub fn event_to_ops(home: &Path, drives: &[PathBuf], ev: &notify::Event) -> Vec<WatchOp> {
    use notify::event::{ModifyKind, RenameMode};
    use notify::EventKind;

    let mut ops = Vec::new();
    let paths: Vec<&Path> = ev
        .paths
        .iter()
        .filter(|p| is_watched(home, drives, p))
        .map(|p| p.as_path())
        .collect();
    if paths.is_empty() {
        return ops;
    }
    match &ev.kind {
        EventKind::Create(_) => {
            for p in paths {
                ops.push(WatchOp::Add(p.to_path_buf()));
            }
        }
        EventKind::Remove(_) => {
            for p in paths {
                ops.push(WatchOp::Remove(p.to_path_buf()));
            }
        }
        EventKind::Modify(ModifyKind::Name(mode)) => match mode {
            RenameMode::Both if paths.len() >= 2 => {
                ops.push(WatchOp::Rename(
                    paths[0].to_path_buf(),
                    paths[1].to_path_buf(),
                ));
            }
            RenameMode::From => {
                ops.push(WatchOp::Remove(paths[0].to_path_buf()));
            }
            RenameMode::To => {
                ops.push(WatchOp::Add(paths[0].to_path_buf()));
            }
            // RenameMode::Any: 존재하면 추가, 없으면 제거로 처리한다.
            _ => {
                for p in paths {
                    if p.exists() {
                        ops.push(WatchOp::Add(p.to_path_buf()));
                    } else {
                        ops.push(WatchOp::Remove(p.to_path_buf()));
                    }
                }
            }
        },
        // 내용/메타데이터 변경은 목록(이름)을 바꾸지 않는다. 새 파일은 Create가 따로 오므로,
        // 여기서 디스크를 다시 읽을 이유가 없다 (자주 쓰는 파일 때문에 계속 읽게 된다).
        EventKind::Modify(_) => {}
        _ => {}
    }
    ops
}

/// 감시 이벤트를 앱에 알릴지 판단한다. 인덱스에 영향이 없는 이벤트는 앱을 깨우지 않는다.
pub fn should_forward(home: &Path, drives: &[PathBuf], res: &Result<notify::Event, notify::Error>) -> bool {
    match res {
        Ok(ev) => !event_to_ops(home, drives, ev).is_empty(),
        Err(_) => true,
    }
}

/// 감시 연산들을 색인에 적용한다. (바뀐 게 있는지, 백그라운드에서 안을
/// 읽어야 하는 폴더들)을 돌려준다. 폴더 안 읽기는 화면 스레드에서 하지 않는다.
/// 범위(scope) 밖 경로는 넣지 않는다.
pub fn apply_watch_ops(index: &mut Index, ops: &[WatchOp], scope: &Scope) -> (bool, Vec<PathBuf>) {
    let mut changed = false;
    let mut trees: Vec<PathBuf> = Vec::new();
    // 삭제·이름 변경의 옛 경로는 모아두었다가 한 번만 거른다
    // (한 건마다 전체를 훑으면 느리다). 폴더는 인덱스에 함께 들어 있으므로,
    // 모르는 경로는 하위 항목도 없다.
    let mut removed: HashSet<PathBuf> = HashSet::new();
    let flush = |index: &mut Index, removed: &mut HashSet<PathBuf>, changed: &mut bool| {
        if !removed.is_empty() {
            *changed |= index.remove_under(removed);
            removed.clear();
        }
    };
    for op in ops {
        match op {
            WatchOp::Remove(path) => {
                if index.contains(path) {
                    removed.insert(path.clone());
                }
            }
            WatchOp::Add(path) => {
                // 지우기로 한 자리(또는 그 아래)에 다시 생긴 것이면 먼저 지운다.
                if removed.iter().any(|gone| path.starts_with(gone)) {
                    flush(index, &mut removed, &mut changed);
                }
                changed |= add_one(index, path, scope, &mut trees);
            }
            WatchOp::Rename(from, to) => {
                if index.contains(from) {
                    removed.insert(from.clone());
                }
                if removed.iter().any(|gone| to.starts_with(gone) && gone != from) {
                    flush(index, &mut removed, &mut changed);
                }
                changed |= add_one(index, to, scope, &mut trees);
            }
        }
    }
    flush(index, &mut removed, &mut changed);
    (changed, trees)
}

/// 파일 하나는 바로 넣고, 폴더는 안을 백그라운드에서 읽도록 목록에 올린다.
fn add_one(index: &mut Index, path: &Path, scope: &Scope, trees: &mut Vec<PathBuf>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !scope.wants(path, meta.is_dir()) {
        return false;
    }
    let (size, secs, _) = crate::index_cache::meta_from(&meta).unwrap_or_default();
    let changed = index.insert(path, size, secs);
    if meta.is_dir() && !trees.contains(&path.to_path_buf()) {
        trees.push(path.to_path_buf());
    }
    changed
}

/// 홈(과 고른 드라이브)의 변화를 알려 주는 감시자를 만든다.
pub fn start_watcher(
    home: &Path,
    drives: Arc<Mutex<Vec<PathBuf>>>,
) -> Result<(notify::RecommendedWatcher, Receiver<Result<notify::Event, notify::Error>>), String> {
    use notify::{Config, RecursiveMode, Watcher};
    let (tx, rx) = channel::<Result<notify::Event, notify::Error>>();
    let filter_home = home.to_path_buf();
    let mut watcher = notify::RecommendedWatcher::new(
        move |res| {
            if !should_forward(&filter_home, &drives.lock().unwrap_or_else(|e| e.into_inner()), &res) {
                return;
            }
            let _ = tx.send(res);
        },
        Config::default(),
    )
    .map_err(|e| tf!("파일 감시 시작 실패: {e}"; e))?;
    // Windows는 폴더마다 감시를 걸면 핸들이 상위 폴더의 이름 변경을 막는다.
    // 홈에 재귀 감시 하나만 건다 (범위 밖 이벤트는 `event_to_ops`가 버린다).
    watcher
        .watch(home, RecursiveMode::Recursive)
        .map_err(|e| tf!("파일 감시 시작 실패: {e}"; e))?;
    Ok((watcher, rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn home() -> PathBuf {
        PathBuf::from("/home/user")
    }

    #[test]
    fn indexed_path_filtering() {
        let h = home();
        assert!(is_indexed_path(&h, &h.join("doc.txt")));
        assert!(is_indexed_path(&h, &h.join("a/b/c.txt")));
        assert!(!is_indexed_path(&h, &h)); // 홈 자체
        assert!(!is_indexed_path(&h, &PathBuf::from("/etc/passwd")));
        assert!(!is_indexed_path(&h, &h.join(".cache/x.txt"))); // 건너뛸 폴더
        assert!(!is_indexed_path(&h, &h.join("node_modules/pkg/index.js")));
        // 깊이 9는 범위 밖이다.
        assert!(!is_indexed_path(
            &h,
            &h.join("1/2/3/4/5/6/7/8/9.txt")
        ));
        assert!(is_indexed_path(&h, &h.join("1/2/3/4/5/6/7/8.txt")));
    }

    fn make_event(kind: notify::EventKind, paths: Vec<PathBuf>) -> notify::Event {
        notify::Event {
            kind,
            paths,
            attrs: Default::default(),
        }
    }

    #[test]
    fn event_to_ops_create_remove_rename() {
        use notify::event::{ModifyKind, RenameMode};
        use notify::EventKind;
        let h = home();

        let ev = make_event(EventKind::Create(notify::event::CreateKind::File), vec![h.join("new.txt")]);
        assert_eq!(
            event_to_ops(&h, &[], &ev),
            vec![WatchOp::Add(h.join("new.txt"))]
        );

        let ev = make_event(EventKind::Remove(notify::event::RemoveKind::File), vec![h.join("old.txt")]);
        assert_eq!(
            event_to_ops(&h, &[], &ev),
            vec![WatchOp::Remove(h.join("old.txt"))]
        );

        // 이름 변경(From/To 한 쌍).
        let ev = make_event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            vec![h.join("a.txt"), h.join("b.txt")],
        );
        assert_eq!(
            event_to_ops(&h, &[], &ev),
            vec![WatchOp::Rename(h.join("a.txt"), h.join("b.txt"))]
        );

        // 범위 밖 경로는 버린다.
        let ev = make_event(EventKind::Create(notify::event::CreateKind::File), vec![h.join(".cache/x")]);
        assert!(event_to_ops(&h, &[], &ev).is_empty());

        // 접근 이벤트는 무시한다.
        let ev = make_event(EventKind::Access(notify::event::AccessKind::Open(
            notify::event::AccessMode::Read,
        )), vec![h.join("a.txt")]);
        assert!(event_to_ops(&h, &[], &ev).is_empty());
    }

    #[test]
    fn apply_watch_ops_add_remove_rename() {
        let dir = std::env::temp_dir().join("qh_watch_ops_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "hello").unwrap();

        let mut index = Index::default();
        let scope = Scope { home: std::env::temp_dir(), drives: vec![], rules: vec![], all_readable: false };

        // 추가 (중복 추가는 무시).
        assert!(apply_watch_ops(&mut index, &[WatchOp::Add(a.clone())], &scope).0);
        assert!(!apply_watch_ops(&mut index, &[WatchOp::Add(a.clone())], &scope).0);
        assert_eq!(index.len(), 1);

        // 이름 변경: a → b (b 파일이 실제로 있어야 추가된다).
        fs::rename(&a, &b).unwrap();
        assert!(apply_watch_ops(
            &mut index,
            &[WatchOp::Rename(a.clone(), b.clone())],
            &scope
        ).0);
        assert_eq!(index.paths(), std::slice::from_ref(&b));
        assert!(!index.contains(&a));

        // 제거.
        assert!(apply_watch_ops(&mut index, &[WatchOp::Remove(b.clone())], &scope).0);
        assert!(index.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn watching_does_not_lock_folders_and_still_sees_nested_changes() {
        let home = std::env::temp_dir().join(format!("qh_watch_lock_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("parent").join("child")).unwrap();
        let (_w, rx) = start_watcher(&home, Default::default()).unwrap();

        fs::rename(home.join("parent"), home.join("parent2"))
            .expect("감시 중에도 폴더 이름을 바꿀 수 있어야 한다");

        let nested = home.join("parent2").join("child").join("new.txt");
        fs::write(&nested, "x").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut seen = false;
        while !seen && std::time::Instant::now() < deadline {
            if let Ok(Ok(ev)) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
                seen = ev.paths.iter().any(|p| p == &nested);
            }
        }
        assert!(seen, "하위 폴더의 변경도 알아야 한다");
    }

    #[test]
    fn modifications_are_ignored_because_creation_already_reported_the_file() {
        use notify::event::ModifyKind;
        let home = std::env::temp_dir().join(format!("qh_modify_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("big")).unwrap();
        fs::write(home.join("f.txt"), "x").unwrap();
        let modify = |p: PathBuf| {
            event_to_ops(&home, &[], &make_event(notify::EventKind::Modify(ModifyKind::Any), vec![p]))
        };

        assert!(modify(home.join("big")).is_empty());
        assert!(modify(home.join("f.txt")).is_empty(), "내용이 바뀐 것만으로는 디스크를 다시 읽지 않는다");
    }

    #[test]
    fn app_data_and_other_noisy_folders_are_not_indexed_or_watched() {
        let h = home();
        for noisy in ["AppData/Local/Temp/x.tmp", "AppData/Roaming/Code/log.txt", ".claude/projects/a.jsonl", ".npm/_cacache/x"] {
            assert!(!is_indexed_path(&h, &h.join(noisy)), "{noisy}");
        }
        assert!(is_indexed_path(&h, &h.join("Documents/AppData.txt")), "이름이 비슷한 일반 파일은 그대로");
    }

    #[test]
    fn events_outside_the_indexed_area_are_not_forwarded_so_they_cannot_wake_the_app() {
        let h = home();
        let noisy = make_event(notify::EventKind::Create(notify::event::CreateKind::File), vec![h.join("AppData/Local/x.tmp")]);
        let modify = make_event(notify::EventKind::Modify(notify::event::ModifyKind::Any), vec![h.join("Documents/a.txt")]);
        let real = make_event(notify::EventKind::Create(notify::event::CreateKind::File), vec![h.join("Documents/new.txt")]);
        assert!(!should_forward(&h, &[], &Ok(noisy)));
        assert!(!should_forward(&h, &[], &Ok(modify)));
        assert!(should_forward(&h, &[], &Ok(real)));
        assert!(should_forward(&h, &[], &Err(notify::Error::generic("x"))), "오류는 알려야 한다");
    }

    #[test]
    fn removals_take_descendants_and_keep_what_is_created_again() {
        let dir = std::env::temp_dir().join(format!("qh_remove_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("d")).unwrap();
        fs::write(dir.join("d").join("in.txt"), "x").unwrap();
        fs::write(dir.join("again.txt"), "x").unwrap();
        let mut index = Index::default();
        let scope = Scope { home: std::env::temp_dir(), drives: vec![], rules: vec![], all_readable: false };
        let add = [WatchOp::Add(dir.join("d")), WatchOp::Add(dir.join("again.txt"))];
        let (_, trees) = apply_watch_ops(&mut index, &add, &scope);
        assert_eq!(trees, vec![dir.join("d")], "폴더 안은 백그라운드에서 읽는다");

        let ops = [
            WatchOp::Remove(dir.join("again.txt")),
            WatchOp::Remove(dir.join("d")),
            WatchOp::Remove(dir.join("never-seen")),
            WatchOp::Add(dir.join("again.txt")),
        ];
        assert!(apply_watch_ops(&mut index, &ops, &scope).0);

        assert_eq!(index.paths(), [dir.join("again.txt")]);
    }

    #[cfg(windows)]
    #[test]
    fn extra_drives_are_watched_within_the_indexed_area() {
        let home = PathBuf::from(r"C:\Users\me");
        let drives = [PathBuf::from(r"D:\"), PathBuf::from(r"C:\")];
        for yes in [r"D:\photos\a.jpg", r"C:\work\a.txt", r"C:\Users\me\a.txt"] {
            assert!(is_watched(&home, &drives, Path::new(yes)), "{yes}");
        }
        for no in [r"C:\Windows\System32\a.dll", r"D:\$RECYCLE.BIN\x", r"D:\p\node_modules\a.js", r"E:\a.txt", r"C:\Users\me\AppData\Local\x.tmp", r"D:\"] {
            assert!(!is_watched(&home, &drives, Path::new(no)), "{no}");
        }
        assert!(watchable(&std::env::temp_dir()));
        assert!(!watchable(Path::new(r"\\server\share\")));
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn a_reread_folder_adds_and_drops_entries_and_reports_new_folders() {
        let p = |t: &str| PathBuf::from(t);
        let listed = |name: &str, is_dir: bool| Listed { name: name.into(), is_dir, meta: (1, 2, 0) };
        let mut index: Index = [p(r"C:\a\kept"), p(r"C:\a\deleted"), p(r"C:\a\old"), p(r"C:\a\old\deep"), p(r"C:\a\moved"), p(r"C:\a\moved\stale"), p(r"C:\b\other")]
            .into_iter()
            .collect();
        let delta = Delta {
            listings: vec![(p(r"C:\a"), vec![listed("kept", false), listed("new", false), listed("folder", true), listed("moved", true)])],
            moved: vec![p(r"C:\a\moved"), p(r"C:\b\other")],
            cursors: vec![],
        };
        let (fresh, changed) = reconcile(&mut index, &delta);
        assert!(changed);
        assert_eq!(fresh, [p(r"C:\a\folder"), p(r"C:\a\moved")]);
        let mut got = index.paths();
        got.sort();
        assert_eq!(got, [p(r"C:\a\folder"), p(r"C:\a\kept"), p(r"C:\a\moved"), p(r"C:\a\new"), p(r"C:\b\other")]);
        assert!(reconcile(&mut index, &delta).0.iter().all(|d| d.ends_with("moved")), "다시 맞춰도 같다");
        assert_eq!(index.len(), 5);
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn the_reread_uses_the_same_rules_as_the_full_scan() {
        let scope = Scope { home: r"C:\Users\Me".into(), drives: vec![r"C:\".into()], rules: vec!["secret".into()], all_readable: false };
        let wants = |t: &str, dir| scope.wants(Path::new(t), dir);
        assert!(wants(r"C:\Users\Me", true), "드라이브를 읽을 때 건너뛰는 홈도 색인에는 있다");
        assert!(wants(r"C:\Users\Me\a.txt", false) && wants(r"C:\data\x", false));
        assert!(!wants(r"C:\Windows", true) && !wants(r"C:\Users\Me\AppData", true));
        assert!(wants(r"C:\Users\Me\AppData", false), "같은 이름의 파일은 남긴다");
        assert!(!wants(r"C:\data\secret\x", false) && !wants(r"D:\x", false));
        assert!(scope.lists(Path::new(r"C:\")) && scope.lists(Path::new(r"C:\Users")) && !scope.lists(Path::new(r"C:\Windows")));
        assert_eq!(scope.respell(Path::new(r"c:\users\me\Doc")), PathBuf::from(r"C:\Users\Me\Doc"));
        assert_eq!(scope.respell(Path::new(r"c:\data")), PathBuf::from(r"C:\data"));
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn a_folder_behind_an_unlistable_one_is_out_of_reach() {
        let root = Path::new(r"C:\");
        let listable = |dir: &Path| dir != Path::new(r"C:\apps");
        assert!(reachable(Path::new(r"C:\data\x"), root, listable));
        assert!(!reachable(Path::new(r"C:\apps\package"), root, listable));
        assert!(!reachable(Path::new(r"C:\apps\package\deep"), root, listable));
        assert!(reachable(root, root, |_| false), "시작점은 따지지 않는다");
    }
}
