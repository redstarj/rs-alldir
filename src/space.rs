//! 공간 정리: 큰 폴더·큰 파일을 모아 보여 준다.
//! 삭제는 하지 않는다. 상위 항목만 남겨 메모리를 묶는다.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

pub const TOP_ITEMS: usize = 60;
pub const TOP_FILES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceItem {
    pub path: PathBuf,
    pub size: u64,
    pub secs: u64,
    pub is_dir: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyGrade {
    Rebuildable,
    CheckFirst,
    SystemExcluded,
}

impl SafetyGrade {
    pub fn label(self) -> &'static str {
        match self {
            Self::Rebuildable => "다시 만들 수 있음",
            Self::CheckFirst => "확인 필요",
            Self::SystemExcluded => "시스템이라 제외",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CleanupCandidate {
    pub path: PathBuf,
    pub size: u64,
    pub secs: u64,
    pub is_dir: bool,
    pub reason: &'static str,
    pub grade: SafetyGrade,
}

#[derive(Clone, Debug)]
pub struct SpaceReport {
    pub root: PathBuf,
    pub total: u64,
    pub scanned: u64,
    pub items: Vec<SpaceItem>,
    pub large_files: Vec<SpaceItem>,
    pub candidates: Vec<CleanupCandidate>,
    pub skipped_folders: u64,
    pub read_errors: u64,
    pub from_index: bool,
    pub partial: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Video,
    Image,
    Audio,
    Archive,
    Document,
    Other,
}

pub fn file_kind(path: &Path) -> FileKind {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" | "mov" | "mkv" | "avi" | "webm" | "wmv" => FileKind::Video,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "tif" | "tiff" => FileKind::Image,
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "wma" => FileKind::Audio,
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "iso" => FileKind::Archive,
        "pdf" | "hwp" | "hwpx" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" => FileKind::Document,
        _ => FileKind::Other,
    }
}

fn is_system_path(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    ["\\windows\\", "\\program files\\", "\\program files (x86)\\", "\\programdata\\", "\\system volume information", "\\recovery\\", "\\$recycle.bin"]
        .iter()
        .any(|part| text.contains(part))
        || text.ends_with("\\windows")
}

fn is_standard_user_folder(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let name = text.rsplit('\\').next().unwrap_or_default();
    matches!(name, "documents" | "downloads" | "desktop" | "pictures" | "videos" | "music" | "문서" | "다운로드" | "바탕 화면" | "사진" | "동영상" | "음악")
}

/// 이름만으로 지워도 된다고 단정하지 않는다. 이유와 안전 등급만 붙인다.
pub fn classify_candidate(path: &Path, is_dir: bool, size: u64, secs: u64, now_secs: u64) -> Option<(&'static str, SafetyGrade)> {
    if is_system_path(path) {
        return Some(("시스템 폴더·파일이라 정리 후보에서 제외합니다", SafetyGrade::SystemExcluded));
    }
    if is_dir && is_standard_user_folder(path) {
        return None;
    }
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let name = text.rsplit('\\').next().unwrap_or_default().to_string();
    let age_days = now_secs.saturating_sub(secs) / 86_400;
    if is_dir {
        let found = match name.as_str() {
            "target" => Some(("Rust 빌드 결과 폴더일 수 있습니다", SafetyGrade::Rebuildable)),
            "node_modules" => Some(("Node 패키지 폴더로 다시 설치할 수 있습니다", SafetyGrade::Rebuildable)),
            ".cache" | "cache" | "caches" => Some(("캐시 폴더일 수 있습니다", SafetyGrade::CheckFirst)),
            "temp" | "tmp" => Some(("임시 폴더일 수 있습니다", SafetyGrade::CheckFirst)),
            "__pycache__" | ".pytest_cache" | ".mypy_cache" => Some(("Python 캐시 폴더입니다", SafetyGrade::Rebuildable)),
            ".next" | ".nuxt" | ".turbo" => Some(("웹 빌드 캐시·결과 폴더일 수 있습니다", SafetyGrade::Rebuildable)),
            "npm-cache" | "_cacache" => Some(("npm 캐시 폴더입니다", SafetyGrade::Rebuildable)),
            "pip" if text.contains("\\cache\\") => Some(("pip 캐시 폴더일 수 있습니다", SafetyGrade::Rebuildable)),
            ".gradle" => Some(("Gradle 캐시·빌드 폴더일 수 있습니다", SafetyGrade::CheckFirst)),
            "registry" if text.contains("\\.cargo\\") => Some(("Cargo 패키지 캐시 폴더입니다", SafetyGrade::Rebuildable)),
            "models" | "model" if text.contains("huggingface") || text.contains("ollama") || text.contains("\\.cache\\") => {
                Some(("로컬 AI 모델 다운로드 폴더일 수 있습니다", SafetyGrade::CheckFirst))
            }
            "dist" | "build" | "out" => Some(("빌드 결과 폴더일 수 있습니다", SafetyGrade::CheckFirst)),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    } else {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "gguf" | "safetensors" | "ckpt" | "onnx") {
            return Some(("로컬 AI 모델 파일일 수 있습니다. 다시 받기 오래 걸릴 수 있습니다", SafetyGrade::CheckFirst));
        }
        if matches!(ext.as_str(), "exe" | "msi" | "iso" | "dmg" | "pkg")
            && (name.contains("setup") || name.contains("install") || name.contains("installer") || age_days >= 180)
        {
            return Some(("오래된 설치 파일일 수 있습니다", SafetyGrade::CheckFirst));
        }
        if matches!(ext.as_str(), "tmp" | "temp" | "log" | "dmp") && age_days >= 30 {
            return Some(("오래된 임시·로그 파일일 수 있습니다", SafetyGrade::CheckFirst));
        }
    }
    let _ = size;
    None
}

pub fn candidates_from_items(items: &[SpaceItem], large_files: &[SpaceItem], now_secs: u64) -> Vec<CleanupCandidate> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items.iter().chain(large_files.iter()) {
        if !seen.insert(item.path.clone()) {
            continue;
        }
        if let Some((reason, grade)) = classify_candidate(&item.path, item.is_dir, item.size, item.secs, now_secs) {
            out.push(CleanupCandidate { path: item.path.clone(), size: item.size, secs: item.secs, is_dir: item.is_dir, reason, grade });
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    out.truncate(200);
    out
}

#[derive(Default)]
pub struct SpaceProgress {
    pub scanned: AtomicU64,
    pub bytes: AtomicU64,
    pub partial: Mutex<Option<SpaceReport>>,
}

impl SpaceProgress {
    pub fn add(&self, size: u64) {
        self.scanned.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(size, Ordering::Relaxed);
    }
}

/// 큰 파일 후보를 상한까지만 남긴다.
pub struct LargeFiles {
    heap: BinaryHeap<Reverse<(u64, u64, PathBuf)>>,
    limit: usize,
}

impl LargeFiles {
    pub fn new(limit: usize) -> Self {
        Self { heap: BinaryHeap::new(), limit }
    }

    pub fn push(&mut self, path: PathBuf, size: u64, secs: u64) {
        if self.limit == 0 || size == 0 {
            return;
        }
        if self.heap.len() < self.limit {
            self.heap.push(Reverse((size, secs, path)));
        } else if self.heap.peek().is_some_and(|Reverse((smallest, _, _))| size > *smallest) {
            self.heap.pop();
            self.heap.push(Reverse((size, secs, path)));
        }
    }

    pub fn finish(self) -> Vec<SpaceItem> {
        let mut out: Vec<SpaceItem> = self
            .heap
            .into_iter()
            .map(|Reverse((size, secs, path))| SpaceItem { path, size, secs, is_dir: false })
            .collect();
        out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        out
    }
}

pub fn finish_items(mut items: Vec<SpaceItem>) -> Vec<SpaceItem> {
    items.retain(|item| item.size > 0);
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    items.truncate(TOP_ITEMS);
    items
}

fn secs(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// 색인이 없을 때 뒤에서 훑는다. 맨 위 자식별로 합치고 큰 파일은 상한까지만 남긴다.
/// 링크 폴더는 따라가지 않아 순환과 중복 계산을 피한다.
pub fn scan(root: &Path, cancel: &AtomicBool, progress: &SpaceProgress) -> Option<SpaceReport> {
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut totals: HashMap<PathBuf, (u64, u64, bool)> = HashMap::new();
    let mut candidate_sizes: HashMap<PathBuf, (u64, u64, bool)> = HashMap::new();
    let mut large = LargeFiles::new(TOP_FILES);
    let mut total = 0u64;
    let mut scanned = 0u64;
    let mut skipped_folders = 0u64;
    let mut read_errors = 0u64;
    let mut partial = false;
    // (읽을 폴더, 맨 위 자식, 정리 후보 조상들)
    let mut stack: Vec<(PathBuf, Option<PathBuf>, Vec<PathBuf>)> = vec![(root.to_path_buf(), None, Vec::new())];

    let make_report = |totals: &HashMap<PathBuf, (u64, u64, bool)>,
                       candidate_sizes: &HashMap<PathBuf, (u64, u64, bool)>,
                       large_files: Vec<SpaceItem>,
                       total: u64,
                       scanned: u64,
                       skipped_folders: u64,
                       read_errors: u64,
                       partial: bool|
     -> SpaceReport {
        let items = finish_items(
            totals
                .iter()
                .map(|(path, (size, at, is_dir))| SpaceItem { path: path.clone(), size: *size, secs: *at, is_dir: *is_dir })
                .collect(),
        );
        let mut candidates: Vec<CleanupCandidate> = candidate_sizes
            .iter()
            .filter_map(|(path, (size, at, is_dir))| {
                classify_candidate(path, *is_dir, *size, *at, now_secs).map(|(reason, grade)| CleanupCandidate {
                    path: path.clone(),
                    size: *size,
                    secs: *at,
                    is_dir: *is_dir,
                    reason,
                    grade,
                })
            })
            .collect();
        for cand in candidates_from_items(&items, &large_files, now_secs) {
            if !candidates.iter().any(|c| c.path == cand.path) {
                candidates.push(cand);
            }
        }
        candidates.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        candidates.truncate(200);
        SpaceReport {
            root: root.to_path_buf(),
            total,
            scanned,
            items,
            large_files,
            candidates,
            skipped_folders,
            read_errors,
            from_index: false,
            partial,
        }
    };

    while let Some((dir, top, candidate_ancestors)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Some(make_report(&totals, &candidate_sizes, large.finish(), total, scanned, skipped_folders, read_errors, true));
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            partial = true;
            skipped_folders += 1;
            read_errors += 1;
            continue;
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Some(make_report(&totals, &candidate_sizes, large.finish(), total, scanned, skipped_folders, read_errors, true));
            }
            let Ok(entry) = entry else {
                partial = true;
                read_errors += 1;
                continue;
            };
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                partial = true;
                read_errors += 1;
                continue;
            };
            let child_top = top.clone().unwrap_or_else(|| path.clone());
            if meta.is_dir() {
                totals.entry(child_top.clone()).or_insert((0, secs(&meta), true)).2 = true;
                let mut ancestors = candidate_ancestors.clone();
                if classify_candidate(&path, true, 0, secs(&meta), now_secs).is_some()
                    && candidate_sizes.len() < 500
                {
                    candidate_sizes.entry(path.clone()).or_insert((0, secs(&meta), true));
                    ancestors.push(path.clone());
                }
                if entry.file_type().is_ok_and(|kind| !kind.is_symlink()) {
                    stack.push((path, Some(child_top), ancestors));
                }
            } else if meta.is_file() {
                let size = meta.len();
                let at = secs(&meta);
                total = total.saturating_add(size);
                scanned += 1;
                progress.add(size);
                let slot = totals.entry(child_top).or_insert((0, at, false));
                slot.0 = slot.0.saturating_add(size);
                slot.1 = slot.1.max(at);
                for ancestor in &candidate_ancestors {
                    if let Some(slot) = candidate_sizes.get_mut(ancestor) {
                        slot.0 = slot.0.saturating_add(size);
                        slot.1 = slot.1.max(at);
                    }
                }
                if classify_candidate(&path, false, size, at, now_secs).is_some() && candidate_sizes.len() < 500 {
                    candidate_sizes.insert(path.clone(), (size, at, false));
                }
                large.push(path, size, at);
                if scanned % 5000 == 0 {
                    let snapshot = make_report(
                        &totals,
                        &candidate_sizes,
                        Vec::new(),
                        total,
                        scanned,
                        skipped_folders,
                        read_errors,
                        true,
                    );
                    if let Ok(mut slot) = progress.partial.lock() {
                        *slot = Some(snapshot);
                    }
                }
            }
        }
    }

    Some(make_report(&totals, &candidate_sizes, large.finish(), total, scanned, skipped_folders, read_errors, partial))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_aggregates_top_children_and_large_files() {
        let root = std::env::temp_dir().join(format!("rsalldir-space-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/deep")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a/one.bin"), vec![0; 30]).unwrap();
        std::fs::write(root.join("a/deep/two.bin"), vec![0; 20]).unwrap();
        std::fs::write(root.join("b/three.bin"), vec![0; 10]).unwrap();
        std::fs::write(root.join("top.bin"), vec![0; 5]).unwrap();

        let report = scan(&root, &AtomicBool::new(false), &SpaceProgress::default()).unwrap();
        assert_eq!(report.total, 65);
        assert_eq!(report.scanned, 4);
        assert_eq!(report.items[0].path, root.join("a"));
        assert_eq!(report.items[0].size, 50);
        assert!(report.items[0].is_dir);
        assert_eq!(report.large_files[0].path, root.join("a/one.bin"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn large_files_keep_only_the_limit() {
        let mut large = LargeFiles::new(2);
        for size in [1, 9, 3, 7] {
            large.push(PathBuf::from(format!("{size}.bin")), size, 0);
        }
        let out = large.finish();
        assert_eq!(out.iter().map(|i| i.size).collect::<Vec<_>>(), [9, 7]);
    }
}
