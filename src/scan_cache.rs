//! 중복·그림 정리 검사 캐시와 진행 표시.
//!
//! 파일 경로·크기·수정시각이 같으면 예전에 계산한 해시와 그림 지문을
//! 다시 쓰므로, 같은 폴더를 다시 검사할 때 파일을 또 읽지 않는다.
//! 경로는 개인 정보일 수 있어 설정 폴더 안에만 두고, 상한을 넘으면
//! 오래 안 쓴 기록부터 지운다. 설정에서 끄거나 지울 수 있다.

use crate::duplicates::DupFile;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub const CACHE_FILE_NAME: &str = "scan-cache.txt";
const MAX_ENTRIES: usize = 50_000;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub const STAGE_COLLECT: usize = 0;
pub const STAGE_PREFIX: usize = 1;
pub const STAGE_FULL: usize = 2;
pub const STAGE_SIMILAR: usize = 3;

/// 검사 진행 숫자. 화면 스레드가 읽고 검사 스레드가 올린다.
pub struct ScanProgress {
    pub scanned: AtomicUsize,
    pub hashed: AtomicUsize,
    pub hash_total: AtomicUsize,
    pub cached: AtomicUsize,
    pub workers: AtomicUsize,
    pub stage: AtomicUsize,
    stage_started: Mutex<Instant>,
}

impl Default for ScanProgress {
    fn default() -> Self {
        Self {
            scanned: AtomicUsize::new(0),
            hashed: AtomicUsize::new(0),
            hash_total: AtomicUsize::new(0),
            cached: AtomicUsize::new(0),
            workers: AtomicUsize::new(1),
            stage: AtomicUsize::new(STAGE_COLLECT),
            stage_started: Mutex::new(Instant::now()),
        }
    }
}

impl ScanProgress {
    pub fn set_stage(&self, stage: usize, total: usize) {
        self.stage.store(stage, Ordering::Relaxed);
        self.hashed.store(0, Ordering::Relaxed);
        self.hash_total.store(total, Ordering::Relaxed);
        *self.stage_started.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    /// (단계, 처리, 전체, 초당 개수, 남은 초 예상)
    pub fn snapshot(&self) -> (usize, usize, usize, f64, Option<u64>) {
        let stage = self.stage.load(Ordering::Relaxed);
        let total = self.hash_total.load(Ordering::Relaxed);
        let done = if stage == STAGE_COLLECT {
            self.scanned.load(Ordering::Relaxed)
        } else {
            self.hashed.load(Ordering::Relaxed)
        };
        let elapsed = self.stage_started.lock().unwrap_or_else(|e| e.into_inner()).elapsed().as_secs_f64();
        let rate = if elapsed > 0.2 && done > 0 { done as f64 / elapsed } else { 0.0 };
        let eta = if rate > 0.0 && total > done {
            Some(((total - done) as f64 / rate).ceil() as u64)
        } else {
            None
        };
        (stage, done, total, rate, eta)
    }
}

#[derive(Clone, Debug, Default)]
struct Entry {
    size: u64,
    modified: u64,
    prefix: Option<[u8; 32]>,
    full: Option<[u8; 32]>,
    /// None=아직 계산 안 함, Some(None)=지문 없음(단색 등), Some(Some)=지문
    dhash: Option<Option<(u64, u64)>>,
    last_used: u64,
}

pub struct ScanCache {
    enabled: bool,
    path: PathBuf,
    entries: HashMap<PathBuf, Entry>,
    dirty: bool,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn hash_hex(hash: Option<[u8; 32]>) -> String {
    hash.map(|h| hex_bytes(&h)).unwrap_or_else(|| "-".into())
}

fn parse_hash(text: &str) -> Option<[u8; 32]> {
    let bytes = unhex(text)?;
    bytes.try_into().ok()
}

impl ScanCache {
    #[cfg(test)]
    pub fn at(path: PathBuf, enabled: bool) -> Self {
        let mut cache = Self { enabled, path, entries: HashMap::new(), dirty: false };
        cache.load();
        cache
    }

    pub fn load_default(enabled: bool) -> Self {
        let path = default_cache_path();
        let mut cache = Self { enabled, path, entries: HashMap::new(), dirty: false };
        cache.load();
        cache
    }

    fn load(&mut self) {
        if !self.enabled {
            return;
        }
        let Ok(md) = std::fs::metadata(&self.path) else { return };
        if md.len() > MAX_FILE_BYTES {
            return;
        }
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        for line in text.lines().take(MAX_ENTRIES) {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() != 7 {
                continue;
            }
            let Some(path_bytes) = unhex(fields[0]) else { continue };
            let Ok(path_text) = String::from_utf8(path_bytes) else { continue };
            let (Ok(size), Ok(modified), Ok(last_used)) =
                (fields[1].parse(), fields[2].parse(), fields[6].parse())
            else {
                continue;
            };
            let dhash = if fields[5] == "-" {
                None
            } else if fields[5] == "none" {
                Some(None)
            } else {
                let Some((hash, aspect)) = fields[5].split_once(':') else { continue };
                let (Ok(hash), Ok(aspect)) = (u64::from_str_radix(hash, 16), aspect.parse::<u64>()) else {
                    continue;
                };
                Some(Some((hash, aspect)))
            };
            self.entries.insert(
                PathBuf::from(path_text),
                Entry {
                    size,
                    modified,
                    prefix: parse_hash(fields[3]),
                    full: parse_hash(fields[4]),
                    dhash,
                    last_used,
                },
            );
        }
    }

    fn entry_mut(&mut self, file: &DupFile) -> Option<&mut Entry> {
        if !self.enabled {
            return None;
        }
        let entry = self.entries.entry(file.path.clone()).or_default();
        if entry.size != file.size || entry.modified != file.modified {
            *entry = Entry { size: file.size, modified: file.modified, ..Entry::default() };
        }
        entry.last_used = now_secs();
        self.dirty = true;
        Some(entry)
    }

    fn valid_entry(&self, file: &DupFile) -> Option<&Entry> {
        if !self.enabled {
            return None;
        }
        self.entries.get(&file.path).filter(|e| e.size == file.size && e.modified == file.modified)
    }

    pub fn prefix(&self, file: &DupFile) -> Option<[u8; 32]> {
        self.valid_entry(file).and_then(|e| e.prefix)
    }

    pub fn full(&self, file: &DupFile) -> Option<[u8; 32]> {
        self.valid_entry(file).and_then(|e| e.full)
    }

    pub fn dhash(&self, file: &DupFile) -> Option<Option<(u64, f64)>> {
        self.valid_entry(file).and_then(|e| e.dhash).map(|v| v.map(|(h, bits)| (h, f64::from_bits(bits))))
    }

    pub fn put_prefix(&mut self, file: &DupFile, hash: [u8; 32]) {
        if let Some(entry) = self.entry_mut(file) {
            entry.prefix = Some(hash);
        }
    }

    pub fn put_full(&mut self, file: &DupFile, hash: [u8; 32]) {
        if let Some(entry) = self.entry_mut(file) {
            entry.full = Some(hash);
        }
    }

    pub fn put_dhash(&mut self, file: &DupFile, value: Option<(u64, f64)>) {
        if let Some(entry) = self.entry_mut(file) {
            entry.dhash = Some(value.map(|(h, aspect)| (h, aspect.to_bits())));
        }
    }

    pub fn save(&mut self) {
        if !self.enabled || !self.dirty {
            return;
        }
        if self.entries.len() > MAX_ENTRIES {
            let mut by_age: Vec<(u64, PathBuf)> =
                self.entries.iter().map(|(p, e)| (e.last_used, p.clone())).collect();
            by_age.sort();
            for (_, path) in by_age.iter().take(self.entries.len() - MAX_ENTRIES) {
                self.entries.remove(path);
            }
        }
        let mut text = String::new();
        for (path, entry) in &self.entries {
            let dhash = match entry.dhash {
                None => "-".to_string(),
                Some(None) => "none".to_string(),
                Some(Some((hash, aspect))) => format!("{hash:016x}:{aspect}"),
            };
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                hex_bytes(path.to_string_lossy().as_bytes()),
                entry.size,
                entry.modified,
                hash_hex(entry.prefix),
                hash_hex(entry.full),
                dhash,
                entry.last_used
            ));
            if text.len() as u64 > MAX_FILE_BYTES {
                break;
            }
        }
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = self.path.with_extension("txt.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
        self.dirty = false;
    }
}

pub fn default_cache_path() -> PathBuf {
    std::env::var_os("RS_ALLDIR_SCAN_CACHE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::settings::settings_path().with_file_name(CACHE_FILE_NAME))
}

pub fn clear_default() -> bool {
    std::fs::remove_file(default_cache_path()).is_ok()
}

/// 검사 일꾼 수. 설정 병렬 옵션과 무관하게 최대 4개,
/// 네트워크 경로는 디스크·서버를 몰아붙이지 않게 2개까지만 쓴다.
pub fn scan_workers<'a>(paths: impl IntoIterator<Item = &'a Path>) -> usize {
    let network = paths.into_iter().any(|path| {
        let text = path.to_string_lossy();
        text.starts_with("\\\\") || text.starts_with("//")
    });
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    cores.clamp(1, if network { 2 } else { 4 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trip_and_invalidation() {
        let dir = std::env::temp_dir().join(format!("rs-alldir-scan-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scan-cache.txt");
        let file = DupFile { path: dir.join("가족 사진.jpg"), size: 123, modified: 45 };
        {
            let mut cache = ScanCache::at(path.clone(), true);
            cache.put_prefix(&file, [7; 32]);
            cache.put_full(&file, [8; 32]);
            cache.put_dhash(&file, Some((42, 1.5)));
            cache.save();
        }
        let cache = ScanCache::at(path.clone(), true);
        assert_eq!(cache.prefix(&file), Some([7; 32]));
        assert_eq!(cache.full(&file), Some([8; 32]));
        assert_eq!(cache.dhash(&file), Some(Some((42, 1.5))));
        let changed = DupFile { modified: 46, ..file.clone() };
        assert_eq!(cache.full(&changed), None);
        let disabled = ScanCache::at(path, false);
        assert_eq!(disabled.full(&file), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn workers_are_capped_and_network_is_conservative() {
        assert!(scan_workers([Path::new("/photos")]) <= 4);
        assert!(scan_workers([Path::new(r"\\server\share")]) <= 2);
    }
}
