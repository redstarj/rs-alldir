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
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::index_store::Index;

pub const CACHE_VERSION: &str = "QH_INDEX_V1";
pub const CACHE_FILE_NAME: &str = "index-cache-v1.txt";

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

/// 색인을 캐시 파일에 저장한다. 경로는 정렬해서 결정적으로 쓴다.
pub fn save_cache(path: &Path, home: &Path, index: &Index) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // 색인이 크면 파일이 수십 MB라서 통째로 만들지 않고 흘려 쓴다.
    // 임시 파일에 다 쓴 뒤 바꿔 넣는다: 쓰다 끊겨도 반쪽짜리 캐시가 남지 않는다.
    // 저장이 겹쳐도 서로의 임시 파일을 건드리지 않게 번호를 붙인다.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let temp = path.with_extension(format!("tmp{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut out = std::io::BufWriter::new(fs::File::create(&temp)?);
    writeln!(out, "{CACHE_VERSION}")?;
    writeln!(out, "{}", home.to_string_lossy())?;
    index.visit_sorted(|e, full| writeln!(out, "{}\t{}\t0\t{}", e.size(), e.secs(), full.to_string_lossy()))?;
    out.flush()?;
    drop(out);
    fs::rename(&temp, path)
}

/// 캐시 파일을 한 줄씩 읽어 `add`(경로, 크기, 수정시간)에 넘긴다.
/// 파일이 없거나 버전·홈이 안 맞으면 아무것도 넘기지 않고 false.
pub fn load_cache(path: &Path, home: &Path, mut add: impl FnMut(&Path, u64, u64)) -> bool {
    let Ok(file) = fs::File::open(path) else { return false };
    let mut lines = std::io::BufReader::new(file).lines().map_while(Result::ok);
    if lines.next().as_deref() != Some(CACHE_VERSION) || lines.next().map(PathBuf::from).as_deref() != Some(home) {
        return false;
    }
    for line in lines {
        let mut parts = line.splitn(4, '\t');
        let number = |p: Option<&str>| p.and_then(|t| t.parse::<u64>().ok());
        let (Some(size), Some(secs), Some(_), Some(file)) = (number(parts.next()), number(parts.next()), number(parts.next()), parts.next()) else {
            continue;
        };
        add(Path::new(file), size, secs);
    }
    true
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

    #[test]
    fn save_load_roundtrip() {
        let file = temp_cache();
        let home = PathBuf::from("/home/user");
        let mut index = Index::default();
        index.insert(Path::new("/home/user/b.txt"), 20, 100);
        index.insert(Path::new("/home/user/a.txt"), 10, 99);
        save_cache(&file, &home, &index).unwrap();
        let mut loaded = Vec::new();
        assert!(load_cache(&file, &home, |p, size, secs| loaded.push((p.to_path_buf(), size, secs))), "캐시를 읽어야 한다");
        // 저장할 때 정렬되므로 a.txt가 먼저 온다.
        let names: Vec<_> = loaded.iter().map(|l| (l.0.file_name().unwrap().to_string_lossy().into_owned(), l.1, l.2)).collect();
        assert_eq!(names, [("a.txt".to_string(), 10, 99), ("b.txt".to_string(), 20, 100)]);
        assert!(!load_cache(&file, Path::new("/other/home"), |_, _, _| panic!("다른 홈의 캐시")));
    }

    #[test]
    fn wrong_version_is_ignored() {
        let file = temp_cache();
        fs::write(&file, "QH_INDEX_V0\n/home/user\n10\t99\t0\t/home/user/a.txt\n")
            .unwrap();
        assert!(!load_cache(&file, Path::new("/home/user"), |_, _, _| panic!("읽으면 안 된다")));
    }

    #[test]
    fn missing_file_returns_none() {
        let file = temp_cache();
        assert!(!load_cache(&file, Path::new("/home/user"), |_, _, _| panic!("읽으면 안 된다")));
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
