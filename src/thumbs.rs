//! 이미지 썸네일 캐시: 경로+수정시간+크기를 열쇠로, 개수·바이트 상한 안에서 LRU로 버린다.
//!
//! 주의: 지금 Cargo.toml에 `image` 크레이트가 직접 의존성으로 없다(pdfium 경유 전이 의존만 있음).
//! 그래서 축소 디코딩은 하지 않고 [`Thumb::Original`]로 원본 경로를 돌려준다 —
//! gpui `img(path)`가 원본을 읽어 줄여 보여 준다. `image`를 추가하면
//! 디코딩한 결과를 [`ThumbCache::insert_decoded`]로 넣어 같은 캐시를 쓸 수 있다.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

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
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub len: u64,
    pub max_px: u32,
}

impl ThumbKey {
    pub fn from_path(path: &Path, max_px: u32) -> ThumbKey {
        let meta = std::fs::metadata(path).ok();
        ThumbKey {
            path: path.to_path_buf(),
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            len: meta.map(|m| m.len()).unwrap_or(0),
            max_px,
        }
    }
}

/// 썸네일 하나. gpui `img`에는 [`Thumb::path`]를, 직접 그릴 때는 바이트/RGBA를 쓴다.
#[derive(Clone, Debug)]
pub enum Thumb {
    /// 축소본이 없어 원본을 그대로 쓴다(현재 기본 동작).
    Original(PathBuf),
    /// 원본 파일 바이트.
    Bytes(Arc<Vec<u8>>),
    /// 축소 디코딩된 RGBA(`image` 크레이트 추가 후).
    Decoded { width: u32, height: u32, rgba: Arc<Vec<u8>> },
}

impl Thumb {
    /// gpui `img(path)`에 넘길 경로. 바이트·RGBA만 있으면 `None`.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Thumb::Original(path) => Some(path),
            _ => None,
        }
    }

    pub fn is_original(&self) -> bool {
        matches!(self, Thumb::Original(_))
    }

    fn byte_len(&self) -> usize {
        match self {
            Thumb::Original(_) => 0,
            Thumb::Bytes(bytes) => bytes.len(),
            Thumb::Decoded { rgba, .. } => rgba.len(),
        }
    }
}

pub struct ThumbCache {
    entries: HashMap<ThumbKey, Thumb>,
    /// 오래된 것부터. 닿을 때마다 뒤로 보낸다.
    order: VecDeque<ThumbKey>,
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
            order: VecDeque::new(),
            capacity: capacity.max(1),
            byte_budget,
            bytes: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
    }

    /// 썸네일을 가져온다. 축소본이 없으면 원본 경로를 돌려주고 그 사실을 캐시한다.
    pub fn get(&mut self, path: &Path, max_px: u32) -> Thumb {
        let key = ThumbKey::from_path(path, max_px);
        if let Some(thumb) = self.touch(&key) {
            self.hits += 1;
            return thumb;
        }
        self.misses += 1;
        // image 크레이트로 축소해 임시 png로 캐시한다 (gpui img는 경로가 필요).
        let thumb = match decode_thumb(path, max_px) {
            Some(p) => Thumb::Original(p),
            None => Thumb::Original(path.to_path_buf()),
        };
        self.insert(key, thumb.clone());
        thumb
    }

    /// gpui `img`용 경로만 필요할 때.
    pub fn path_for(&mut self, path: &Path, max_px: u32) -> PathBuf {
        match self.get(path, max_px) {
            Thumb::Original(original) => original,
            // 축소본만 캐시에 있으면 원본 경로로 되돌아간다(img는 파일 경로가 필요하다).
            _ => path.to_path_buf(),
        }
    }

    /// 원본 바이트를 캐시해서 돌려준다(압축 안 이미지 등 경로가 없을 때와 같은 꼴).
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

    /// 축소 디코딩한 결과를 넣는다(`image` 크레이트를 붙인 뒤 디코딩 쪽에서 부른다).
    pub fn insert_decoded(&mut self, path: &Path, max_px: u32, width: u32, height: u32, rgba: Vec<u8>) -> Thumb {
        let thumb = Thumb::Decoded { width, height, rgba: Arc::new(rgba) };
        self.insert(ThumbKey::from_path(path, max_px), thumb.clone());
        thumb
    }

    /// 그 경로의 캐시를 전부 버린다(파일이 지워졌거나 바뀌었을 때).
    pub fn invalidate(&mut self, path: &Path) {
        let keys: Vec<ThumbKey> = self.entries.keys().filter(|k| k.path == path).cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }

    fn touch(&mut self, key: &ThumbKey) -> Option<Thumb> {
        let thumb = self.entries.get(key)?.clone();
        if let Some(at) = self.order.iter().position(|k| k == key) {
            self.order.remove(at);
            self.order.push_back(key.clone());
        }
        Some(thumb)
    }

    fn insert(&mut self, key: ThumbKey, thumb: Thumb) {
        if thumb.byte_len() > self.byte_budget {
            return; // 한 장이 한도를 넘으면 캐시하지 않는다.
        }
        self.remove(&key);
        self.bytes += thumb.byte_len();
        self.entries.insert(key.clone(), thumb);
        self.order.push_back(key);
        self.evict();
    }

    fn remove(&mut self, key: &ThumbKey) {
        if let Some(old) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(old.byte_len());
        }
        if let Some(at) = self.order.iter().position(|k| k == key) {
            self.order.remove(at);
        }
    }

    fn evict(&mut self) {
        while self.entries.len() > self.capacity || self.bytes > self.byte_budget {
            let Some(oldest) = self.order.front().cloned() else { break };
            // 방금 넣은 것 하나만 남았으면 그건 지킨다.
            if self.entries.len() == 1 {
                break;
            }
            self.remove(&oldest);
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
}

fn decode_thumb(path: &Path, max_px: u32) -> Option<PathBuf> {
    if !is_image(path) { return None; }
    let img = image::open(path).ok()?;
    if img.width() <= max_px && img.height() <= max_px { return None; }
    let thumb = img.thumbnail(max_px, max_px);
    let dir = std::env::temp_dir().join("rs-alldir-gpui-thumbs");
    std::fs::create_dir_all(&dir).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    use std::hash::{Hash, Hasher};
    path.hash(&mut hasher); max_px.hash(&mut hasher);
    if let Ok(md) = std::fs::metadata(path) { md.len().hash(&mut hasher); }
    let out = dir.join(format!("{:x}.png", hasher.finish()));
    if !out.exists() { thumb.save(&out).ok()?; }
    Some(out)
}
