//! 색인 상태: 캐시 읽기, 백그라운드 스캔, 변경 감시, 저장.
//!
//! 0.17과 같은 모듈과 파일(`index-cache-v1.txt`, `index-drives-v1.txt`,
//! `index-excluded-v1.txt`)을 쓴다. 화면과는 떼어 두고 [`Indexing::drain`]을
//! 주기적으로 부르기만 하면 된다.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::cell::Cell;
use std::sync::{Arc, Mutex, RwLock, RwLockWriteGuard};
use std::time::{Duration, Instant};

use notify::Watcher;

use crate::index_cache::{load_cache, save_cache};
use crate::index_store::Index;
use crate::indexer::{self, IndexMsg, Scope, WatchOp};
use crate::query::Query;
#[cfg(test)]
use crate::search::SearchHit;
use crate::usn::{self, Checkpoint, Cursor};

const DRIVES_FILE: &str = "index-drives-v1.txt";
const EXCLUDED_FILE: &str = "index-excluded-v1.txt";
/// 변경 기록을 어디까지 반영했는지.
const USN_FILE: &str = "index-usn-v1.txt";
/// 한 번에 색인을 받아들이는 데 쓰는 최대 시간 (화면이 멈추지 않게).
const DRAIN_BUDGET: Duration = Duration::from_millis(30);
/// 변경 알림을 모아서 반영하는 간격.
const WATCH_DELAY: Duration = Duration::from_millis(700);
/// 캐시를 다시 저장하는 최소 간격.
const SAVE_INTERVAL: Duration = Duration::from_secs(60);
/// 켜져 있는 동안 변경 기록을 다시 읽는 간격. 저널이 밀려나기 전에 위치를 당겨 둔다.
const CATCH_UP_EVERY: Duration = Duration::from_secs(600);

static WRITING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug)]
pub struct Options {
    pub on: bool,
    pub ntfs: bool,
    pub limit: usize,
}

type Mark = (String, bool, Vec<Cursor>);
type WatchRx = Receiver<Result<notify::Event, notify::Error>>;

pub struct Indexing {
    home: PathBuf,
    cache_file: PathBuf,
    options: Options,
    /// 검색은 백그라운드에서 읽기 잠금으로, 반영은 화면 쪽에서 쓰기 잠금으로 한다.
    /// 화면이 멈추지 않게 반영 쪽은 잠금을 못 잡으면 다음 차례로 미룬다(`drain`).
    index: Arc<RwLock<Index>>,
    /// 읽기 잠금을 못 잡을 때(검색 중) 상태 줄에 쓸 마지막 개수.
    len_cache: Cell<usize>,
    rx: Option<Receiver<IndexMsg>>,
    /// 감시로 생긴 폴더 안을 백그라운드에서 읽는 통로 (전체 읽기와 따로 둔다).
    walk_rx: Option<Receiver<IndexMsg>>,
    /// 읽을 차례를 기다리는 폴더들.
    pending_walks: Vec<PathBuf>,
    watcher: Option<notify::RecommendedWatcher>,
    watch_rx: Option<WatchRx>,
    watch_filter: Arc<Mutex<Vec<PathBuf>>>,
    pub drives: Vec<PathBuf>,
    watched_drives: Vec<PathBuf>,
    pub excluded: Vec<String>,
    pending: Vec<WatchOp>,
    first_event: Option<Instant>,
    dirty: bool,
    last_saved: Instant,
    catch_up_every: Duration,
    last_caught_up: Instant,
    /// 주기적으로 당겨 읽는 중. 화면에는 "읽는 중"으로 보이지 않는다.
    quiet: bool,
    /// NTFS 빠른 색인을 못 써서 일반 방식으로 읽었다.
    pub ntfs_failed: bool,
    /// 지금 색인에 반영된 변경 기록 위치. 전체를 읽는 중이거나 저널이 없으면 None.
    cursors: Option<Vec<Cursor>>,
    /// 지금 색인이 권한과 상관없이 모든 폴더를 본 방식으로 만들어졌는지.
    all_readable: bool,
    /// 읽기가 끝나면 `cursors`가 될 값.
    next_cursors: Option<Vec<Cursor>>,
    /// 상태 줄에 한 번 보여 줄 말.
    pub note: Option<String>,
    /// 시작할 때 캐시를 뒤에서 읽는 중이면 그 결과를 받을 통로.
    starting: Option<Receiver<(Index, bool)>>,
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn stamp(file: &Path) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(file).ok()?;
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_nanos()))
}

/// 캐시를 쓰고 위치 표시를 남긴다. 표시는 먼저 지워서, 쓰다 끊기면 다음에 전체를 읽는다.
fn write_cache(file: &Path, home: &Path, index: &Index, mark: Option<Mark>) {
    // 저장이 겹치면 다른 캐시의 표시가 남을 수 있어 한 번에 하나만 쓴다.
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(file.with_file_name(USN_FILE));
    if save_cache(file, home, index).is_err() {
        return;
    }
    if let Some(mark) = mark {
        write_mark(file, mark);
    }
}

fn write_mark(file: &Path, (scope, all_readable, cursors): Mark) {
    if let Some(cache) = stamp(file) {
        let _ = std::fs::write(file.with_file_name(USN_FILE), Checkpoint { scope, cache, all_readable, cursors }.to_text());
    }
}

impl Indexing {
    /// 캐시를 바로 읽고 시작한다. (시험에서만 쓴다. 화면은 `new_background`.)
    #[cfg(test)]
    pub fn new(home: PathBuf, cache_file: PathBuf, options: Options) -> Self {
        Self::build(home, cache_file, options, false)
    }

    /// 켤 때 화면을 막지 않도록 캐시 읽기와 감시 시작을 뒤에서 한다. 끝나면 `drain`이 이어받는다.
    pub fn new_background(home: PathBuf, cache_file: PathBuf, options: Options) -> Self {
        Self::build(home, cache_file, options, true)
    }

    fn build(home: PathBuf, cache_file: PathBuf, options: Options, background: bool) -> Self {
        let drives = lines(&cache_file.with_file_name(DRIVES_FILE)).into_iter().map(PathBuf::from).collect();
        let excluded = lines(&cache_file.with_file_name(EXCLUDED_FILE));
        let mut this = Self {
            home,
            cache_file,
            options,
            index: Arc::new(RwLock::new(Index::default())),
            len_cache: Cell::new(0),
            rx: None,
            walk_rx: None,
            pending_walks: Vec::new(),
            watcher: None,
            watch_rx: None,
            watch_filter: Default::default(),
            drives,
            watched_drives: vec![],
            excluded,
            pending: vec![],
            first_event: None,
            dirty: false,
            last_saved: Instant::now(),
            catch_up_every: CATCH_UP_EVERY,
            last_caught_up: Instant::now(),
            quiet: false,
            ntfs_failed: false,
            cursors: None,
            next_cursors: None,
            all_readable: false,
            note: None,
            starting: None,
        };
        if this.options.on && background {
            let (tx, rx) = std::sync::mpsc::channel();
            let (cache, home, drives, excluded) = (this.cache_file.clone(), this.home.clone(), this.drives.clone(), this.excluded.clone());
            std::thread::spawn(move || {
                let mut index = Index::default();
                let loaded = load_cache(&cache, &home, |path, size, secs| {
                    let root = drives.iter().find(|r| path.starts_with(r) && !path.starts_with(&home)).map_or(&home, |r| r);
                    if !indexer::excluded(&excluded, root, path) {
                        index.insert(path, size, secs);
                    }
                });
                let _ = tx.send((index, loaded));
            });
            this.starting = Some(rx);
        } else if this.options.on {
            let loaded = this.load();
            this.watch();
            match this.checkpoint().filter(|_| loaded) {
                Some(saved) => {
                    this.all_readable = saved.all_readable;
                    this.catch_up(saved.cursors);
                }
                None => this.scan(),
            }
        }
        this
    }

    fn root_of<'a>(&'a self, path: &Path) -> &'a Path {
        self.drives.iter().find(|r| path.starts_with(r) && !path.starts_with(&self.home)).map_or(&self.home, |r| r)
    }

    fn is_excluded(&self, path: &Path) -> bool {
        indexer::excluded(&self.excluded, self.root_of(path), path)
    }

    fn index_read(&self) -> std::sync::RwLockReadGuard<'_, Index> {
        self.index.read().unwrap_or_else(|e| e.into_inner())
    }

    fn index_write(&self) -> RwLockWriteGuard<'_, Index> {
        self.index.write().unwrap_or_else(|e| e.into_inner())
    }

    /// 백그라운드 검색이 쓸 공유 색인.
    pub fn shared_index(&self) -> Arc<RwLock<Index>> {
        self.index.clone()
    }

    /// 지난번 캐시를 읽어 스캔이 끝나기 전에도 검색할 수 있게 한다.
    fn load(&mut self) -> bool {
        let mut index = Index::default();
        let loaded = load_cache(&self.cache_file, &self.home, |path, size, secs| {
            if !self.is_excluded(path) {
                index.insert(path, size, secs);
            }
        });
        *self.index_write() = index;
        loaded
    }

    fn scope(&self) -> Scope {
        Scope { home: self.home.clone(), drives: self.drives.clone(), rules: self.excluded.clone(), all_readable: self.all_readable }
    }

    /// 무엇을 색인하는지. 하나라도 달라지면 저장해 둔 위치를 쓰지 않는다.
    fn scope_text(&self) -> String {
        let drives: Vec<_> = self.drives.iter().map(|d| d.display().to_string()).collect();
        format!("{}|{}|{}|{}", self.home.display(), drives.join(";"), self.excluded.join(";"), self.options.limit)
    }

    /// 색인하는 곳이 있는 드라이브들 (`C:\`).
    fn volumes(&self) -> Vec<String> {
        let mut volumes: Vec<String> = Vec::new();
        for path in std::iter::once(&self.home).chain(&self.drives) {
            if let Some(std::path::Component::Prefix(prefix)) = path.components().next() {
                let drive = format!("{}\\", prefix.as_os_str().to_string_lossy().to_uppercase());
                if !volumes.contains(&drive) {
                    volumes.push(drive);
                }
            }
        }
        volumes
    }

    /// 지금 캐시와 설정에 맞는 저장된 위치.
    fn checkpoint(&self) -> Option<Checkpoint> {
        let text = std::fs::read_to_string(self.cache_file.with_file_name(USN_FILE)).ok()?;
        let saved = Checkpoint::parse(&text)?;
        let volumes = self.volumes();
        let same = saved.scope == self.scope_text()
            && Some(saved.cache) == stamp(&self.cache_file)
            && saved.cursors.iter().map(|c| &c.drive).eq(volumes.iter());
        same.then_some(saved)
    }

    /// 바뀐 폴더만 다시 읽는다. 다 읽을 때까지 `from`이 그대로 저장할 위치다.
    fn catch_up(&mut self, from: Vec<Cursor>) {
        self.cursors = Some(from.clone());
        self.next_cursors = None;
        self.rx = Some(indexer::start_catch_up(self.scope(), from));
    }

    fn scan(&mut self) {
        let shared = self.index.clone();
        let mut index = shared.write().unwrap_or_else(|e| e.into_inner());
        self.scan_with(&mut index);
    }

    fn scan_with(&mut self, index: &mut Index) {
        self.starting = None;
        // 읽기 전에 위치를 잡아야 읽는 동안의 변화가 다음에 다시 반영된다.
        self.next_cursors = usn::cursors(&self.volumes());
        self.cursors = None;
        self.all_readable = false;
        self.quiet = false;
        index.begin_scan();
        self.ntfs_failed = false;
        self.rx = Some(indexer::start_indexing(
            self.home.clone(),
            self.drives.clone(),
            self.excluded.clone(),
            self.options.limit,
            self.options.ntfs,
        ));
    }

    fn watch(&mut self) {
        match indexer::start_watcher(&self.home, self.watch_filter.clone()) {
            Ok((watcher, rx)) => {
                self.watcher = Some(watcher);
                self.watch_rx = Some(rx);
                self.watched_drives.clear();
                self.sync_drive_watches();
            }
            Err(_) => self.watcher = None,
        }
    }

    /// 색인할 추가 드라이브에 맞춰 감시를 걸거나 푼다.
    fn sync_drive_watches(&mut self) {
        let Some(watcher) = self.watcher.as_mut() else { return };
        let wanted: Vec<PathBuf> = self.drives.iter().filter(|d| indexer::watchable(d)).cloned().collect();
        for gone in self.watched_drives.iter().filter(|d| !wanted.contains(d)) {
            let _ = watcher.unwatch(gone);
        }
        // 감시 스레드가 걸자마자 온 알림을 버리지 않도록 목록을 먼저 알린다.
        *self.watch_filter.lock().unwrap_or_else(|e| e.into_inner()) = wanted.clone();
        let mut now = Vec::new();
        for drive in wanted {
            if self.watched_drives.contains(&drive) || watcher.watch(&drive, notify::RecursiveMode::Recursive).is_ok() {
                now.push(drive);
            }
        }
        self.watched_drives = now;
    }

    /// 설정이 바뀌었을 때. 끄면 메모리를 비우고, 켜거나 바꾸면 다시 읽는다.
    pub fn set_options(&mut self, options: Options) {
        let was_on = self.options.on;
        self.options = options;
        if !self.options.on {
            self.starting = None;
            *self.index_write() = Index::default();
            self.rx = None;
            self.walk_rx = None;
            self.pending_walks.clear();
            self.watcher = None;
            self.watch_rx = None;
            self.pending.clear();
            self.dirty = false;
        } else if was_on {
            self.reindex();
        } else {
            self.load();
            self.watch();
            self.scan();
        }
    }

    pub fn reindex(&mut self) {
        if self.options.on {
            self.sync_drive_watches();
            self.scan();
        }
    }

    /// 드라이브를 색인 대상에 넣거나 뺀다.
    pub fn toggle_drive(&mut self, drive: PathBuf) {
        match self.drives.iter().position(|d| *d == drive) {
            Some(i) => {
                self.drives.remove(i);
            }
            None => self.drives.push(drive),
        }
        let text: String = self.drives.iter().map(|d| format!("{}\n", d.display())).collect();
        self.write_list(DRIVES_FILE, &text);
        self.reindex();
    }

    /// 제외 목록에 넣거나 뺀다.
    pub fn toggle_excluded(&mut self, rule: String) {
        match self.excluded.iter().position(|r| *r == rule) {
            Some(i) => {
                self.excluded.remove(i);
            }
            None => self.excluded.push(rule),
        }
        let text: String = self.excluded.iter().map(|r| format!("{r}\n")).collect();
        self.write_list(EXCLUDED_FILE, &text);
        self.reindex();
    }

    fn write_list(&self, name: &str, text: &str) {
        let file = self.cache_file.with_file_name(name);
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, text);
    }

    /// 스캔과 감시에서 온 것을 색인에 반영한다. 화면을 다시 그려야 하면 true.
    pub fn drain(&mut self) -> bool {
        // 백그라운드 검색이 읽는 중이면 이번 차례는 건너뛴다. 화면이 검색을 기다리면 안 된다.
        let shared = self.index.clone();
        let Ok(mut index) = shared.try_write() else { return false };
        let mut changed = false;
        if let Some(rx) = &self.starting {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                result => {
                    let (loaded_index, loaded) = result.unwrap_or((Index::default(), false));
                    self.starting = None;
                    *index = loaded_index;
                    self.watch();
                    match self.checkpoint().filter(|_| loaded) {
                        Some(saved) => {
                            self.all_readable = saved.all_readable;
                            self.catch_up(saved.cursors);
                        }
                        None => self.scan_with(&mut index),
                    }
                    changed = true;
                }
            }
        }
        let started = Instant::now();
        while let Some(rx) = &self.rx {
            if started.elapsed() > DRAIN_BUDGET {
                break;
            }
            match rx.try_recv() {
                Ok(IndexMsg::Batch(batch)) => {
                    for (path, meta) in batch {
                        changed |= index.insert(&path, meta.0, meta.1);
                    }
                }
                Ok(IndexMsg::ScanStarted) => {}
                Ok(IndexMsg::NtfsFailed) => self.ntfs_failed = true,
                Ok(IndexMsg::FastRead) => self.all_readable = true,
                Ok(IndexMsg::Changes(None)) if self.quiet => {
                    // 쓰는 중에는 확인 창을 띄우지 않는다. 다음 실행 때 전체를 읽는다.
                    self.cursors = None;
                    self.rx = None;
                }
                Ok(IndexMsg::Changes(None)) => {
                    // 기록이 밀려났거나 읽을 수 없다.
                    self.scan_with(&mut index);
                    changed = true;
                    break;
                }
                Ok(IndexMsg::Changes(Some(delta))) => {
                    let (fresh, differs) = indexer::reconcile(&mut index, &delta);
                    if !self.quiet {
                        self.note = Some(tf!("바뀐 폴더 {}곳만 다시 읽었습니다", delta.listings.len()));
                    }
                    self.next_cursors = Some(delta.cursors);
                    self.dirty |= differs;
                    changed |= differs || !self.quiet;
                    if fresh.is_empty() {
                        self.finish(&mut index);
                    } else {
                        self.rx = Some(indexer::start_walk(self.scope(), fresh));
                    }
                }
                Ok(IndexMsg::Done) => {
                    self.finish(&mut index);
                    changed = true;
                }
                Err(_) => break,
            }
        }
        // 감시로 생긴 폴더 안 읽기 (백그라운드). 전체 읽기의 끝 처리와 섞지 않는다.
        if self.walk_rx.is_none() && !self.pending_walks.is_empty() && self.options.on {
            let dirs = std::mem::take(&mut self.pending_walks);
            self.walk_rx = Some(indexer::start_walk(self.scope(), dirs));
        }
        while let Some(rx) = &self.walk_rx {
            match rx.try_recv() {
                Ok(IndexMsg::Batch(batch)) => {
                    for (path, meta) in batch {
                        changed |= index.insert(&path, meta.0, meta.1);
                    }
                    self.dirty = true;
                }
                Ok(IndexMsg::Done) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.walk_rx = None;
                }
                Ok(_) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        changed |= self.drain_watch(&mut index);
        if self.options.on && self.rx.is_none() && self.last_caught_up.elapsed() >= self.catch_up_every {
            self.last_caught_up = Instant::now();
            if let Some(from) = self.cursors.clone() {
                self.quiet = true;
                self.catch_up(from);
            }
        }
        if self.dirty && self.last_saved.elapsed() >= SAVE_INTERVAL {
            self.save(&index);
        }
        self.len_cache.set(index.len());
        changed
    }

    fn finish(&mut self, index: &mut Index) {
        // 전체를 읽었을 때, 캐시에는 있는데 이번에 못 본 것은 지워진 파일이다.
        index.end_scan();
        self.rx = None;
        self.cursors = self.next_cursors.take();
        self.last_caught_up = Instant::now();
        if !self.quiet {
            self.save(index);
        } else if !self.dirty {
            // 캐시는 그대로다. 위치만 새로 적어 수십 MB를 다시 쓰지 않는다.
            if let Some(mark) = self.mark() {
                let file = self.cache_file.clone();
                std::thread::spawn(move || {
                    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
                    write_mark(&file, mark);
                });
            }
        }
        // 달라진 것이 있으면 평소처럼 잠시 뒤에 저장한다.
    }

    fn drain_watch(&mut self, index: &mut Index) -> bool {
        let mut ops = Vec::new();
        if let Some(rx) = &self.watch_rx {
            while let Ok(result) = rx.try_recv() {
                if let Ok(event) = result {
                    ops.extend(indexer::event_to_ops(&self.home, &self.watched_drives, &event));
                }
            }
        }
        for op in ops {
            // 제외한 폴더의 변화는 색인에 넣지 않는다.
            let op = match op {
                WatchOp::Add(p) if self.is_excluded(&p) => continue,
                WatchOp::Rename(from, to) if self.is_excluded(&to) => WatchOp::Remove(from),
                other => other,
            };
            self.pending.push(op);
            self.first_event.get_or_insert_with(Instant::now);
        }
        if !self.first_event.is_some_and(|t| t.elapsed() >= WATCH_DELAY) {
            return false;
        }
        self.first_event = None;
        let ops = std::mem::take(&mut self.pending);
        let (changed, trees) = indexer::apply_watch_ops(index, &ops, &self.scope());
        self.pending_walks.extend(trees);
        self.dirty |= changed;
        changed
    }

    /// 캐시를 백그라운드에서 쓴다. 색인을 복제하면 그 순간 메모리가 두 배가
    /// 되므로, 읽기 잠금을 잡고 그 자리에서 쓴다. 쓰는 동안 반영(drain)은
    /// 잠금을 못 잡아 다음 차례로 미뤄지고, 검색은 읽기 잠금이라 그대로 된다.
    /// 위치 표시보다 캐시가 조금 새로울 수 있는데, 다시 켤 때 그 사이 변화를
    /// 한 번 더 반영할 뿐이라 문제없다.
    fn save(&mut self, _index: &Index) {
        if !self.options.on {
            return;
        }
        let shared = self.index.clone();
        let (file, home) = (self.cache_file.clone(), self.home.clone());
        let mark = self.mark();
        std::thread::spawn(move || {
            let index = shared.read().unwrap_or_else(|e| e.into_inner());
            write_cache(&file, &home, &index, mark);
        });
        self.dirty = false;
        self.last_saved = Instant::now();
    }

    /// 캐시와 함께 적을 (범위, 위치). 전체를 읽는 중인 색인은 덜 된 것이라 적지 않는다.
    fn mark(&self) -> Option<Mark> {
        let cursors = self.cursors.clone()?;
        Some((self.scope_text(), self.all_readable, cursors))
    }

    /// 끝낼 때 아직 안 쓴 변화가 있으면 그 자리에서 쓴다.
    pub fn flush(&mut self) {
        if self.options.on && self.dirty && self.rx.is_none() {
            write_cache(&self.cache_file, &self.home, &self.index_read(), self.mark());
            self.dirty = false;
        }
    }

    pub fn len(&self) -> usize {
        // 검색이 읽는 중이면 기다리지 않고 마지막 개수를 쓴다 (상태 줄 표시용).
        match self.index.try_read() {
            Ok(index) => {
                self.len_cache.set(index.len());
                index.len()
            }
            Err(_) => self.len_cache.get(),
        }
    }

    pub fn is_scanning(&self) -> bool {
        (self.rx.is_some() && !self.quiet) || self.starting.is_some()
    }

    /// 폴더 크기를 색인으로 계산해도 되는지. 읽는 중이거나 제외한 곳이면
    /// 덜 된 합계를 보여 주지 않고 일반 계산으로 돌아간다.
    pub fn ready_for_sizes(&self, path: &Path) -> bool {
        self.options.on
            && self.starting.is_none()
            && self.rx.is_none()
            && !self.is_excluded(path)
            && (path.starts_with(&self.home) || self.drives.iter().any(|drive| path.starts_with(drive)))
    }

    /// 이름 조건에 종류와 드라이브 조건을 더해 찾는다. `kinds`는 `kinds::Kind::bit`를 모은 값(0이면 전부),
    /// `drives`는 드라이브 글자(대문자, 비면 전부). 이름 조건과 종류 조건이 모두 비면 아무것도 돌려주지 않는다.
    #[cfg(test)]
    pub fn search_filtered(&self, query: &str, kinds: u8, drives: &[char], limit: usize) -> Vec<crate::search::Found> {
        search_in(&self.index_read(), query, kinds, drives, limit)
    }

    #[cfg(test)]
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let query = Query::new(query);
        if query.is_empty() {
            return vec![];
        }
        let index = self.index_read();
        index
            .items()
            .filter(|item| item.name().is_some_and(|name| query.matches(name)))
            .take(limit)
            .map(|item| {
                let path = item.path();
                let is_dir = path.is_dir();
                SearchHit { path, is_dir, size: 0, secs: 0, snippet: String::new() }
            })
            .collect()
    }
}

/// 색인 하나에서 찾는다. 백그라운드 검색이 읽기 잠금을 잡고 부른다.
///
/// 폴더 확인에 디스크를 읽지 않는 것이 핵심이다. 자식이 색인된 폴더는 색인만으로
/// 폴더임이 확실하고(`is_known_dir`), 모르는 것은 확장명이 아예 없는 이름만
/// 실제로 확인한다. 예전에는 종류 조건이 없으면 알려진 확장명이 없는 이름마다
/// (`.dll`·`.sys` 등) `is_dir()` stat을 불러, 한 글자 검색에서 수만 번의 stat이
/// 화면 스레드를 1~2초 멈췄다. 종류 조건이 없을 때는 그 확인마저 상한까지 모은
/// 뒤로 미뤄 stat 횟수를 결과 개수 이하로 묶는다.
#[cfg(test)]
pub fn search_in(index: &Index, query: &str, kinds: u8, drives: &[char], limit: usize) -> Vec<crate::search::Found> {
    search_in_cancel(index, query, kinds, drives, limit, None)
}

/// 취소할 수 있는 색인 검색. 글자를 바꿔 새 검색이 시작되면 옛 검색이
/// 색인 전체를 끝까지 훑으며 읽기 잠금을 잡고 있지 않게 한다.
pub fn search_in_cancel(
    index: &Index,
    query: &str,
    kinds: u8,
    drives: &[char],
    limit: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Vec<crate::search::Found> {
    use crate::kinds::{self, Kind};
    let query = Query::new(query);
    if query.is_empty() && kinds == 0 {
        return vec![];
    }
    let want_folders = kinds & Kind::Folder.bit() != 0;
    let file_kinds = kinds & !Kind::Folder.bit();
    let no_extension = |name: &str| Path::new(name).extension().is_none();
    // 크기·날짜 조건이 있을 때만 색인에 든 값을 함께 평가한다.
    let has_meta = query.has_meta();
    let has_classify = query.has_classify();
    let mut found = Vec::with_capacity(limit.min(2_000));
    for (seen_items, item) in index.items().enumerate() {
        if seen_items % 4096 == 0
            && cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Vec::new();
        }
        let Some(name) = item.name() else { continue };
        if !query.is_empty()
            && !(if has_classify {
                // 이름·크기·날짜로 확실히 아닌 것은 경로를 만들지 않는다.
                // 태그만으로 찾는 경우에도 색인 전체 경로를 만들던 비용을 없앤다.
                query.could_match_without_classify(name, item.size(), item.secs())
                    && query.matches_path(name, item.size(), item.secs(), &item.path())
            } else if has_meta {
                query.matches_meta(name, item.size(), item.secs())
            } else {
                query.matches(name)
            })
        {
            continue;
        }
        if !drives.is_empty() && !item.drive_letter().is_some_and(|c| drives.contains(&c)) {
            continue;
        }
        let mut is_dir = false;
        if kinds != 0 {
            let by_name = file_kinds != 0 && kinds::name_in(file_kinds, name);
            if !by_name {
                if !want_folders {
                    continue;
                }
                // 알려진 파일 확장명이 붙은 이름은 폴더 후보에서 뺀다(예전과 같음).
                // 빈 폴더만 색인으로 알 수 없어, 확장명 없는 이름만 실제로 확인한다.
                is_dir = kinds::may_be_folder(name) && (item.is_known_dir() || (no_extension(name) && item.path().is_dir()));
                if !is_dir {
                    continue;
                }
            }
        } else {
            is_dir = item.is_known_dir();
        }
        found.push(crate::search::Found { path: item.path(), is_dir, size: item.size(), secs: item.secs(), snippet: String::new() });
        if found.len() >= limit {
            break;
        }
    }
    // 색인에 없는 NAS·FAT·클라우드 경로도 태그 기록만으로 찾을 수 있게 합친다.
    // 기록 자체는 지우지 않으며, 실제로 없는 경로는 결과에 넣지 않는다.
    if has_classify && found.len() < limit {
        let seen: std::collections::HashSet<String> = found.iter().map(|hit| crate::classify::path_key(&hit.path)).collect();
        for record in crate::classify::records_snapshot() {
            if found.len() >= limit {
                break;
            }
            let Some(name) = record.path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            // 이름만으로 확실히 아닌 기록은 경로 열쇠와 디스크 확인을 하지 않는다.
            if !query.matches(&name) || seen.contains(&crate::classify::path_key(&record.path)) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&record.path) else { continue };
            let is_dir = meta.is_dir();
            let size = if is_dir { 0 } else { meta.len() };
            let secs = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            if !query.matches_path(&name, size, secs, &record.path) {
                continue;
            }
            if !drives.is_empty() {
                let letter = record.path.to_string_lossy().chars().next().map(|c| c.to_ascii_uppercase());
                if !letter.is_some_and(|c| drives.contains(&c)) {
                    continue;
                }
            }
            let kind_ok = kinds == 0
                || (is_dir && want_folders)
                || (!is_dir && file_kinds != 0 && kinds::name_in(file_kinds, &name));
            if kind_ok {
                found.push(crate::search::Found { path: record.path, is_dir, size, secs, snippet: String::new() });
            }
        }
    }
    if kinds == 0 {
        // 빈 폴더 표시: 모은 결과 안에서만, 확장명 없는 이름만 확인한다.
        for hit in &mut found {
            if !hit.is_dir && hit.path.file_name().and_then(|n| n.to_str()).is_some_and(no_extension) {
                hit.is_dir = hit.path.is_dir();
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn until(index: &mut Indexing, what: &str, mut done: impl FnMut(&Indexing) -> bool) {
        for _ in 0..200 {
            index.drain();
            if done(index) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("{what}");
    }

    #[test]
    fn the_index_is_built_kept_current_and_saved() {
        let base = std::env::temp_dir().join(format!("rsg-indexing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        std::fs::create_dir_all(home.join("docs")).unwrap();
        std::fs::write(home.join("docs/보고서.txt"), "x").unwrap();
        let cache = base.join("data").join("index-cache-v1.txt");
        let options = Options { on: true, ntfs: false, limit: 1000 };

        let mut index = Indexing::new(home.clone(), cache.clone(), options.clone());
        until(&mut index, "first scan", |i| !i.is_scanning());
        assert_eq!(index.search("보고", 10).len(), 1);
        assert_eq!(index.search("*.txt", 10).len(), 1);

        std::fs::write(home.join("docs/new-file.md"), "y").unwrap();
        until(&mut index, "a new file shows up", |i| !i.search("new-file", 10).is_empty());
        std::fs::remove_file(home.join("docs/보고서.txt")).unwrap();
        until(&mut index, "a removed file goes away", |i| i.search("보고", 10).is_empty());
        index.flush();

        // 다음 실행: 스캔이 끝나기 전에도 캐시로 찾는다.
        let again = Indexing::new(home.clone(), cache.clone(), options.clone());
        assert_eq!(again.search("new-file", 10).len(), 1);

        index.set_options(Options { on: false, ..options });
        assert_eq!(index.len(), 0);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn filtered_search_combines_kinds_and_drives() {
        use crate::kinds::Kind;
        let base = std::env::temp_dir().join(format!("rsg-filter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        std::fs::create_dir_all(home.join("사진첩")).unwrap();
        std::fs::create_dir_all(home.join("빈폴더")).unwrap();
        for file in ["사진첩/여름.jpg", "사진첩/여름.txt", "보고서.pdf", "백업.zip", "메모"] {
            std::fs::write(home.join(file), "x").unwrap();
        }
        let cache = base.join("data").join("index-cache-v1.txt");
        let mut index = Indexing::new(home.clone(), cache, Options { on: true, ntfs: false, limit: 1000 });
        until(&mut index, "first scan", |i| !i.is_scanning());
        let names = |hits: Vec<crate::search::Found>| {
            let mut v: Vec<String> = hits.iter().map(|h| h.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        // 종류만: 이미지 하나.
        assert_eq!(names(index.search_filtered("", Kind::Image.bit(), &[], 100)), ["여름.jpg"]);
        // 복합: 이미지 + 문서(pdf, txt).
        let mixed = Kind::Image.bit() | Kind::Document.bit();
        assert_eq!(names(index.search_filtered("", mixed, &[], 100)), ["보고서.pdf", "여름.jpg", "여름.txt"]);
        // 이름 조건과 함께.
        assert_eq!(names(index.search_filtered("여름", mixed, &[], 100)), ["여름.jpg", "여름.txt"]);
        // 폴더만: 색인의 맨 위 폴더(home)와 사진첩. 확장명 없는 파일 "메모"는 제외.
        let folders = index.search_filtered("", Kind::Folder.bit(), &[], 100);
        assert_eq!(names(folders.clone()), ["home", "빈폴더", "사진첩"]);
        assert!(folders.iter().all(|f| f.is_dir));
        // 폴더 + 압축 복합.
        assert_eq!(names(index.search_filtered("", Kind::Folder.bit() | Kind::Archive.bit(), &[], 100)), ["home", "백업.zip", "빈폴더", "사진첩"]);
        // 종류 조건이 없어도 빈 폴더는 폴더로, 확장명 없는 파일은 파일로 표시한다.
        assert!(index.search_filtered("빈폴더", 0, &[], 10)[0].is_dir);
        assert!(!index.search_filtered("메모", 0, &[], 10)[0].is_dir);
        // 조건이 전혀 없으면 아무것도 돌려주지 않는다.
        assert!(index.search_filtered("", 0, &[], 100).is_empty());
        // 크기와 시각은 색인의 값이다.
        let pdf = index.search_filtered("보고서", 0, &[], 10);
        assert_eq!((pdf.len(), pdf[0].size), (1, 1));
        // 드라이브 조건: 없는 드라이브면 비고, 이 폴더의 드라이브 글자면 그대로.
        let own = home.to_string_lossy().chars().next().unwrap().to_ascii_uppercase();
        let other = if own == 'Q' { 'R' } else { 'Q' };
        assert!(index.search_filtered("", mixed, &[other], 100).is_empty());
        assert_eq!(index.search_filtered("", mixed, &[own], 100).len(), 3);
        drop(index);
        // 감시 스레드가 아직 폴더를 쥐고 있을 수 있어 지우기는 실패해도 괜찮다.
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    #[cfg(windows)]
    fn changes_made_while_closed_are_read_from_the_journal_only() {
        let base = std::env::temp_dir().join(format!("rsg-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        for dir in ["docs", "sub/inner", "again"] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        for file in ["docs/old-one.txt", "sub/inner/deep-file.txt", "again/stale-file.txt"] {
            std::fs::write(home.join(file), "x").unwrap();
        }
        let cache = base.join("data").join("index-cache-v1.txt");
        let side = cache.with_file_name(USN_FILE);
        let options = Options { on: true, ntfs: false, limit: 1000 };
        let found = |i: &Indexing, name: &str| i.search(name, 10).into_iter().map(|h| h.path).collect::<Vec<_>>();

        let mut first = Indexing::new(home.clone(), cache.clone(), options.clone());
        until(&mut first, "first scan", |i| !i.is_scanning());
        until(&mut first, "checkpoint", |_| side.exists());
        drop(first);
        let saved = Checkpoint::parse(&std::fs::read_to_string(&side).unwrap()).unwrap();
        assert!(!saved.all_readable, "일반 방식으로 만든 색인");

        // 꺼져 있는 동안의 변화.
        std::fs::remove_file(home.join("docs/old-one.txt")).unwrap();
        std::fs::write(home.join("docs/new-one.txt"), "y").unwrap();
        std::fs::rename(home.join("sub"), home.join("renamed")).unwrap();
        std::fs::remove_dir_all(home.join("again")).unwrap();
        std::fs::create_dir(home.join("again")).unwrap();
        std::fs::create_dir_all(home.join("fresh/deeper")).unwrap();
        std::fs::write(home.join("fresh/deeper/born-file.txt"), "z").unwrap();

        let mut next = Indexing::new(home.clone(), cache.clone(), options.clone());
        until(&mut next, "catch up", |i| !i.is_scanning());
        assert!(next.note.is_some(), "전체를 다시 읽지 않고 변경 기록으로 맞춘다");
        assert!(found(&next, "old-one").is_empty() && found(&next, "stale-file").is_empty());
        assert_eq!(found(&next, "new-one").len(), 1);
        assert_eq!(found(&next, "deep-file"), [home.join("renamed/inner/deep-file.txt")]);
        assert_eq!(found(&next, "born-file"), [home.join("fresh/deeper/born-file.txt")]);

        // 켜져 있는 동안에도 위치를 당겨 둔다. 감시가 놓친 것도 이때 들어온다.
        next.watcher = None;
        next.watch_rx = None;
        until(&mut next, "checkpoint", |_| side.exists());
        let before = std::fs::read_to_string(&side).unwrap();
        std::fs::write(home.join("docs/late-one.txt"), "w").unwrap();
        next.catch_up_every = Duration::ZERO;
        until(&mut next, "periodic catch up", |i| !i.search("late-one", 10).is_empty());
        assert!(!next.is_scanning(), "주기적으로 읽는 것은 조용히 한다");
        next.catch_up_every = Duration::from_secs(600);
        next.dirty = true;
        until(&mut next, "catch up done", |i| i.rx.is_none());
        next.flush();
        assert_ne!(std::fs::read_to_string(&side).unwrap(), before);
        drop(next);
        std::fs::remove_dir_all(base).unwrap();
    }

}

/// 문서 내부 검색 후보: 색인에서 문서·글 파일을 최근 수정한 순으로 상한까지 모은다.
/// (문서 내용 전용 색인은 없어 후보를 하나씩 읽어야 한다. 색인 순서대로 앞부분만
/// 읽으면 드라이브 앞쪽만 뒤지게 되므로 최근 것부터 읽는다.)
/// 돌려주는 두 번째 값은 상한에 걸리기 전 후보 전체 수다.
/// 실제 읽기는 잠금을 놓고 백그라운드에서 한다.
pub fn content_candidates(index: &Index, limit: usize) -> (Vec<PathBuf>, usize) {
    // 경로를 전부 만들지 않고 (수정 시각, 항목 번호)만 모은다. 색인이
    // 100만 개면 문서 후보 경로만으로도 수십 MB를 잡았다가 힙에 남는다.
    let mut all: Vec<(u64, u32)> = Vec::new();
    for item in index.items() {
        let Some(name) = item.name() else { continue };
        if crate::search::is_searchable_content(Path::new(name)) {
            all.push((item.secs(), item.id()));
        }
    }
    let total = all.len();
    if total > limit {
        all.select_nth_unstable_by(limit, |a, b| b.0.cmp(&a.0));
        all.truncate(limit);
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    (all.into_iter().map(|(_, id)| index.path_of(id)).collect(), total)
}
