//! 문서 내용 색인(캐시): 설정에서 켰을 때만 쓰는 lazy 캐시.
//!
//! 상시 백그라운드 색인은 하지 않는다. "문서 내용" 검색이 후보 파일을 읽을 때
//! 추출한 글을 메모리와 디스크(설정 파일 옆 `content-index-v1.bin`)에 담아 두고,
//! 다음 검색에서는 경로+크기+수정 시각이 같은 파일은 다시 읽지 않는다.
//! 바뀐 파일만 다시 추출한다. 옵션을 끄면 이 모듈을 거치지 않고 기존
//! `search::search_contents_in/walk`가 그대로 돈다.
//!
//! 상한(메모리·디스크 공통): 파일 5,000개, 글 합계 32MiB, 파일당 200,000자.
//! 넘으면 가장 오래 안 쓴 항목부터 버린다(LRU). 파일당 글자 상한은
//! `docview`의 미리보기 상한과 같아서 문서 형식은 기존과 같은 범위를 찾고,
//! 글 파일은 기존 1MiB 읽기 중 앞 200,000자까지만 캐시에 담는다.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::search::{ContentProgress, SearchHit};

/// 캐시에 담는 파일 수 상한.
pub const MAX_ENTRIES: usize = 5_000;
/// 캐시에 담는 글 합계 상한(바이트). 메모리와 디스크 파일 모두 이 근처에서 멈춘다.
pub const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
/// 파일 하나에서 담는 글자 수 상한.
pub const MAX_CHARS_PER_FILE: usize = 200_000;
/// 한 번의 검색에서 읽는 후보 상한. `search.rs`의 기존 상한과 같다.
const MAX_CANDIDATES: usize = crate::search::CONTENT_LIMIT;
/// 글 파일에서 읽는 바이트 상한. `search.rs`의 기존 읽기와 같다.
const MAX_TEXT_READ: u64 = 1024 * 1024;

const FILE_NAME: &str = "content-index-v1.bin";
const MAGIC: &[u8] = b"RSALLDIR_CONTENT_INDEX_V1\n";
/// 디스크에서 읽을 경로 길이 상한. 이보다 길면 깨진 파일로 본다.
const MAX_PATH_BYTES: usize = 32 * 1024;

/// 파일 하나의 지문: (크기, 수정 시각 초, 수정 시각 나노초).
type Stamp = (u64, u64, u32);

struct Entry {
    stamp: Stamp,
    /// 추출한 글. 추출에 실패한 파일은 빈 글로 담아 매번 다시 읽지 않는다.
    text: Arc<str>,
    /// 마지막으로 쓴 차례. 클수록 최근이다.
    tick: u64,
}

struct ContentCache {
    entries: HashMap<PathBuf, Entry>,
    total_bytes: usize,
    tick: u64,
    /// 디스크에 아직 안 쓴 변경이 있는지.
    dirty: bool,
    /// 항목이 바뀔 때마다 는다. 저장 도중 새 항목이 들어왔는지 가리는 데 쓴다
    /// (캐시 적중만으로는 늘지 않아 불필요한 재저장을 막는다).
    generation: u64,
    /// 디스크 캐시를 이미 읽었는지.
    loaded: bool,
    /// 옵션을 끄면 1씩 는다. 그 전에 시작된 검색이 캐시를 되살리지 않게 한다.
    epoch: u64,
    max_entries: usize,
    max_bytes: usize,
    max_chars: usize,
}

impl ContentCache {
    fn new() -> Self {
        Self::with_caps(MAX_ENTRIES, MAX_TOTAL_BYTES, MAX_CHARS_PER_FILE)
    }

    fn with_caps(max_entries: usize, max_bytes: usize, max_chars: usize) -> Self {
        ContentCache {
            entries: HashMap::new(),
            total_bytes: 0,
            tick: 0,
            dirty: false,
            generation: 0,
            loaded: false,
            epoch: 0,
            max_entries,
            max_bytes,
            max_chars,
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// 지문이 맞는 캐시 글을 돌려준다. 맞으면 최근 사용으로 표시한다.
    fn get(&mut self, path: &Path, stamp: Stamp) -> Option<Arc<str>> {
        let entry = self.entries.get_mut(path)?;
        if entry.stamp != stamp {
            return None;
        }
        let tick = self.tick + 1;
        self.tick = tick;
        entry.tick = tick;
        Some(Arc::clone(&entry.text))
    }

    /// 글을 상한에 맞게 잘라 담고, 실제로 담은 글을 돌려준다.
    /// 검색도 이 잘린 글로 해야 다음 검색(캐시 적중)과 결과가 같다.
    fn insert(&mut self, path: PathBuf, stamp: Stamp, text: String) -> Arc<str> {
        let text = truncate_text(text, self.max_chars, self.max_bytes);
        if let Some(old) = self.entries.remove(&path) {
            self.total_bytes -= old.text.len();
        }
        let tick = self.next_tick();
        let stored: Arc<str> = Arc::from(text.as_str());
        self.total_bytes += stored.len();
        self.entries.insert(path, Entry { stamp, text: Arc::clone(&stored), tick });
        self.evict();
        self.dirty = true;
        self.generation += 1;
        stored
    }

    /// 상한을 넘으면 가장 오래 안 쓴 항목부터 버린다.
    fn evict(&mut self) {
        while self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes {
            let Some(oldest) = self.entries.iter().min_by_key(|(_, e)| e.tick).map(|(p, _)| p.clone()) else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.total_bytes -= entry.text.len();
            }
        }
    }

    /// 메모리 캐시를 비운다. 진행 중인 검색이 다시 담지 않게 세대를 올린다.
    fn reset(&mut self) {
        self.entries.clear();
        self.entries.shrink_to_fit();
        self.total_bytes = 0;
        self.dirty = false;
        self.generation += 1;
        self.epoch += 1;
    }

    /// 디스크 캐시를 읽어 담는다. 없거나 깨졌으면 조용히 비운 채로 둔다.
    fn load_from(&mut self, path: &Path) {
        let Ok(mut file) = std::fs::File::open(path) else { return };
        let mut magic = vec![0u8; MAGIC.len()];
        if file.read_exact(&mut magic).is_err() || magic != MAGIC {
            return;
        }
        // 파일은 최근 쓴 것부터 적혀 있다. 거꾸로 담아야 상한을 넘을 때
        // 오래된 것부터 버려지고, 사용 차례도 원래 순서를 되찾는다.
        let mut records: Vec<(PathBuf, Stamp, String)> = Vec::new();
        let mut bytes = 0usize;
        while let Some(record) = read_record(&mut file, self.max_bytes) {
            bytes += record.2.len();
            // 우리 파일은 상한 안에서 쓰이지만, 상한이 줄었거나 손으로 고친
            // 파일이어도 메모리로 통째로 끌어오지 않게 여기서 멈춘다.
            if records.len() >= self.max_entries || bytes > self.max_bytes {
                break;
            }
            records.push(record);
        }
        for (path, stamp, text) in records.into_iter().rev() {
            self.insert(path, stamp, text);
        }
        self.dirty = false;
    }

    /// 최근 쓴 것부터 늘어놓은 사본. 잠금을 놓고 디스크에 쓰려고 만든다.
    fn snapshot(&self) -> Vec<(PathBuf, Stamp, Arc<str>)> {
        let mut rows: Vec<(u64, PathBuf, Stamp, Arc<str>)> = self
            .entries
            .iter()
            .map(|(path, e)| (e.tick, path.clone(), e.stamp, Arc::clone(&e.text)))
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.0));
        rows.into_iter().map(|(_, path, stamp, text)| (path, stamp, text)).collect()
    }
}

/// 글자 수 상한, 그다음 바이트 상한에 맞게 자른다(글자 경계 유지).
fn truncate_text(mut text: String, max_chars: usize, max_bytes: usize) -> String {
    if let Some((at, _)) = text.char_indices().nth(max_chars) {
        text.truncate(at);
    }
    if text.len() > max_bytes {
        let mut at = max_bytes;
        while at > 0 && !text.is_char_boundary(at) {
            at -= 1;
        }
        text.truncate(at);
    }
    text
}

fn read_exact_vec(file: &mut std::fs::File, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn read_u32(file: &mut std::fs::File) -> Option<u32> {
    let mut buf = [0u8; 4];
    file.read_exact(&mut buf).ok()?;
    Some(u32::from_le_bytes(buf))
}

fn read_u64(file: &mut std::fs::File) -> Option<u64> {
    let mut buf = [0u8; 8];
    file.read_exact(&mut buf).ok()?;
    Some(u64::from_le_bytes(buf))
}

/// 기록 하나를 읽는다. 끝이거나 깨졌으면 None(그 앞까지 읽은 것은 살린다).
fn read_record(file: &mut std::fs::File, max_bytes: usize) -> Option<(PathBuf, Stamp, String)> {
    let path_len = read_u32(file)? as usize;
    if path_len == 0 || path_len > MAX_PATH_BYTES {
        return None;
    }
    let path = String::from_utf8(read_exact_vec(file, path_len)?).ok()?;
    let size = read_u64(file)?;
    let secs = read_u64(file)?;
    let nanos = read_u32(file)?;
    let text_len = read_u32(file)? as usize;
    // 글 하나가 전체 상한보다 크면 깨진 파일이다. 할당 전에 거른다.
    if text_len > max_bytes {
        return None;
    }
    let text = String::from_utf8(read_exact_vec(file, text_len)?).ok()?;
    Some((PathBuf::from(path), (size, secs, nanos), text))
}

/// 사본을 임시 파일에 쓰고 갈아 끼운다. 쓰다 끊겨도 반쪽짜리가 남지 않는다.
fn write_snapshot(path: &Path, rows: &[(PathBuf, Stamp, Arc<str>)]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let temp = path.with_extension(format!(
        "bin.tmp{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let write = |temp: &Path| -> std::io::Result<()> {
        let mut out = std::io::BufWriter::new(std::fs::File::create(temp)?);
        out.write_all(MAGIC)?;
        for (file_path, (size, secs, nanos), text) in rows {
            // 색인 캐시와 같이 경로는 글자로 적는다. 글자로 못 바꾸는 경로는
            // 다음 실행에서 지문이 안 맞아 다시 읽을 뿐, 틀린 글을 주지는 않는다.
            let name = file_path.to_string_lossy();
            out.write_all(&(name.len() as u32).to_le_bytes())?;
            out.write_all(name.as_bytes())?;
            out.write_all(&size.to_le_bytes())?;
            out.write_all(&secs.to_le_bytes())?;
            out.write_all(&nanos.to_le_bytes())?;
            out.write_all(&(text.len() as u32).to_le_bytes())?;
            out.write_all(text.as_bytes())?;
        }
        out.flush()
    };
    match write(&temp).and_then(|()| std::fs::rename(&temp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// 캐시 파일 자리: 설정 파일과 같은 폴더(포터블 모드 포함).
fn cache_path() -> PathBuf {
    crate::settings::settings_path().with_file_name(FILE_NAME)
}

fn global() -> &'static Mutex<ContentCache> {
    static CACHE: OnceLock<Mutex<ContentCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ContentCache::new()))
}

fn lock(cache: &Mutex<ContentCache>) -> std::sync::MutexGuard<'_, ContentCache> {
    cache.lock().unwrap_or_else(|e| e.into_inner())
}

/// 디스크 저장끼리 줄을 세우는 잠금. 옛 사본이 새 사본을 덮거나,
/// 지운 뒤에 저장 중인 파일이 되살아나는 일을 막는다.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// 바뀐 것이 있으면 디스크에 쓴다. 실패해도 메모리 캐시는 그대로 쓴다.
fn persist(cache: &Mutex<ContentCache>, path: &Path) {
    let _save = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (rows, generation) = {
        let guard = lock(cache);
        if !guard.dirty {
            return;
        }
        (guard.snapshot(), guard.generation)
    };
    if write_snapshot(path, &rows).is_ok() {
        let mut guard = lock(cache);
        // 쓰는 동안 새 항목이 들어왔으면 그 변경은 아직 안 쓴 것이다.
        if guard.generation == generation {
            guard.dirty = false;
        }
    }
}

/// 옵션을 끌 때: 메모리와 디스크 캐시를 모두 지운다.
pub fn clear() {
    {
        let mut guard = lock(global());
        guard.reset();
        // 지운 뒤에는 디스크에서 다시 읽어 오지 않는다.
        guard.loaded = true;
    }
    // 저장 중인 스레드가 있으면 끝난 뒤에 지워야 파일이 되살아나지 않는다.
    // 그 뒤의 저장은 dirty가 꺼져 있어 새로 시작하지 않고, 진행 중이던
    // 검색도 세대(epoch)가 바뀌어 캐시에 다시 담지 않는다.
    let _save = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(cache_path());
    // 캐시가 잡았던 메모리(최대 32MB)를 윈도우에 돌려준다.
    crate::memtrim::trim("content-index-off");
}

/// 파일 하나의 글. `search.rs`의 기존 추출과 같은 규칙이다:
/// 문서면 구조를 평문으로, 글 파일이면 앞부분만 읽는다.
fn extract_text(path: &Path) -> Option<String> {
    if crate::pdftext::is_pdf(path) {
        return crate::pdftext::extract(path);
    }
    if let Some(document) = crate::docview::extract(path) {
        return document.ok();
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(MAX_TEXT_READ).read_to_end(&mut bytes).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(match std::str::from_utf8(&bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(&bytes).0.into_owned(),
    })
}

/// 낱말이 모두 들어 있으면 첫 낱말 둘레의 한 토막을 돌려준다.
/// `search.rs`의 기존 표시와 같은 모양이다.
fn snippet_of(text: &str, terms: &[String]) -> Option<String> {
    let lower = text.to_lowercase();
    if !terms.iter().all(|t| lower.contains(t.as_str())) {
        return None;
    }
    let at = lower.find(terms.first()?.as_str())?;
    let start = lower[..at].char_indices().rev().nth(30).map(|(i, _)| i).unwrap_or(0);
    let end = lower[at..].char_indices().nth(70).map(|(i, _)| at + i).unwrap_or(lower.len());
    // 소문자 변환으로 길이가 달라질 수 있어 원문 경계에 맞춘다.
    let (mut start, mut end) = (start.min(text.len()), end.min(text.len()));
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    Some(text[start..end].split_whitespace().collect::<Vec<_>>().join(" "))
}

/// 후보 파일들의 내용에서 캐시를 거쳐 찾는다(백그라운드에서 부른다).
/// 캐시에 없거나 지문이 바뀐 파일만 `extract`로 다시 읽는다.
fn search_in_with(
    candidates: Vec<PathBuf>,
    query: &str,
    limit: usize,
    cache: &Mutex<ContentCache>,
    extract: impl Fn(&Path) -> Option<String> + Sync,
    progress: Option<&ContentProgress>,
) -> Vec<SearchHit> {
    let terms = crate::query::Query::content_terms(query);
    let classify_query = crate::query::Query::new(query);
    if let Some(p) = progress {
        p.set_total(candidates.len().min(MAX_CANDIDATES));
        if candidates.len() > MAX_CANDIDATES {
            p.set_capped(candidates.len());
        }
    }
    if terms.is_empty() || limit == 0 {
        return Vec::new();
    }
    let epoch = lock(cache).epoch;
    let candidates: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| {
            if !classify_query.has_classify() {
                return true;
            }
            let metadata = std::fs::metadata(path).ok();
            let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
            let secs = metadata
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            classify_query.matches_path(&name, size, secs, path)
        })
        .take(MAX_CANDIDATES)
        .collect();
    // 병렬처리 옵션이 켜졌으면 추출을 코어에 나눈다. 캐시 잠금은 짧게만 잡는다.
    let found = std::sync::atomic::AtomicUsize::new(0);
    let results = crate::parallel::map_ordered(&candidates, |path| {
        if found.load(std::sync::atomic::Ordering::Relaxed) >= limit || progress.is_some_and(|p| p.is_cancelled()) {
            return None;
        }
        let metadata = std::fs::metadata(path).ok();
        if metadata.as_ref().is_some_and(|m| !m.is_file()) {
            if let Some(p) = progress { p.tick(); }
            return None;
        }
        let stamp = metadata.as_ref().and_then(crate::index_cache::meta_from);
        let (size, secs) = stamp.map_or((0, 0), |(size, secs, _)| (size, secs));
        let text: Arc<str> = match stamp.and_then(|stamp| lock(cache).get(path, stamp)) {
            Some(cached) => cached,
            None => {
                // 추출은 잠금을 놓고 한다. 겹친 검색이 같은 파일을 두 번
                // 읽을 수는 있지만, 한 검색이 다른 검색을 막지는 않는다.
                let extracted = extract(path).unwrap_or_default();
                match stamp {
                    Some(stamp) => {
                        let mut guard = lock(cache);
                        if guard.epoch == epoch {
                            guard.insert(path.clone(), stamp, extracted)
                        } else {
                            // 검색 도중 옵션을 껐다. 캐시에 되담지 않는다.
                            Arc::from(truncate_text(extracted, guard.max_chars, guard.max_bytes).as_str())
                        }
                    }
                    // 지문을 못 얻으면 캐시에 담지 않고 이번만 쓴다.
                    None => Arc::from(extracted.as_str()),
                }
            }
        };
        if let Some(p) = progress {
            p.tick();
        }
        let snippet = snippet_of(&text, &terms)?;
        found.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(SearchHit { path: path.clone(), is_dir: false, size, secs, snippet })
    });
    let hits: Vec<SearchHit> = results.into_iter().flatten().take(limit).collect();
    if candidates.len() >= 1_000 {
        // 캐시에 남는 글(상한 32MB) 말고, 후보·추출 과정이 잡았던
        // 메모리는 윈도우에 돌려준다.
        crate::memtrim::trim("content-search-cached");
    }
    hits
}

/// 폴더 아래 문서·글 파일 후보를 모은다. 최근 수정 순·상한은 `search.rs`와 같다.
fn collect_candidates(roots: &[PathBuf], progress: Option<&ContentProgress>) -> Vec<PathBuf> {
    crate::search::collect_content_candidates(roots, progress)
}

/// 전역 캐시를 처음 쓸 때 디스크에서 한 번 읽어 온다.
fn ensure_loaded() {
    let mut guard = lock(global());
    if !guard.loaded {
        guard.loaded = true;
        let path = cache_path();
        guard.load_from(&path);
    }
}

/// 후보 파일들의 내용에서 찾는다. `search::search_contents_in`의 캐시판.
#[allow(dead_code)]
pub fn search_contents_in(candidates: Vec<PathBuf>, query: &str, limit: usize) -> Vec<SearchHit> {
    search_contents_in_progress(candidates, query, limit, None)
}

/// 진행 숫자를 함께 올리는 판.
pub fn search_contents_in_progress(
    candidates: Vec<PathBuf>,
    query: &str,
    limit: usize,
    progress: Option<&ContentProgress>,
) -> Vec<SearchHit> {
    if let Some(p) = progress {
        p.set_total(candidates.len().min(MAX_CANDIDATES));
        if candidates.len() > MAX_CANDIDATES {
            p.set_capped(candidates.len());
        }
    }
    if candidates.is_empty() || query.trim().is_empty() || limit == 0 {
        return Vec::new();
    }
    ensure_loaded();
    let hits = search_in_with(candidates, query, limit, global(), extract_text, progress);
    persist(global(), &cache_path());
    hits
}

/// 폴더 아래 문서·글 파일 내용에서 찾는다. `search::search_contents_walk`의 캐시판.
#[allow(dead_code)]
pub fn search_contents_walk(roots: &[PathBuf], query: &str, limit: usize) -> Vec<SearchHit> {
    search_contents_walk_progress(roots, query, limit, None)
}

/// 진행 숫자를 함께 올리는 판.
pub fn search_contents_walk_progress(
    roots: &[PathBuf],
    query: &str,
    limit: usize,
    progress: Option<&ContentProgress>,
) -> Vec<SearchHit> {
    search_contents_in_progress(collect_candidates(roots, progress), query, limit, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rsalldir-content-index-{}-{tag}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 파일을 실제로 읽되 몇 번 읽었는지 세는 추출기.
    fn counting<'a>(count: &'a AtomicUsize) -> impl Fn(&Path) -> Option<String> + 'a {
        move |path| {
            count.fetch_add(1, Ordering::SeqCst);
            std::fs::read_to_string(path).ok()
        }
    }

    #[test]
    fn second_search_hits_the_cache_without_rereading() {
        let dir = temp_dir("hit");
        std::fs::write(dir.join("note.txt"), "오늘 회의에서 예산안을 확정했다").unwrap();
        std::fs::write(dir.join("other.txt"), "아무 내용").unwrap();
        let candidates = vec![dir.join("note.txt"), dir.join("other.txt")];
        let cache = Mutex::new(ContentCache::new());
        let count = AtomicUsize::new(0);

        let hits = search_in_with(candidates.clone(), "예산안", 10, &cache, counting(&count), None);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains("예산안"));
        assert_eq!(count.load(Ordering::SeqCst), 2, "처음에는 둘 다 읽는다");

        let hits = search_in_with(candidates, "확정", 10, &cache, counting(&count), None);
        assert_eq!(hits.len(), 1);
        assert_eq!(count.load(Ordering::SeqCst), 2, "두 번째 검색은 파일을 다시 읽지 않는다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_changed_file_is_extracted_again() {
        let dir = temp_dir("changed");
        std::fs::write(dir.join("a.txt"), "예산안 확정").unwrap();
        std::fs::write(dir.join("b.txt"), "예산안 검토").unwrap();
        let candidates = vec![dir.join("a.txt"), dir.join("b.txt")];
        let cache = Mutex::new(ContentCache::new());
        let count = AtomicUsize::new(0);
        assert_eq!(search_in_with(candidates.clone(), "예산안", 10, &cache, counting(&count), None).len(), 2);
        assert_eq!(count.load(Ordering::SeqCst), 2);

        // 크기가 달라지게 고치면 지문이 바뀌어 그 파일만 다시 읽는다.
        std::fs::write(dir.join("a.txt"), "전혀 다른 새 내용입니다").unwrap();
        let hits = search_in_with(candidates.clone(), "새 내용", 10, &cache, counting(&count), None);
        assert_eq!(hits.len(), 1);
        assert_eq!(count.load(Ordering::SeqCst), 3, "바뀐 파일 하나만 다시 읽는다");
        // 옛 글은 더 이상 찾히지 않는다.
        let hits = search_in_with(candidates, "예산안", 10, &cache, counting(&count), None);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("b.txt"));
        assert_eq!(count.load(Ordering::SeqCst), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_extraction_is_cached_as_empty() {
        let dir = temp_dir("failed");
        std::fs::write(dir.join("broken.docx"), "문서가 아님").unwrap();
        let candidates = vec![dir.join("broken.docx")];
        let cache = Mutex::new(ContentCache::new());
        let count = AtomicUsize::new(0);
        let failing = |_: &Path| {
            count.fetch_add(1, Ordering::SeqCst);
            None
        };
        assert!(search_in_with(candidates.clone(), "예산안", 10, &cache, &failing, None).is_empty());
        assert!(search_in_with(candidates, "예산안", 10, &cache, &failing, None).is_empty());
        assert_eq!(count.load(Ordering::SeqCst), 1, "실패한 파일도 매번 다시 읽지 않는다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn caps_limit_entries_bytes_and_chars() {
        // 파일 수 상한: 가장 오래 안 쓴 것부터 버린다.
        let mut cache = ContentCache::with_caps(2, 1_000, 100);
        cache.insert(PathBuf::from("/a.txt"), (1, 1, 0), "가".into());
        cache.insert(PathBuf::from("/b.txt"), (1, 1, 0), "나".into());
        assert!(cache.get(Path::new("/a.txt"), (1, 1, 0)).is_some(), "a를 최근 사용으로 만든다");
        cache.insert(PathBuf::from("/c.txt"), (1, 1, 0), "다".into());
        assert_eq!(cache.entries.len(), 2);
        assert!(cache.entries.contains_key(Path::new("/a.txt")));
        assert!(!cache.entries.contains_key(Path::new("/b.txt")), "오래 안 쓴 b가 버려진다");

        // 총 바이트 상한.
        let mut cache = ContentCache::with_caps(100, 10, 100);
        cache.insert(PathBuf::from("/a.txt"), (1, 1, 0), "12345678".into());
        cache.insert(PathBuf::from("/b.txt"), (1, 1, 0), "abcdefgh".into());
        assert!(cache.total_bytes <= 10);
        assert_eq!(cache.entries.len(), 1);

        // 파일당 글자 상한(한글 글자 경계 유지).
        let mut cache = ContentCache::with_caps(100, 1_000, 5);
        let stored = cache.insert(PathBuf::from("/a.txt"), (1, 1, 0), "가나다라마바사".into());
        assert_eq!(stored.chars().count(), 5);
        assert_eq!(&*stored, "가나다라마");
    }

    #[test]
    fn disk_cache_round_trips_and_rejects_stale_stamps() {
        let dir = temp_dir("disk");
        let file = dir.join(FILE_NAME);
        let mut cache = ContentCache::new();
        cache.insert(dir.join("note.txt"), (12, 100, 7), "예산안 확정".into());
        write_snapshot(&file, &cache.snapshot()).unwrap();

        let mut loaded = ContentCache::new();
        loaded.load_from(&file);
        let text = loaded.get(&dir.join("note.txt"), (12, 100, 7)).expect("같은 지문이면 적중");
        assert_eq!(&*text, "예산안 확정");
        assert!(loaded.get(&dir.join("note.txt"), (13, 100, 7)).is_none(), "크기가 다르면 빗나간다");
        assert!(loaded.get(&dir.join("note.txt"), (12, 101, 7)).is_none(), "수정 시각이 다르면 빗나간다");
        assert!(!loaded.dirty, "읽어 온 캐시는 다시 쓸 필요가 없다");

        // 깨진 파일은 무시한다.
        std::fs::write(&file, "엉뚱한 내용").unwrap();
        let mut loaded = ContentCache::new();
        loaded.load_from(&file);
        assert!(loaded.entries.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn turning_off_mid_search_does_not_refill_the_cache() {
        let dir = temp_dir("epoch");
        std::fs::write(dir.join("note.txt"), "예산안 확정").unwrap();
        let cache = Mutex::new(ContentCache::new());
        // 추출 도중 옵션을 끈 상황: 캐시를 비우고 세대를 올린다.
        let clearing = |path: &Path| {
            lock(&cache).reset();
            std::fs::read_to_string(path).ok()
        };
        let hits = search_in_with(vec![dir.join("note.txt")], "예산안", 10, &cache, clearing, None);
        assert_eq!(hits.len(), 1, "검색 결과 자체는 그대로 나온다");
        assert!(lock(&cache).entries.is_empty(), "지운 캐시에 다시 담지 않는다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn walk_collects_only_searchable_files() {
        let dir = temp_dir("walk");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("note.txt"), "글").unwrap();
        std::fs::write(dir.join("sub").join("doc.docx"), "글").unwrap();
        std::fs::write(dir.join("photo.png"), "글").unwrap();
        let mut found = collect_candidates(&[dir.clone()], None);
        found.sort();
        assert_eq!(found, vec![dir.join("note.txt"), dir.join("sub").join("doc.docx")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
