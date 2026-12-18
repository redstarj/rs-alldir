//! 검색: 색인이 있으면 색인에서, 없으면 폴더 순회.
use std::path::PathBuf;

#[derive(Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub is_dir: bool,
    /// 크기(바이트)와 수정 시각(유닉스 초). 모르면 0.
    pub size: u64,
    pub secs: u64,
}

/// 검색 창에 보여 줄 한 줄. 크기와 수정 시각은 색인에 든 값이다.
#[derive(Clone)]
pub struct Found {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub secs: u64,
}

/// roots 아래를 순회하며 이름·종류 조건에 맞는 항목을 모은다 (최대 limit).
/// 이름 조건이 비어 있어도 종류만으로 찾는다 (둘 다 비면 아무것도 찾지 않는다).
pub fn search_walk_kinds(roots: &[PathBuf], query: &str, kinds: u8, limit: usize) -> Vec<SearchHit> {
    let q = crate::query::Query::new(query);
    if q.is_empty() && kinds == 0 {
        return Vec::new();
    }
    let want_folders = kinds & crate::kinds::Kind::Folder.bit() != 0;
    let mut hits = Vec::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if hits.len() >= limit || visited > 300_000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.filter_map(|e| e.ok()) {
            visited += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let real_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let is_dir = real_dir || path.is_dir();
            let kind_ok = kinds == 0 || (is_dir && want_folders) || (!is_dir && crate::kinds::name_in(kinds, &name));
            if kind_ok && (q.is_empty() || q.matches(&name)) {
                let (size, secs) = entry
                    .metadata()
                    .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
                    .unwrap_or((0, 0));
                hits.push(SearchHit { path: path.clone(), is_dir, size: if is_dir { 0 } else { size }, secs });
                if hits.len() >= limit {
                    break;
                }
            }
            if real_dir {
                stack.push(path);
            }
        }
    }
    hits
}
