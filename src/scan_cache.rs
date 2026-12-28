//! 중복·그림 정리 검사 캐시와 진행 표시.
//!
//! 파일 경로·크기·수정시각이 같으면 예전에 계산한 해시와 그림 지문을
//! 다시 쓰므로, 같은 폴더를 다시 검사할 때 파일을 또 읽지 않는다.
//! 경로는 개인 정보일 수 있어 설정 폴더 안에만 두고, 상한을 넘으면
//! 오래 안 쓴 기록부터 지운다. 설정에서 끄거나 지울 수 있다.
//!
//! 캐시는 경로+크기+수정시각(초) 기준이라, 수정시각을 보존한 복사로
//! 내용이 바뀌면 옛 해시를 재사용할 수 있다. 그래서 휴지통으로 보내기
//! 직전에는 선택 파일과 남길 파일을 새로 해시해 다시 확인한다
//! (duplicates::verify_pairs).

use crate::duplicates::DupFile;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub const CACHE_FILE_NAME: &str = "scan-cache.txt";
const MAX_ENTRIES: usize = 50_000;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub const STAGE_COLLECT: usize = 0;
pub const STAGE_PREFIX: usize = 1;
pub const STAGE_FULL: usize = 2;
pub const STAGE_SIMILAR: usize = 3;
pub const STAGE_VERIFY: usize = 4;

/// 검사 진행 숫자. 화면 스레드가 읽고 검사 스레드가 올린다.
/// 진행률과 남은 시간은 개수가 아니라 읽은 용량(bytes) 기준이다.
/// 작은 파일이 수십만 개여도 큰 파일 몇 개에 휘둘리지 않게 하기 위해서다.
pub struct ScanProgress {
    pub scanned: AtomicUsize,
    pub hashed: AtomicUsize,
    pub hash_total: AtomicUsize,
    pub cached: AtomicUsize,
    pub workers: AtomicUsize,
    pub stage: AtomicUsize,
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    /// 수집이 끝난 뒤 미리 알리는 단계 계획: 1단계 개수, 2단계 최대 개수.
    pub plan_prefix: AtomicUsize,
    pub plan_full_max: AtomicUsize,
    stage_started: Mutex<Instant>,
    /// 최근 구간 속도 표본: (때, 그때까지 실제로 읽은 bytes). 캐시 적중은 넣지 않는다.
    read_samples: Mutex<VecDeque<(Instant, u64)>>,
    read_bytes: AtomicU64,
}

pub struct ScanSnapshot {
    pub stage: usize,
    pub done: usize,
    pub total: usize,
    pub percent: usize,
    /// 최근 구간 실제 읽기 속도(bytes/초). 표본이 적으면 None(계산 중).
    pub rate_bytes: Option<f64>,
    pub eta_secs: Option<u64>,
    pub cached: usize,
    pub workers: usize,
    pub plan_prefix: usize,
    pub plan_full_max: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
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
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            plan_prefix: AtomicUsize::new(0),
            plan_full_max: AtomicUsize::new(0),
            stage_started: Mutex::new(Instant::now()),
            read_samples: Mutex::new(VecDeque::new()),
            read_bytes: AtomicU64::new(0),
        }
    }
}

impl ScanProgress {
    pub fn set_plan(&self, prefix: usize, full_max: usize) {
        self.plan_prefix.store(prefix, Ordering::Relaxed);
        self.plan_full_max.store(full_max, Ordering::Relaxed);
    }

    pub fn set_stage_bytes(&self, stage: usize, total: usize, total_bytes: u64) {
        self.stage.store(stage, Ordering::Relaxed);
        self.hashed.store(0, Ordering::Relaxed);
        self.hash_total.store(total, Ordering::Relaxed);
        // 캐시 개수는 단계마다 따로 센다. 누적되면 계속 늘어나는 것처럼 보인다.
        self.cached.store(0, Ordering::Relaxed);
        self.bytes_done.store(0, Ordering::Relaxed);
        self.bytes_total.store(total_bytes, Ordering::Relaxed);
        self.read_bytes.store(0, Ordering::Relaxed);
        self.read_samples.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.stage_started.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    /// 실제로 파일을 읽은 만큼. 속도 표본에 들어간다.
    pub fn add_read(&self, bytes: u64) {
        self.bytes_done.fetch_add(bytes, Ordering::Relaxed);
        let total = self.read_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let now = Instant::now();
        let mut samples = self.read_samples.lock().unwrap_or_else(|e| e.into_inner());
        if samples.back().is_none_or(|(at, _)| now.duration_since(*at).as_millis() >= 200) {
            samples.push_back((now, total));
        } else if let Some(last) = samples.back_mut() {
            last.1 = total;
        }
        while samples.front().is_some_and(|(at, _)| now.duration_since(*at).as_secs() > 10) {
            samples.pop_front();
        }
    }

    /// 캐시로 건너뛴 만큼. 진행률은 오르지만 속도 계산에는 넣지 않는다.
    pub fn add_cached(&self, bytes: u64) {
        self.cached.fetch_add(1, Ordering::Relaxed);
        self.bytes_done.fetch_add(bytes, Ordering::Relaxed);
    }

    /// 읽지 못한 파일만큼 진행률만 넘긴다. 속도에는 넣지 않는다.
    pub fn add_skipped(&self, bytes: u64) {
        self.bytes_done.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> ScanSnapshot {
        let stage = self.stage.load(Ordering::Relaxed);
        let total = self.hash_total.load(Ordering::Relaxed);
        let done = if stage == STAGE_COLLECT {
            self.scanned.load(Ordering::Relaxed)
        } else {
            self.hashed.load(Ordering::Relaxed)
        };
        let bytes_done = self.bytes_done.load(Ordering::Relaxed);
        let bytes_total = self.bytes_total.load(Ordering::Relaxed);
        let percent = if bytes_total > 0 {
            ((bytes_done.saturating_mul(100) / bytes_total) as usize).min(100)
        } else if total > 0 {
            (done.saturating_mul(100) / total).min(100)
        } else {
            0
        };
        // 최근 구간(최대 10초) 실제 읽기 속도만 쓴다. 처음의 캐시 적중·
        // 작은 파일 무더기가 평균을 부풀려 남은 시간이 계속 늘어나는 것을 막는다.
        let rate_bytes = {
            let samples = self.read_samples.lock().unwrap_or_else(|e| e.into_inner());
            match (samples.front(), samples.back()) {
                (Some((t0, b0)), Some((t1, b1))) => {
                    let dt = t1.duration_since(*t0).as_secs_f64();
                    let read = b1.saturating_sub(*b0);
                    if dt >= 1.0 && read >= 64 * 1024 {
                        Some(read as f64 / dt)
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };
        let eta_secs = match rate_bytes {
            Some(rate) if rate > 0.0 && bytes_total > bytes_done => {
                Some(((bytes_total - bytes_done) as f64 / rate).ceil() as u64)
            }
            Some(_) if bytes_total > 0 && bytes_done >= bytes_total => Some(0),
            _ => None,
        };
        ScanSnapshot {
            stage,
            done,
            total,
            percent,
            rate_bytes,
            eta_secs,
            cached: self.cached.load(Ordering::Relaxed),
            workers: self.workers.load(Ordering::Relaxed),
            plan_prefix: self.plan_prefix.load(Ordering::Relaxed),
            plan_full_max: self.plan_full_max.load(Ordering::Relaxed),
            bytes_done,
            bytes_total,
        }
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
    last_saved: Instant,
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
        let mut cache = Self { enabled, path, entries: HashMap::new(), dirty: false, last_saved: Instant::now() };
        cache.load();
        cache
    }

    pub fn load_default(enabled: bool) -> Self {
        let path = default_cache_path();
        let mut cache = Self { enabled, path, entries: HashMap::new(), dirty: false, last_saved: Instant::now() };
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
        self.save_if_due();
    }

    pub fn put_full(&mut self, file: &DupFile, hash: [u8; 32]) {
        if let Some(entry) = self.entry_mut(file) {
            entry.full = Some(hash);
        }
        self.save_if_due();
    }

    pub fn put_dhash(&mut self, file: &DupFile, value: Option<(u64, f64)>) {
        if let Some(entry) = self.entry_mut(file) {
            entry.dhash = Some(value.map(|(h, aspect)| (h, aspect.to_bits())));
        }
        self.save_if_due();
    }

    /// 긴 검사 중에 주기적으로 저장한다. 취소·종료해도 그때까지 계산한
    /// 해시를 잃지 않기 위해서다.
    pub fn save_if_due(&mut self) {
        if self.dirty && self.last_saved.elapsed().as_secs() >= 30 {
            self.save();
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
        self.last_saved = Instant::now();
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
/// 네트워크·회전 디스크(HDD)·USB는 디스크를 몰아붙이지 않게 2개까지만 쓴다.
/// HDD에서 일꾼이 많으면 헤드가 서로 끌어당겨 오히려 느려진다.
pub fn scan_workers<'a>(paths: impl IntoIterator<Item = &'a Path>) -> usize {
    let mut network = false;
    let mut slow_disk = false;
    // 드라이브 종류는 글자마다 한 번만 묻는다. 후보가 수십만 개여도
    // 파일마다 장치에 묻지 않는다.
    let mut probed: std::collections::HashSet<char> = std::collections::HashSet::new();
    for path in paths {
        let text = path.to_string_lossy();
        if text.starts_with("\\\\") || text.starts_with("//") {
            network = true;
            break;
        }
        if !slow_disk {
            let letter = text.chars().next().unwrap_or('\0').to_ascii_uppercase();
            if probed.insert(letter) {
                slow_disk = matches!(
                    crate::mypc::drive_kind_of(path),
                    crate::mypc::DriveKind::Hdd | crate::mypc::DriveKind::Usb
                );
            }
        }
    }
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    cores.clamp(1, if network || slow_disk { 2 } else { 4 })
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
    fn periodic_save_writes_without_explicit_save() {
        let dir = std::env::temp_dir().join(format!("rs-alldir-scan-cache-due-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scan-cache.txt");
        let file = DupFile { path: dir.join("a.bin"), size: 10, modified: 1 };
        let mut cache = ScanCache::at(path.clone(), true);
        cache.last_saved = Instant::now() - std::time::Duration::from_secs(31);
        cache.put_full(&file, [9; 32]);
        assert!(path.exists(), "주기 저장이 취소·종료 전에 파일을 남겨야 한다");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn byte_progress_and_stage_cache_reset() {
        let progress = ScanProgress::default();
        progress.set_plan(10, 100);
        progress.set_stage_bytes(STAGE_PREFIX, 10, 1_000);
        progress.add_cached(400);
        progress.add_read(100);
        let snap = progress.snapshot();
        assert_eq!(snap.plan_prefix, 10);
        assert_eq!(snap.plan_full_max, 100);
        assert_eq!(snap.percent, 50);
        assert_eq!(snap.cached, 1);
        assert!(snap.rate_bytes.is_none(), "표본이 적으면 계산 중이어야 한다");
        progress.set_stage_bytes(STAGE_FULL, 100, 5_000);
        let snap = progress.snapshot();
        assert_eq!(snap.cached, 0, "캐시 개수는 단계마다 초기화된다");
        assert_eq!(snap.percent, 0);
    }

    #[test]
    fn workers_are_capped_and_network_is_conservative() {
        assert!(scan_workers([Path::new("/photos")]) <= 4);
        assert!(scan_workers([Path::new(r"\\server\share")]) <= 2);
    }
}
