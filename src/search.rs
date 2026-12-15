//! 검색: 색인이 있으면 색인에서, 없으면 폴더 순회.
use std::path::PathBuf;

#[derive(Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// 검색 창에 보여 줄 한 줄. 크기와 수정 시각은 색인에 든 값이다.
#[derive(Clone)]
pub struct Found {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub secs: u64,
}

/// roots 아래를 순회하며 이름에 query가 포함된 항목 수집 (최대 limit).
pub fn search_walk(roots: &[PathBuf], query: &str, limit: usize) -> Vec<SearchHit> {
    let q = crate::query::Query::new(query);
    let mut hits = Vec::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if hits.len() >= limit || visited > 200_000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.filter_map(|e| e.ok()) {
            visited += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.path().is_dir();
            if !q.is_empty() && q.matches(&name) {
                hits.push(SearchHit { path: entry.path(), is_dir });
                if hits.len() >= limit {
                    break;
                }
            }
            if is_dir {
                stack.push(entry.path());
            }
        }
    }
    hits
}
