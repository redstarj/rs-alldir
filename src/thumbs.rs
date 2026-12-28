//! 이미지 썸네일 캐시: 경로+수정시간+크기를 열쇠로, 개수·바이트 상한 안에서 LRU로 버린다.
//!
//! 디코딩은 화면 스레드에서 하지 않는다. 화면 쪽은 [`ThumbCache::cached`]로
//! 이미 있는 것만 그리고, 없으면 [`ThumbCache::begin`]으로 표시한 뒤
//! 백그라운드에서 [`decode_thumb`]를 돌려 [`ThumbCache::finish`]로 넣는다.
//! 큰 이미지는 `image` 크레이트로 줄여 임시 PNG로 캐시하고 그 경로를
//! [`Thumb::Original`]로 돌려준다(gpui `img(path)`가 경로를 읽는다).
//! 캐시에서 밀려난 임시 파일은 지우고, 그 경로를 돌려줘 화면 쪽이
//! gpui 자산 캐시에서도 뺄 수 있게 한다.
//! 바이트·RGBA를 그대로 담는 [`Thumb::Bytes`]/[`Thumb::Decoded`]는
//! 경로 없는 이미지를 다룰 때를 위해 남겨 둔 것으로, 지금은 시험에서만 쓴다.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 썸네일 한 변의 기본 최대 크기.
pub const THUMB_SIZE: u32 = 96;
/// 기본 개수 상한.
pub const DEFAULT_CAPACITY: usize = 512;
/// 디코딩 결과·바이트 캐시의 기본 메모리 한도(0.17과 같은 32MiB).
pub const DEFAULT_BYTE_BUDGET: usize = 32 * 1024 * 1024;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "ico", "svg", "avif", "tif", "tiff"];

pub fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|e| IMAGE_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// 캐시 열쇠. 파일이 바뀌면(수정시간·크기) 다른 열쇠가 되어 옛 썸네일이 쓰이지 않는다.
/// 수정시간·크기는 목록을 읽을 때 이미 아는 값을 넘긴다(stat을 다시 부르지 않는다).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThumbKey {
    pub path: PathBuf,
    /// 유닉스 초. 모르면 0.
    pub modified: u64,
    pub len: u64,
    pub max_px: u32,
}

impl ThumbKey {
    pub fn new(path: &Path, modified: u64, len: u64, max_px: u32) -> ThumbKey {
        ThumbKey { path: path.to_path_buf(), modified, len, max_px }
    }

    /// 디스크에서 메타를 읽어 만든다. 목록 정보가 없을 때만 쓴다.
    #[cfg(test)]
    pub fn from_path(path: &Path, max_px: u32) -> ThumbKey {
        let meta = std::fs::metadata(path).ok();
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        ThumbKey::new(path, modified, meta.map(|m| m.len()).unwrap_or(0), max_px)
    }
}

/// 썸네일 하나. gpui `img`에는 경로를, 직접 그릴 때는 바이트/RGBA를 쓴다.
#[derive(Clone, Debug)]
pub enum Thumb {
    /// 축소본 임시 파일 경로, 또는 축소할 수 없을 때 원본 경로.
    Original(PathBuf),
    /// 원본 파일 바이트. (지금은 시험에서만 만든다.)
    #[allow(dead_code)]
    Bytes(Arc<Vec<u8>>),
    /// 축소 디코딩된 RGBA. (지금은 시험에서만 만든다.)
    #[allow(dead_code)]
    Decoded { width: u32, height: u32, rgba: Arc<Vec<u8>> },
    /// 영상 대표 장면 임시 파일과 재생시간(초).
    Video { path: PathBuf, duration: f64 },
}

impl Thumb {
    /// gpui `img(path)`에 넘길 경로. 바이트·RGBA만 있으면 `None`.
    #[cfg(test)]
    pub fn path(&self) -> Option<&Path> {
        match self {
            Thumb::Original(path) => Some(path),
            Thumb::Video { path, .. } => Some(path),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn is_original(&self) -> bool {
        matches!(self, Thumb::Original(_))
    }

    fn byte_len(&self) -> usize {
        match self {
            Thumb::Original(_) => 0,
            Thumb::Bytes(bytes) => bytes.len(),
            Thumb::Decoded { rgba, .. } => rgba.len(),
            Thumb::Video { .. } => 0,
        }
    }
}

/// 임시 썸네일을 두는 폴더.
fn thumb_dir() -> PathBuf {
    std::env::temp_dir().join("rs-alldir-gpui-thumbs")
}

/// 열쇠에 대한 임시 파일 경로. 수정시간·크기가 들어가 파일이 바뀌면 다른 파일이 된다.
fn temp_path(key: &ThumbKey) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.path.hash(&mut hasher);
    key.modified.hash(&mut hasher);
    key.len.hash(&mut hasher);
    key.max_px.hash(&mut hasher);
    thumb_dir().join(format!("{:x}.png", hasher.finish()))
}

/// 백그라운드에서 부른다: 축소본 임시 파일을 만들어 경로를 돌려준다.
/// 이미 만들어 둔 임시 파일이 있으면 디코딩하지 않고 그대로 쓴다.
/// 축소할 수 없으면(형식 미지원 등) 원본 경로를 돌려준다.
/// 백그라운드에서 부른다: 영상 대표 장면 한 장과 재생시간을 가져온다.
/// 임시 파일 옆에 재생시간을 적어 두어 다음 실행에서도 다시 디코딩하지 않는다.
pub fn decode_video_thumb(key: &ThumbKey) -> Option<(PathBuf, f64)> {
    let out = temp_path(key);
    let sidecar = out.with_extension("dur");
    if out.exists() {
        if let Ok(text) = std::fs::read_to_string(&sidecar) {
            if let Ok(duration) = text.trim().parse::<f64>() {
                return Some((out, duration));
            }
        }
    }
    let duration = crate::media_preview::capture_thumbnail(&key.path, &out, key.max_px)?;
    let _ = std::fs::write(&sidecar, duration.to_string());
    Some((out, duration))
}

pub fn decode_thumb(key: &ThumbKey) -> PathBuf {
    if !is_image(&key.path) {
        return key.path.clone();
    }
    let out = temp_path(key);
    if out.exists() {
        return out;
    }
    let Ok(img) = image::open(&key.path) else {
        return key.path.clone();
    };
    if std::fs::create_dir_all(thumb_dir()).is_err() {
        return key.path.clone();
    }
    // 원본이 작아도 축소본을 거친다: gpui 자산에 원본이 그대로 쌓이지 않게.
    let thumb = img.thumbnail(key.max_px, key.max_px);
    match thumb.save(&out) {
        Ok(()) => out,
        Err(_) => key.path.clone(),
    }
}

pub struct ThumbCache {
    entries: HashMap<ThumbKey, (Thumb, u64)>,
    /// (마지막으로 닿은 차례, 열쇠). 가장 오래된 것이 맨 앞이다. 닿을 때 O(log n).
    order: BTreeMap<(u64, ThumbKey), ()>,
    /// 백그라운드 디코딩 중인 열쇠. 같은 것을 두 번 만들지 않는다.
    pending: HashSet<ThumbKey>,
    /// 영상 섬네일은 한 번에 두 개까지만 만든다. 나머지는 화면이 다시 그려질 때 시작한다.
    video_inflight: usize,
    /// 그림 섬네일도 한 번에 네 개까지만 만든다. 빠르게 굴릴 때 화면 밖 그림까지
    /// 전부 디코딩하느라 보이는 그림이 늦어지는 것을 막는다.
    image_inflight: usize,
    tick: u64,
    capacity: usize,
    byte_budget: usize,
    bytes: usize,
    pub hits: u64,
    pub misses: u64,
}

impl Default for ThumbCache {
    fn default() -> Self {
        ThumbCache::new()
    }
}

impl ThumbCache {
    pub fn new() -> ThumbCache {
        ThumbCache::with_limits(DEFAULT_CAPACITY, DEFAULT_BYTE_BUDGET)
    }

    pub fn with_limits(capacity: usize, byte_budget: usize) -> ThumbCache {
        ThumbCache {
            entries: HashMap::new(),
            order: BTreeMap::new(),
            pending: HashSet::new(),
            video_inflight: 0,
            image_inflight: 0,
            tick: 0,
            capacity: capacity.max(1),
            byte_budget,
            bytes: 0,
            hits: 0,
            misses: 0,
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 이미 있는 썸네일의 `img`용 경로. 없으면 None(디코딩하지 않는다).
    pub fn cached(&mut self, key: &ThumbKey) -> Option<PathBuf> {
        match self.touch(key) {
            Some(Thumb::Original(path)) => {
                self.hits += 1;
                Some(path)
            }
            _ => {
                self.misses += 1;
                None
            }
        }
    }

    /// 디코딩을 시작하겠다고 표시한다. 이미 있거나 만드는 중이면 false.
    pub fn begin(&mut self, key: &ThumbKey) -> bool {
        if self.image_inflight >= 4 || self.entries.contains_key(key) {
            return false;
        }
        if self.pending.insert(key.clone()) {
            self.image_inflight += 1;
            true
        } else {
            false
        }
    }

    pub fn cached_video(&mut self, key: &ThumbKey) -> Option<(PathBuf, f64)> {
        match self.touch(key) {
            Some(Thumb::Video { path, duration }) if !path.as_os_str().is_empty() => Some((path, duration)),
            _ => None,
        }
    }

    pub fn begin_video(&mut self, key: &ThumbKey) -> bool {
        if self.video_inflight >= 2 || self.entries.contains_key(key) {
            return false;
        }
        if self.pending.insert(key.clone()) {
            self.video_inflight += 1;
            true
        } else {
            false
        }
    }

    pub fn finish_video(&mut self, key: ThumbKey, result: Option<(PathBuf, f64)>) -> Vec<PathBuf> {
        self.pending.remove(&key);
        self.video_inflight = self.video_inflight.saturating_sub(1);
        match result {
            Some((path, duration)) => self.insert(key, Thumb::Video { path, duration }),
            // 실패한 영상은 아이콘으로 조용히 돌아간다. 같은 화면에서 계속 다시 시도하지 않게
            // 재생시간 0인 빈 항목을 남겨 두고, 파일이 바뀌면 새 열쇠로 다시 시도한다.
            None => self.insert(key, Thumb::Video { path: PathBuf::new(), duration: 0.0 }),
        }
    }

    /// 백그라운드 디코딩 결과를 넣는다. 밀려난 임시 파일 경로들을 돌려준다
    /// (파일은 여기서 지우고, 화면 쪽은 gpui 자산에서도 빼야 한다).
    pub fn finish(&mut self, key: ThumbKey, path: PathBuf) -> Vec<PathBuf> {
        if self.pending.remove(&key) {
            self.image_inflight = self.image_inflight.saturating_sub(1);
        }
        // 같은 임시 파일을 다시 넣는 경우 지우지 않는다.
        if matches!(self.entries.get(&key), Some((Thumb::Original(old), _)) if *old == path) {
            self.touch(&key);
            return Vec::new();
        }
        self.insert(key, Thumb::Original(path))
    }

    /// 썸네일을 가져온다. 축소본이 없으면 원본 경로를 돌려주고 그 사실을 캐시한다.
    /// 동기 디코딩이라 시험에서만 쓴다.
    #[cfg(test)]
    pub fn get(&mut self, path: &Path, max_px: u32) -> Thumb {
        let key = ThumbKey::from_path(path, max_px);
        if let Some(thumb) = self.touch(&key) {
            self.hits += 1;
            return thumb;
        }
        self.misses += 1;
        let thumb = Thumb::Original(decode_thumb(&key));
        self.insert(key, thumb.clone());
        thumb
    }

    /// gpui `img`용 경로만 필요할 때. 동기 디코딩이라 시험에서만 쓴다.
    #[cfg(test)]
    pub fn path_for(&mut self, path: &Path, max_px: u32) -> PathBuf {
        match self.get(path, max_px) {
            Thumb::Original(original) => original,
            _ => path.to_path_buf(),
        }
    }

    /// 원본 바이트를 캐시해서 돌려준다(압축 안 이미지 등 경로가 없을 때와 같은 꼴).
    #[cfg(test)]
    pub fn load_bytes(&mut self, path: &Path) -> std::io::Result<Arc<Vec<u8>>> {
        let key = ThumbKey::from_path(path, 0);
        if let Some(Thumb::Bytes(bytes)) = self.touch(&key) {
            self.hits += 1;
            return Ok(bytes);
        }
        self.misses += 1;
        let bytes = Arc::new(std::fs::read(path)?);
        self.insert(key, Thumb::Bytes(bytes.clone()));
        Ok(bytes)
    }

    /// 축소 디코딩한 결과를 넣는다.
    #[cfg(test)]
    pub fn insert_decoded(&mut self, path: &Path, max_px: u32, width: u32, height: u32, rgba: Vec<u8>) -> Thumb {
        let thumb = Thumb::Decoded { width, height, rgba: Arc::new(rgba) };
        self.insert(ThumbKey::from_path(path, max_px), thumb.clone());
        thumb
    }

    /// 그 경로의 캐시를 전부 버린다(파일이 지워졌거나 바뀌었을 때).
    #[cfg(test)]
    pub fn invalidate(&mut self, path: &Path) {
        let keys: Vec<ThumbKey> = self.entries.keys().filter(|k| k.path == path).cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }

    fn touch(&mut self, key: &ThumbKey) -> Option<Thumb> {
        let (thumb, old_tick) = self.entries.get(key).map(|(t, tick)| (t.clone(), *tick))?;
        // 보이는 섬네일은 화면을 그릴 때마다 닿는다. 매번 순서 표를 고치면
        // 스크롤 중 같은 일을 반복하므로, 충분히 오래된 것만 최근으로 올린다.
        if self.tick.saturating_sub(old_tick) <= (self.capacity / 4).max(32) as u64 {
            return Some(thumb);
        }
        self.order.remove(&(old_tick, key.clone()));
        self.tick += 1;
        let tick = self.tick;
        if let Some(slot) = self.entries.get_mut(key) {
            slot.1 = tick;
        }
        self.order.insert((tick, key.clone()), ());
        Some(thumb)
    }

    /// 넣고, 상한을 넘으면 오래된 것부터 버린다. 버린 임시 파일 경로를 돌려준다.
    fn insert(&mut self, key: ThumbKey, thumb: Thumb) -> Vec<PathBuf> {
        if thumb.byte_len() > self.byte_budget {
            return Vec::new(); // 한 장이 한도를 넘으면 캐시하지 않는다.
        }
        let mut evicted = Vec::new();
        if let Some(path) = self.remove(&key) {
            evicted.push(path);
        }
        self.bytes += thumb.byte_len();
        self.tick += 1;
        let tick = self.tick;
        self.entries.insert(key.clone(), (thumb, tick));
        self.order.insert((tick, key), ());
        while self.entries.len() > self.capacity || self.bytes > self.byte_budget {
            // 방금 넣은 것 하나만 남았으면 그건 지킨다.
            if self.entries.len() == 1 {
                break;
            }
            let Some(((_, oldest), _)) = self.order.pop_first() else { break };
            if let Some(path) = self.remove_entry(&oldest) {
                evicted.push(path);
            }
        }
        evicted
    }

    fn remove(&mut self, key: &ThumbKey) -> Option<PathBuf> {
        if let Some((_, tick)) = self.entries.get(key) {
            let tick = *tick;
            self.order.remove(&(tick, key.clone()));
        }
        self.remove_entry(key)
    }

    /// 항목을 빼고, 임시 파일이면 지운 뒤 그 경로를 돌려준다.
    fn remove_entry(&mut self, key: &ThumbKey) -> Option<PathBuf> {
        let (old, _) = self.entries.remove(key)?;
        self.bytes = self.bytes.saturating_sub(old.byte_len());
        match old {
            Thumb::Video { path, .. } if !path.as_os_str().is_empty() && path.starts_with(thumb_dir()) => {
                let _ = std::fs::remove_file(path.with_extension("dur"));
                let _ = std::fs::remove_file(&path);
                Some(path)
            }
            Thumb::Original(path) if path != key.path && path.starts_with(thumb_dir()) => {
                let _ = std::fs::remove_file(&path);
                Some(path)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(tag: &str, name: &str, contents: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rsalldir_gpui_thumbs_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn falls_back_to_original_path_and_caches() {
        let path = file("orig", "a.png", b"not really a png");
        assert!(is_image(&path) && !is_image(Path::new("a.txt")));
        let mut cache = ThumbCache::new();
        let thumb = cache.get(&path, THUMB_SIZE);
        assert!(thumb.is_original());
        assert_eq!(thumb.path(), Some(path.as_path()));
        assert_eq!(cache.path_for(&path, THUMB_SIZE), path);
        assert_eq!((cache.hits, cache.misses), (1, 1));
        let bytes = cache.load_bytes(&path).unwrap();
        assert_eq!(&*bytes, b"not really a png");
    }

    #[test]
    fn changed_file_gets_a_new_key() {
        let path = file("changed", "b.png", b"1234");
        let mut cache = ThumbCache::new();
        cache.insert_decoded(&path, 96, 2, 2, vec![0; 16]);
        assert!(matches!(cache.get(&path, 96), Thumb::Decoded { .. }));
        std::fs::write(&path, b"12345678").unwrap(); // 크기 변경
        assert!(cache.get(&path, 96).is_original(), "바뀐 파일은 옛 썸네일을 쓰지 않는다");
        // 수정시간만 달라도 다른 열쇠다.
        let a = ThumbKey::new(&path, 100, 8, 96);
        let b = ThumbKey::new(&path, 101, 8, 96);
        assert_ne!(a, b);
        assert_ne!(temp_path(&a), temp_path(&b), "임시 파일 이름에도 수정시간이 들어간다");
    }

    #[test]
    fn capacity_and_byte_budget_evict_oldest() {
        let mut cache = ThumbCache::with_limits(2, 100);
        let paths: Vec<PathBuf> = (0..3).map(|i| file("lru", &format!("{i}.png"), b"x")).collect();
        for path in &paths {
            cache.insert_decoded(path, 96, 5, 5, vec![0; 40]);
        }
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&paths[0], 96).is_original(), "가장 오래된 것이 버려졌다");
        cache.invalidate(&paths[2]);
        assert!(cache.get(&paths[2], 96).is_original());
    }

    #[test]
    fn pending_is_not_started_twice_and_evicted_temp_files_are_removed() {
        let mut cache = ThumbCache::with_limits(1, DEFAULT_BYTE_BUDGET);
        let key = ThumbKey::new(Path::new("/x/a.png"), 1, 2, 96);
        assert!(cache.begin(&key));
        assert!(!cache.begin(&key), "만드는 중에는 또 시작하지 않는다");
        assert_eq!(cache.cached(&key), None);
        let temp = thumb_dir().join("rsalldir-test-evicted.png");
        std::fs::create_dir_all(thumb_dir()).unwrap();
        std::fs::write(&temp, b"x").unwrap();
        assert!(cache.finish(key.clone(), temp.clone()).is_empty());
        assert_eq!(cache.cached(&key), Some(temp.clone()));
        assert!(!cache.begin(&key), "이미 있으면 시작하지 않는다");
        // 상한을 넘겨 넣으면 오래된 임시 파일이 지워지고 경로가 돌아온다.
        let other = ThumbKey::new(Path::new("/x/b.png"), 1, 2, 96);
        let evicted = cache.finish(other, PathBuf::from("/x/b.png"));
        assert_eq!(evicted, vec![temp.clone()]);
        assert!(!temp.exists());
    }

    #[test]
    fn image_decode_is_capped_at_four() {
        let mut cache = ThumbCache::new();
        let keys: Vec<ThumbKey> = (0..5).map(|i| ThumbKey::new(Path::new(&format!("/x/{i}.png")), 1, 2, 96)).collect();
        for key in &keys[..4] {
            assert!(cache.begin(key));
        }
        assert!(!cache.begin(&keys[4]), "다섯 번째는 앞 작업이 끝날 때까지 기다린다");
        cache.finish(keys[0].clone(), PathBuf::from("/x/0.png"));
        assert!(cache.begin(&keys[4]));
    }
}
