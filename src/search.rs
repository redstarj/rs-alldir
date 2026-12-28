//! 검색: 색인이 있으면 색인에서, 없으면 폴더 순회.
use std::path::PathBuf;

#[derive(Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub is_dir: bool,
    /// 크기(바이트)와 수정 시각(유닉스 초). 모르면 0.
    pub size: u64,
    pub secs: u64,
    /// 문서 내부 검색에서 맞은 둘레 글. 이름 검색이면 비어 있다.
    pub snippet: String,
}

/// 검색 창에 보여 줄 한 줄. 크기와 수정 시각은 색인에 든 값이다.
#[derive(Clone)]
pub struct Found {
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub secs: u64,
    /// 문서 내부 검색에서 맞은 둘레 글. 이름 검색이면 비어 있다.
    pub snippet: String,
}

/// 멈추라는 표시가 섰는지.
fn stopped(cancel: Option<&std::sync::atomic::AtomicBool>) -> bool {
    cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
}

/// roots 아래를 순회하며 이름·종류 조건에 맞는 항목을 모은다 (최대 limit).
/// 이름 조건이 비어 있어도 종류만으로 찾는다 (둘 다 비면 아무것도 찾지 않는다).
/// `cancel`이 서면 그때까지 찾은 것만 돌려준다(새 검색·Esc·닫기).
pub fn search_walk_kinds(roots: &[PathBuf], query: &str, kinds: u8, limit: usize, cancel: Option<&std::sync::atomic::AtomicBool>) -> Vec<SearchHit> {
    let q = crate::query::Query::new(query);
    if q.is_empty() && kinds == 0 {
        return Vec::new();
    }
    let want_folders = kinds & crate::kinds::Kind::Folder.bit() != 0;
    let mut hits = Vec::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if hits.len() >= limit || visited > 300_000 || stopped(cancel) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.filter_map(|e| e.ok()) {
            visited += 1;
            // 한 폴더에 수십만 개가 있어도 바로 멈추게, 몇백 개마다 살핀다.
            if visited % 256 == 0 && stopped(cancel) {
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let real_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let is_dir = real_dir || path.is_dir();
            let kind_ok = kinds == 0 || (is_dir && want_folders) || (!is_dir && crate::kinds::name_in(kinds, &name));
            // 크기·날짜 조건이 있을 때만, 이름만으로 확실히 아닌 것을 거른 뒤에 메타데이터를 읽는다.
            let mut meta = None;
            let name_ok = kind_ok
                && (q.is_empty()
                    || if q.has_meta() {
                        q.matches(&name) && {
                            let (size, secs) = entry
                                .metadata()
                                .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
                                .unwrap_or((0, 0));
                            meta = Some((size, secs));
                            q.matches_path(&name, if is_dir { 0 } else { size }, secs, &path)
                        }
                    } else {
                        q.matches(&name)
                    });
            if name_ok {
                let (size, secs) = meta.unwrap_or_else(|| {
                    entry
                        .metadata()
                        .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
                        .unwrap_or((0, 0))
                });
                hits.push(SearchHit { path: path.clone(), is_dir, size: if is_dir { 0 } else { size }, secs, snippet: String::new() });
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

/// 문서 내부 검색에서 읽을 파일인지. 문서 형식과 글 파일만 본다.
pub fn is_searchable_content(path: &std::path::Path) -> bool {
    if crate::docview::is_document(path) || crate::pdftext::is_pdf(path) {
        return true;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(
        ext.as_str(),
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "config" | "properties" | "env" | "props" | "inf" | "reg" | "url" | "desktop" | "json" | "xml" | "csv" | "toml" | "yaml" | "yml" | "rs" | "py"
            | "js" | "ts" | "html" | "css" | "sh" | "bat" | "ps1" | "c" | "cpp" | "h" | "java" | "go" | "srt"
    )
}

/// 파일 하나의 글. 문서면 구조를 평문으로, 글 파일이면 앞부분만 읽는다.
fn content_text(path: &std::path::Path) -> Option<String> {
    if crate::pdftext::is_pdf(path) {
        return crate::pdftext::extract(path);
    }
    if let Some(document) = crate::docview::extract(path) {
        return document.ok();
    }
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(1024 * 1024).read_to_end(&mut bytes).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(match std::str::from_utf8(&bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(&bytes).0.into_owned(),
    })
}

/// 낱말이 모두 들어 있으면 첫 낱말 둘레의 한 토막을 돌려준다.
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

/// 문서 내용 검색 진행 숫자. 백그라운드가 올리고 화면이 읽는다.
/// 화면이 `cancel`을 부르면 백그라운드가 다음 파일 전에 멈춘다.
/// 한 번의 문서 내용 검색에서 읽는 파일 수 상한. 문서 내용 전용 색인은 없어
/// (설정의 문서 내용 색인은 읽은 글 캐시다) 후보를 하나씩 읽어야 하므로,
/// 최근 수정한 파일부터 이만큼까지만 읽고 나머지는 화면에 알린다.
pub const CONTENT_LIMIT: usize = 5_000;

#[derive(Default)]
pub struct ContentProgress {
    pub done: std::sync::atomic::AtomicUsize,
    pub total: std::sync::atomic::AtomicUsize,
    pub cancelled: std::sync::atomic::AtomicBool,
    /// 상한에 걸리기 전 후보 전체 수. 0이면 안 걸렸고, usize::MAX면 더 있는데 수를 모른다.
    pub capped_total: std::sync::atomic::AtomicUsize,
}

impl ContentProgress {
    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_total(&self, total: usize) {
        self.done.store(0, std::sync::atomic::Ordering::SeqCst);
        self.total.store(total, std::sync::atomic::Ordering::SeqCst);
    }
    pub fn tick(&self) {
        self.done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn set_capped(&self, total: usize) {
        self.capped_total.store(total, std::sync::atomic::Ordering::SeqCst);
    }
    /// 상한에 걸렸으면 후보 전체 수(모르면 usize::MAX).
    pub fn capped(&self) -> Option<usize> {
        match self.capped_total.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            n => Some(n),
        }
    }
    pub fn snapshot(&self) -> (usize, usize) {
        // 전체를 먼저 읽고 본 수를 전체 안으로 자른다.
        // 따로 읽으면 처음에 본 수가 전체보다 크게 보이는 깨진 숫자가 나온다.
        let total = self.total.load(std::sync::atomic::Ordering::SeqCst);
        let done = self.done.load(std::sync::atomic::Ordering::SeqCst).min(total);
        (done, total)
    }
}

/// 상한에 걸렸을 때 상태 줄에 붙일 안내. 안 걸렸으면 빈 글이다.
pub fn capped_note(progress: Option<&ContentProgress>) -> String {
    match progress.and_then(|p| p.capped()) {
        Some(usize::MAX) => tf!(
            " · 최근 수정한 {}개까지만 읽음 (문서 후보가 더 있음)",
            crate::format::fmt_count(CONTENT_LIMIT as u64)
        ),
        Some(total) => tf!(
            " · 최근 수정한 {}개까지만 읽음 (문서 후보 {}개)",
            crate::format::fmt_count(CONTENT_LIMIT as u64),
            crate::format::fmt_count(total as u64)
        ),
        None => String::new(),
    }
}

/// 후보 파일들의 내용에서 찾는다. 파일 수 상한 안에서만 읽는다 (백그라운드에서 부른다).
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
    let terms = crate::query::Query::content_terms(query);
    let classify_query = crate::query::Query::new(query);
    if let Some(p) = progress {
        p.set_total(candidates.len().min(CONTENT_LIMIT));
        if candidates.len() > CONTENT_LIMIT {
            p.set_capped(candidates.len());
        }
    }
    if terms.is_empty() {
        return Vec::new();
    }
    let candidates: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| {
            !classify_query.has_classify()
                || classify_query.matches_path(
                    &path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                    std::fs::metadata(path)
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs()),
                    path,
                )
        })
        .take(CONTENT_LIMIT)
        .collect();
    // 병렬처리 옵션이 켜졌으면 후보를 코어에 나눠 읽는다. 결과 순서는 후보 순서 그대로다.
    // 이미 limit만큼 찾았으면 남은 파일은 읽지 않는다(순차 때와 같은 조기 종료).
    let found = std::sync::atomic::AtomicUsize::new(0);
    let results = crate::parallel::map_ordered(&candidates, |path| {
        if found.load(std::sync::atomic::Ordering::Relaxed) >= limit || progress.is_some_and(|p| p.is_cancelled()) {
            return None;
        }
        let text = content_text(path);
        if let Some(p) = progress {
            p.tick();
        }
        let snippet = snippet_of(&text?, &terms)?;
        found.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (size, secs) = std::fs::metadata(path)
            .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
            .unwrap_or((0, 0));
        Some(SearchHit { path: path.clone(), is_dir: false, size, secs, snippet })
    });
    let hits: Vec<SearchHit> = results.into_iter().flatten().take(limit).collect();
    if candidates.len() >= 1_000 {
        // 후보 경로와 추출한 글이 잡았던 메모리를 윈도우에 돌려준다.
        crate::memtrim::trim("content-search");
    }
    hits
}

/// 폴더 아래 문서·글 파일 내용에서 찾는다 (백그라운드에서 부른다).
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
    let candidates = collect_content_candidates(roots, progress);
    search_contents_in_progress(candidates, query, limit, progress)
}

/// 폴더 아래 문서·글 파일 후보를 최근 수정한 순으로 모아 상한까지 자른다.
/// 상한보다 많이 모으는 것은, 순회 순서대로 앞부분만 읽으면 엉뚱한 폴더만
/// 뒤지는 일이 생기기 때문이다. 상한에 걸리면 진행 표시에 남긴다.
pub(crate) fn collect_content_candidates(roots: &[PathBuf], progress: Option<&ContentProgress>) -> Vec<PathBuf> {
    // 최근 수정한 상한만큼만 힙에 들고 있는다. 전부 모아 정렬하면 후보
    // 경로 수만 개가 메모리를 잡았다가 검색 뒤에도 힙에 남는다.
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut heap: BinaryHeap<Reverse<(u64, usize, PathBuf)>> = BinaryHeap::new();
    let mut seen = 0usize;
    let mut seq = 0usize;
    let mut stack: Vec<PathBuf> = roots.to_vec();
    let mut visited = 0usize;
    let mut more = false;
    while let Some(dir) = stack.pop() {
        if visited > 300_000 || progress.is_some_and(|p| p.is_cancelled()) {
            more = visited > 300_000;
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.filter_map(|e| e.ok()) {
            visited += 1;
            let path = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(path);
            } else if is_searchable_content(&path) {
                seen += 1;
                seq += 1;
                let secs = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                if heap.len() < CONTENT_LIMIT {
                    heap.push(Reverse((secs, seq, path)));
                } else if heap.peek().is_some_and(|Reverse((oldest, _, _))| secs > *oldest) {
                    heap.pop();
                    heap.push(Reverse((secs, seq, path)));
                }
            }
        }
    }
    if let Some(p) = progress {
        if more {
            p.set_capped(usize::MAX);
        } else if seen > CONTENT_LIMIT {
            p.set_capped(seen);
        }
    }
    let mut out: Vec<(u64, PathBuf)> = heap.into_iter().map(|Reverse((secs, _, p))| (secs, p)).collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod content_tests {
    use super::*;

    /// 멈춤 표시가 서 있으면 순회를 바로 그만둔다.
    #[test]
    fn walk_stops_when_cancelled() {
        let dir = std::env::temp_dir().join(format!("rsalldir-walk-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("target.txt"), b"x").unwrap();
        let go = std::sync::atomic::AtomicBool::new(false);
        assert_eq!(search_walk_kinds(&[dir.clone()], "target", 0, 10, Some(&go)).len(), 1);
        let stop = std::sync::atomic::AtomicBool::new(true);
        assert!(search_walk_kinds(&[dir.clone()], "target", 0, 10, Some(&stop)).is_empty());
        let progress = ContentProgress::default();
        progress.cancel();
        std::fs::write(dir.join("note.txt"), "예산안").unwrap();
        assert!(search_contents_walk_progress(&[dir.clone()], "예산안", 10, Some(&progress)).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_search_finds_words_inside_documents_and_text() {
        let dir = std::env::temp_dir().join(format!("rsalldir-content-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("note.txt"), "오늘 회의에서 예산안을 확정했다").unwrap();
        std::fs::write(dir.join("other.txt"), "아무 내용").unwrap();
        // docx도 내용으로 찾는다.
        let docx = dir.join("doc.docx");
        {
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&docx).unwrap());
            zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>예산안 첨부</w:t></w:r></w:p></w:body></w:document>"#.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let hits = search_contents_walk(&[dir.clone()], "예산안", 10);
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.snippet.contains("예산안")));
        assert!(search_contents_walk(&[dir.clone()], "없는말", 10).is_empty());
        // 진행 숫자는 후보 전체와 본 파일 수를 센다.
        let progress = ContentProgress::default();
        let hits = search_contents_walk_progress(&[dir.clone()], "예산안", 10, Some(&progress));
        assert_eq!(hits.len(), 2);
        assert_eq!(progress.snapshot(), (3, 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn walk_search_applies_size_and_or_conditions() {
        let dir = std::env::temp_dir().join(format!("rsalldir-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("큰 보고서.bin"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("작은 보고서.bin"), b"x").unwrap();
        std::fs::write(dir.join("계약.bin"), b"x").unwrap();
        let names = |q: &str| {
            let mut found: Vec<String> = search_walk_kinds(&[dir.clone()], q, 0, 10, None)
                .iter()
                .map(|h| h.path.file_name().unwrap().to_string_lossy().into_owned())
                .collect();
            found.sort();
            found
        };
        assert_eq!(names("보고서 size:>1kb"), ["큰 보고서.bin"]);
        assert_eq!(names("계약|size:>1kb"), ["계약.bin", "큰 보고서.bin"]);
        assert_eq!(names("보고서 !size:>1kb"), ["작은 보고서.bin"]);
        assert_eq!(names("date:>2020-01-01"), ["계약.bin", "작은 보고서.bin", "큰 보고서.bin"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
