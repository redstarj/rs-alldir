//! 검색 인덱스 디스크 캐시 (4단계).
//!
//! 시작할 때 캐시가 있으면 먼저 읽어서 검색을 바로 쓸 수 있게 하고,
//! 백그라운드 전체 스캔이 끝나면 실제 디스크 상태와 비교해 캐시를 다시 쓴다.
//!
//! 형식 (텍스트, 1줄 1항목):
//! ```text
//! QH_INDEX_V1
//! <홈 디렉터리 경로>
//! <크기>\t<수정시간 초>\t<수정시간 나노초>\t<파일 경로>
//! ...
//! ```
//! 버전이나 홈 디렉터리가 안 맞으면 캐시를 무시하고 처음부터 스캔한다.

use std::fs;
use std::path::{Path, PathBuf};

pub const CACHE_VERSION: &str = "QH_INDEX_V1";
pub const CACHE_FILE_NAME: &str = "index-cache-v1.txt";

/// 캐시에 저장하는 항목 하나. 경로 + 크기 + 수정시간을 함께 저장해
/// 다음 실행 때 파일이 바뀌었는지 알 수 있게 한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub path: PathBuf,
    pub len: u64,
    pub mtime_secs: u64,
    pub mtime_nanos: u32,
}

/// 캐시 파일 위치: OS 캐시 디렉터리 아래
/// `rs-alldir/index-cache-v1.txt`.
/// (Linux: `~/.cache/...`, Windows: `%LOCALAPPDATA%/...`)
pub fn cache_path() -> PathBuf {
    let base = dirs::cache_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
        .unwrap_or_else(|| PathBuf::from(".cache"));
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    data_dir(exe.as_deref(), base).join(CACHE_FILE_NAME)
}

/// 설정·색인을 둘 폴더. 실행 파일 옆에 `portable.txt`가 있으면 그 옆의 `data`를 쓴다 (포터블 모드).
fn data_dir(exe_dir: Option<&Path>, local: PathBuf) -> PathBuf {
    match exe_dir {
        Some(dir) if dir.join("portable.txt").is_file() => dir.join("data"),
        _ => local.join("rs-alldir"),
    }
}

/// 항목들을 캐시 파일에 저장한다. 경로는 정렬해서 결정적으로 쓴다.
pub fn save_cache(path: &Path, home: &Path, entries: &[IndexEntry]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut sorted: Vec<&IndexEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out = String::new();
    out.push_str(CACHE_VERSION);
    out.push('\n');
    out.push_str(&home.to_string_lossy());
    out.push('\n');
    for e in sorted {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            e.len,
            e.mtime_secs,
            e.mtime_nanos,
            e.path.to_string_lossy()
        ));
    }
    fs::write(path, out)
}

/// 캐시 파일을 읽는다. 버전/홈이 안 맞거나 파일이 없으면 None.
/// 반환값은 (저장된 홈 디렉터리, 항목 목록)이다.
pub fn load_cache(path: &Path) -> Option<(PathBuf, Vec<IndexEntry>)> {
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let version = lines.next()?;
    if version != CACHE_VERSION {
        return None;
    }
    let home = PathBuf::from(lines.next()?);
    let mut entries = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(4, '\t');
        let len: u64 = parts.next()?.parse().ok()?;
        let secs: u64 = parts.next()?.parse().ok()?;
        let nanos: u32 = parts.next()?.parse().ok()?;
        let path_str = parts.next()?;
        entries.push(IndexEntry {
            path: PathBuf::from(path_str),
            len,
            mtime_secs: secs,
            mtime_nanos: nanos,
        });
    }
    Some((home, entries))
}

/// 파일 메타데이터를 (크기, 수정시간 초, 수정시간 나노초)로 바꾼다.
pub fn meta_of(path: &Path) -> Option<(u64, u64, u32)> {
    meta_from(&fs::metadata(path).ok()?)
}

pub fn meta_from(md: &fs::Metadata) -> Option<(u64, u64, u32)> {
    let mtime = md.modified().ok()?;
    let dur = mtime
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    Some((md.len(), dur.as_secs(), dur.subsec_nanos()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_cache() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("qh_cache_{n}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join(CACHE_FILE_NAME)
    }

    fn sample_entries() -> Vec<IndexEntry> {
        vec![
            IndexEntry {
                path: PathBuf::from("/home/user/b.txt"),
                len: 20,
                mtime_secs: 100,
                mtime_nanos: 5,
            },
            IndexEntry {
                path: PathBuf::from("/home/user/a.txt"),
                len: 10,
                mtime_secs: 99,
                mtime_nanos: 0,
            },
        ]
    }

    #[test]
    fn save_load_roundtrip() {
        let file = temp_cache();
        let home = PathBuf::from("/home/user");
        save_cache(&file, &home, &sample_entries()).unwrap();
        let (loaded_home, loaded) = load_cache(&file).expect("캐시를 읽어야 한다");
        assert_eq!(loaded_home, home);
        assert_eq!(loaded.len(), 2);
        // 저장할 때 정렬되므로 a.txt가 먼저 온다.
        assert_eq!(loaded[0].path, PathBuf::from("/home/user/a.txt"));
        assert_eq!(loaded[0].len, 10);
        assert_eq!(loaded[1].path, PathBuf::from("/home/user/b.txt"));
        assert_eq!(loaded[1].mtime_secs, 100);
        assert_eq!(loaded[1].mtime_nanos, 5);
    }

    #[test]
    fn wrong_version_is_ignored() {
        let file = temp_cache();
        fs::write(&file, "QH_INDEX_V0\n/home/user\n10\t99\t0\t/home/user/a.txt\n")
            .unwrap();
        assert!(load_cache(&file).is_none());
    }

    #[test]
    fn missing_file_returns_none() {
        let file = temp_cache();
        assert!(load_cache(&file).is_none());
    }
}

#[cfg(test)]
mod portable_tests {
    use super::*;

    #[test]
    fn a_portable_marker_keeps_settings_next_to_the_program() {
        let dir = std::env::temp_dir().join(format!("qh_portable_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let local = dir.join("local");
        assert_eq!(data_dir(Some(&dir), local.clone()), local.join("rs-alldir"));
        fs::write(dir.join("portable.txt"), "").unwrap();
        assert_eq!(data_dir(Some(&dir), local), dir.join("data"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
