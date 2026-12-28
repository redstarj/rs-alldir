//! 그림 정리 모드의 검사와 선택 상태.
//!
//! 세팅 없이 폴더 하나를 검사한다. 완전히 같은 그림과 정리 후보를 먼저
//! 보여 주고, 비슷한 그림은 뒤에서 이어서 검사한다. 검사 직후에는
//! 아무것도 고르지 않으며, 비슷한 그림과 후보는 자동 선택하지 않는다.

use crate::duplicates::{copy_like_name, recommend_keep, temporary_like_path, DupFile, DuplicateState};
use crate::scan_scope::ScanScope;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const MAX_IMAGES: usize = 500_000;
const MAX_SIMILAR_CHECKS: usize = 6_000;
const MAX_CANDIDATES: usize = 500;
const LARGE_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const OLD_IMAGE_SECONDS: u64 = 3 * 365 * 24 * 60 * 60;
const SIMILAR_DISTANCE: u32 = 6;

#[derive(Default)]
pub struct PhotoProgress {
    pub scan: crate::scan_cache::ScanProgress,
    pub similar: AtomicUsize,
    pub similar_total: AtomicUsize,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    Large,
    Old,
    CopyName,
    TempDownload,
}

impl CandidateKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Large => "큰 그림",
            Self::Old => "오래된 그림",
            Self::CopyName => "복사본 이름",
            Self::TempDownload => "임시·다운로드 폴더",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoCandidate {
    pub file: DupFile,
    pub kinds: Vec<CandidateKind>,
}

#[derive(Clone, Debug)]
pub struct SimilarGroup {
    pub files: Vec<DupFile>,
    pub keep: usize,
    pub keep_reason: &'static str,
}

#[derive(Clone, Debug)]
pub struct PhotoCleanupState {
    pub root: PathBuf,
    pub scope: ScanScope,
    pub scanned: usize,
    pub exact: DuplicateState,
    pub similar: Vec<SimilarGroup>,
    pub similar_selected: HashSet<PathBuf>,
    pub candidates: Vec<PhotoCandidate>,
    pub candidate_total: usize,
    pub candidate_selected: HashSet<PathBuf>,
    pub similar_checked: usize,
    pub similar_limited: bool,
    /// 비슷한 그림 검사가 아직 안 끝났는지. 중간 결과를 먼저 보여 준다.
    pub similar_running: bool,
    pub similar_pending: Vec<DupFile>,
    pub shown_exact: usize,
    pub shown_similar: usize,
    pub shown_candidates: usize,
}

impl PhotoCleanupState {
    pub fn selected_files(&self) -> Vec<DupFile> {
        let mut by_path: HashMap<PathBuf, DupFile> = HashMap::new();
        for file in self.exact.selected_files() {
            by_path.insert(file.path.clone(), file);
        }
        for group in &self.similar {
            for file in &group.files {
                if self.similar_selected.contains(&file.path) {
                    by_path.entry(file.path.clone()).or_insert_with(|| file.clone());
                }
            }
        }
        for candidate in &self.candidates {
            if self.candidate_selected.contains(&candidate.file.path) {
                by_path.entry(candidate.file.path.clone()).or_insert_with(|| candidate.file.clone());
            }
        }
        let mut files: Vec<DupFile> = by_path.into_values().collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files
    }

    #[cfg(test)]
    pub fn selected_count(&self) -> usize {
        self.selected_summary().0
    }


    /// 화면 표시용 개수·크기. 파일 목록을 복사·정렬하지 않고 한 번만 훑는다.
    pub fn selected_summary(&self) -> (usize, u64) {
        let mut seen: HashSet<&Path> = HashSet::new();
        let mut count = 0usize;
        let mut size = 0u64;
        fn add<'a>(seen: &mut HashSet<&'a Path>, count: &mut usize, size: &mut u64, file: &'a DupFile) {
            if seen.insert(file.path.as_path()) {
                *count += 1;
                *size = size.saturating_add(file.size);
            }
        }
        for group in &self.exact.groups {
            for file in &group.files {
                if self.exact.selected.contains(&file.path) {
                    add(&mut seen, &mut count, &mut size, file);
                }
            }
        }
        for group in &self.similar {
            for file in &group.files {
                if self.similar_selected.contains(&file.path) {
                    add(&mut seen, &mut count, &mut size, file);
                }
            }
        }
        for candidate in &self.candidates {
            if self.candidate_selected.contains(&candidate.file.path) {
                add(&mut seen, &mut count, &mut size, &candidate.file);
            }
        }
        (count, size)
    }

    pub fn clear_all_selection(&mut self) {
        self.exact.clear_selection();
        self.similar_selected.clear();
        self.candidate_selected.clear();
    }

    pub fn apply_exact_recommendations(&mut self) {
        self.exact.apply_recommendations();
    }

    /// 비슷한 그림은 자동 선택하지 않는다. 사용자가 고를 때도 마지막 한 개는 남긴다.
    pub fn toggle_similar(&mut self, group_index: usize, file_index: usize) -> bool {
        let Some(group) = self.similar.get(group_index) else { return false };
        let Some(file) = group.files.get(file_index) else { return false };
        if self.similar_selected.remove(&file.path) {
            return true;
        }
        let selected = group.files.iter().filter(|f| self.similar_selected.contains(&f.path)).count();
        if selected + 1 >= group.files.len() {
            return false;
        }
        self.similar_selected.insert(file.path.clone());
        true
    }

    pub fn toggle_candidate(&mut self, index: usize) {
        let Some(candidate) = self.candidates.get(index) else { return };
        if !self.candidate_selected.remove(&candidate.file.path) {
            self.candidate_selected.insert(candidate.file.path.clone());
        }
    }

    pub fn select_candidate_kind(&mut self, kind: CandidateKind) {
        for candidate in &self.candidates {
            if candidate.kinds.contains(&kind) {
                self.candidate_selected.insert(candidate.file.path.clone());
            }
        }
    }

    pub fn remove_paths(&mut self, paths: &HashSet<PathBuf>) {
        self.exact.remove_paths(paths);
        for group in &mut self.similar {
            group.files.retain(|f| !paths.contains(&f.path));
            if !group.files.is_empty() {
                let (keep, reason) = recommend_keep(&self.root, &group.files);
                group.keep = keep;
                group.keep_reason = reason;
            }
        }
        self.similar.retain(|g| g.files.len() > 1);
        self.candidates.retain(|c| !paths.contains(&c.file.path));
        self.similar_pending.retain(|f| !paths.contains(&f.path));
        self.similar_selected.retain(|p| !paths.contains(p));
        self.candidate_selected.retain(|p| !paths.contains(p));
        self.shown_exact = self.shown_exact.min(self.exact.groups.len().max(20));
        self.shown_similar = self.shown_similar.min(self.similar.len().max(20));
        self.shown_candidates = self.shown_candidates.min(self.candidates.len().max(60));
    }
}

fn candidate_kinds(file: &DupFile, now: u64) -> Vec<CandidateKind> {
    let mut kinds = Vec::new();
    if file.size >= LARGE_IMAGE_BYTES {
        kinds.push(CandidateKind::Large);
    }
    if file.modified != 0 && now.saturating_sub(file.modified) >= OLD_IMAGE_SECONDS {
        kinds.push(CandidateKind::Old);
    }
    if copy_like_name(&file.path) {
        kinds.push(CandidateKind::CopyName);
    }
    if temporary_like_path(&file.path) {
        kinds.push(CandidateKind::TempDownload);
    }
    kinds
}

fn walk_images(
    roots: &[PathBuf],
    exclude_system: bool,
    min_size: u64,
    cancel: &AtomicBool,
    progress: &PhotoProgress,
) -> Option<Vec<DupFile>> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = roots.to_vec();
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if exclude_system && crate::scan_scope::is_system_path(&dir) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let path = entry.path();
            if exclude_system && crate::scan_scope::is_system_path(&path) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() && crate::thumbs::is_image(&path) {
                if let Ok(md) = entry.metadata() {
                    if md.len() < min_size {
                        continue;
                    }
                    let modified = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    out.push(DupFile { path, size: md.len(), modified });
                    progress.scan.scanned.store(out.len(), Ordering::Relaxed);
                    if out.len() >= MAX_IMAGES {
                        return Some(out);
                    }
                }
            }
        }
    }
    Some(out)
}

#[derive(Clone)]
struct SimilarItem {
    file: DupFile,
    hash: u64,
    aspect: f64,
}

fn dhash(path: &Path) -> Option<(u64, f64)> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") {
        return None;
    }
    let (width, height) = image::image_dimensions(path).ok()?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 80_000_000 {
        return None;
    }
    let img = image::open(path).ok()?;
    let small = img.thumbnail_exact(9, 8).to_luma8();
    let pixels: Vec<u8> = small.pixels().map(|p| p[0]).collect();
    let min = *pixels.iter().min()?;
    let max = *pixels.iter().max()?;
    // 단색 그림은 모두 같은 해시가 되므로 비슷한 그림 후보에서 뺀다.
    if max.saturating_sub(min) < 16 {
        return None;
    }
    let mut hash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            hash <<= 1;
            if pixels[y * 9 + x] > pixels[y * 9 + x + 1] {
                hash |= 1;
            }
        }
    }
    Some((hash, f64::from(width) / f64::from(height)))
}

fn similar_groups(root: &Path, items: Vec<SimilarItem>) -> Vec<SimilarGroup> {
    let mut parent: Vec<usize> = (0..items.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // 해시를 7조각으로 나누면, 다른 비트가 6개 이하인 쌍은 최소 한 조각이 같다.
    // 6,000개 전체 쌍(1,800만)을 보지 않고 같은 조각끼리만 정확히 비교한다.
    const BOUNDS: [u32; 8] = [0, 10, 19, 28, 37, 46, 55, 64];
    let mut buckets: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        for chunk in 0..7 {
            let bits = BOUNDS[chunk + 1] - BOUNDS[chunk];
            let value = (item.hash >> BOUNDS[chunk]) & ((1u64 << bits) - 1);
            buckets.entry((chunk, value)).or_default().push(i);
        }
    }
    fn connect(items: &[SimilarItem], parent: &mut [usize], i: usize, j: usize) {
        let distance = (items[i].hash ^ items[j].hash).count_ones();
        let aspect_diff = (items[i].aspect / items[j].aspect).ln().abs();
        if distance <= SIMILAR_DISTANCE && aspect_diff <= 0.03 {
            let (a, b) = (find(parent, i), find(parent, j));
            if a != b {
                parent[b] = a;
            }
        }
    }
    // 비슷한 그림이 한 바구니에 몰리면 후보 쌍이 전체 쌍보다 많아질 수 있다.
    // 그때는 중복 제거 표를 만들지 않고 전체 쌍을 한 번씩만 본다.
    let bucket_pairs: usize = buckets.values().map(|ids| ids.len() * ids.len().saturating_sub(1) / 2).sum();
    if bucket_pairs > items.len() * items.len() / 4 {
        for i in 0..items.len() {
            for j in i + 1..items.len() {
                connect(&items, &mut parent, i, j);
            }
        }
    } else {
        let mut compared: HashSet<(usize, usize)> = HashSet::new();
        for ids in buckets.values() {
            for a in 0..ids.len() {
                for b in a + 1..ids.len() {
                    let (i, j) = (ids[a], ids[b]);
                    if compared.insert((i, j)) {
                        connect(&items, &mut parent, i, j);
                    }
                }
            }
        }
    }
    let mut grouped: HashMap<usize, Vec<DupFile>> = HashMap::new();
    for (i, item) in items.into_iter().enumerate() {
        let root_index = find(&mut parent, i);
        grouped.entry(root_index).or_default().push(item.file);
    }
    let mut groups: Vec<SimilarGroup> = grouped
        .into_values()
        .filter(|files| files.len() > 1)
        .map(|mut files| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let (keep, keep_reason) = recommend_keep(root, &files);
            SimilarGroup { files, keep, keep_reason }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.files
            .len()
            .cmp(&a.files.len())
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    groups
}

#[cfg(test)]
pub fn scan_photo_cleanup(
    root: &Path,
    cancel: &AtomicBool,
    progress: &PhotoProgress,
) -> Option<PhotoCleanupState> {
    let scope = ScanScope::new(crate::scan_scope::ScopeKind::Current, vec![root.to_path_buf()]);
    scan_photo_cleanup_scope(&scope, cancel, progress, true)
}

pub fn scan_photo_cleanup_scope(
    scope: &ScanScope,
    cancel: &AtomicBool,
    progress: &PhotoProgress,
    cache_enabled: bool,
) -> Option<PhotoCleanupState> {
    let files = walk_images(&scope.roots, scope.kind.excludes_system(), scope.min_size, cancel, progress)?;
    scan_photo_cleanup_files(scope, files, cancel, progress, cache_enabled)
}

/// 1단계: 완전히 같은 그림과 정리 후보만 먼저 만든다.
/// 비슷한 그림은 similar_pending에 남겨 화면을 먼저 보여 준 뒤 이어서 검사한다.
pub fn scan_photo_cleanup_files(
    scope: &ScanScope,
    files: Vec<DupFile>,
    cancel: &AtomicBool,
    progress: &PhotoProgress,
    cache_enabled: bool,
) -> Option<PhotoCleanupState> {
    let root = scope.first_root();
    // 크기 하한은 그림 정리 전체(같은 그림·비슷한 그림·정리 후보)에 적용한다.
    // 하한보다 작은 그림은 이번 검사에서 보지 않는다는 뜻이라 범위에 표시한다.
    let files = crate::duplicates::filter_min_size(files, scope.min_size);
    let scanned = files.len();
    progress.scan.scanned.store(scanned, Ordering::Relaxed);
    let cache = std::sync::Mutex::new(crate::scan_cache::ScanCache::load_default(cache_enabled));
    let raw_exact = crate::duplicates::exact_groups(&files, cancel, &progress.scan, &cache);
    // 취소해도 그때까지 계산한 해시는 저장한다.
    cache.lock().unwrap_or_else(|e| e.into_inner()).save();
    let raw_exact = raw_exact?;
    let mut exact = DuplicateState::new(root.clone(), scanned, raw_exact);
    exact.scope = scope.clone();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut candidates: Vec<PhotoCandidate> = files
        .iter()
        .filter_map(|file| {
            let kinds = candidate_kinds(file, now);
            (!kinds.is_empty()).then(|| PhotoCandidate { file: file.clone(), kinds })
        })
        .collect();
    candidates.sort_by(|a, b| b.file.size.cmp(&a.file.size).then_with(|| a.file.path.cmp(&b.file.path)));
    let candidate_total = candidates.len();
    candidates.truncate(MAX_CANDIDATES);

    // 완전히 같은 묶음은 남기기 추천 한 장만 비슷한 그림 검사에 넣는다.
    let exact_paths: HashSet<PathBuf> = exact.groups.iter().flat_map(|g| g.files.iter().map(|f| f.path.clone())).collect();
    let mut representatives: Vec<DupFile> = files.iter().filter(|f| !exact_paths.contains(&f.path)).cloned().collect();
    representatives.extend(exact.groups.iter().map(|g| g.files[g.keep].clone()));
    representatives.sort_by(|a, b| a.path.cmp(&b.path));
    let similar_limited = representatives.len() > MAX_SIMILAR_CHECKS;
    representatives.truncate(MAX_SIMILAR_CHECKS);
    progress.similar_total.store(representatives.len(), Ordering::Relaxed);
    progress.similar.store(0, Ordering::Relaxed);

    Some(PhotoCleanupState {
        root,
        scope: scope.clone(),
        scanned,
        exact,
        similar: Vec::new(),
        similar_selected: HashSet::new(),
        candidates,
        candidate_total,
        candidate_selected: HashSet::new(),
        similar_checked: 0,
        similar_limited,
        similar_running: false,
        similar_pending: representatives,
        shown_exact: 20,
        shown_similar: 20,
        shown_candidates: 60,
    })
}

/// 2단계: 비슷한 그림 지문. 캐시에 있으면 그림을 열지 않는다.
/// 설정 병렬 옵션과 무관하게 로컬 최대 4개, 네트워크 최대 2개로 연다.
pub fn scan_similar(
    root: &Path,
    representatives: Vec<DupFile>,
    cancel: &AtomicBool,
    progress: &PhotoProgress,
    cache_enabled: bool,
) -> Option<(Vec<SimilarGroup>, usize)> {
    progress.similar_total.store(representatives.len(), Ordering::Relaxed);
    progress.similar.store(0, Ordering::Relaxed);
    let similar_bytes: u64 = representatives.iter().map(|f| f.size).sum();
    progress.scan.set_stage_bytes(crate::scan_cache::STAGE_SIMILAR, representatives.len(), similar_bytes);
    let workers = crate::scan_cache::scan_workers(representatives.iter().map(|f| f.path.as_path()));
    progress.scan.workers.store(workers, Ordering::Relaxed);
    let cache = std::sync::Mutex::new(crate::scan_cache::ScanCache::load_default(cache_enabled));
    let decoded = crate::parallel::map_ordered_limit(&representatives, workers, |file| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).dhash(file) {
            progress.scan.add_cached(file.size);
            progress.similar.fetch_add(1, Ordering::Relaxed);
            progress.scan.hashed.fetch_add(1, Ordering::Relaxed);
            return cached;
        }
        let result = if file.size <= 100 * 1024 * 1024 { dhash(&file.path) } else { None };
        cache.lock().unwrap_or_else(|e| e.into_inner()).put_dhash(file, result);
        progress.scan.add_read(file.size);
        progress.similar.fetch_add(1, Ordering::Relaxed);
        progress.scan.hashed.fetch_add(1, Ordering::Relaxed);
        result
    });
    // 취소해도 그때까지 계산한 지문은 저장한다.
    cache.lock().unwrap_or_else(|e| e.into_inner()).save();
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut similar_items = Vec::new();
    for (file, result) in representatives.into_iter().zip(decoded) {
        if let Some((hash, aspect)) = result {
            similar_items.push(SimilarItem { file, hash, aspect });
        }
    }
    let checked = similar_items.len();
    Some((similar_groups(root, similar_items), checked))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, size: u64, modified: u64) -> DupFile {
        DupFile { path: PathBuf::from(path), size, modified }
    }

    #[test]
    fn candidate_kinds_cover_large_old_copy_and_temp() {
        let now = 2_000_000_000;
        let kinds = candidate_kinds(
            &file("/photos/Downloads/가족 - 복사본.jpg", LARGE_IMAGE_BYTES, now - OLD_IMAGE_SECONDS),
            now,
        );
        assert_eq!(
            kinds,
            vec![CandidateKind::Large, CandidateKind::Old, CandidateKind::CopyName, CandidateKind::TempDownload]
        );
    }

    #[test]
    fn similar_selection_is_manual_and_keeps_one() {
        let root = PathBuf::from("/photos");
        let files = vec![file("/photos/a.jpg", 100, 1), file("/photos/b.jpg", 90, 2)];
        let (keep, keep_reason) = recommend_keep(&root, &files);
        let mut state = PhotoCleanupState {
            root: root.clone(),
            scope: ScanScope::new(crate::scan_scope::ScopeKind::Current, vec![root.clone()]),
            scanned: 2,
            exact: DuplicateState::new(root, 2, vec![]),
            similar: vec![SimilarGroup { files, keep, keep_reason }],
            similar_selected: HashSet::new(),
            candidates: vec![],
            candidate_total: 0,
            candidate_selected: HashSet::new(),
            similar_checked: 2,
            similar_limited: false,
            similar_running: false,
            similar_pending: vec![],
            shown_exact: 20,
            shown_similar: 20,
            shown_candidates: 60,
        };
        assert_eq!(state.selected_count(), 0);
        assert!(state.toggle_similar(0, keep));
        assert!(!state.toggle_similar(0, 1 - keep));
        assert_eq!(state.selected_count(), 1);
    }

    #[test]
    #[ignore = "수동 측정: cargo test bench_photo_scan -- --ignored --nocapture"]
    fn bench_photo_scan() {
        let dir = std::env::temp_dir().join(format!("rs-alldir-photo-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("scan-cache.txt");
        std::env::set_var("RS_ALLDIR_SCAN_CACHE_PATH", &cache);
        for i in 0..120u32 {
            let img = image::RgbImage::from_fn(320, 240, |x, y| {
                image::Rgb([
                    ((x + i * 37) % 256) as u8,
                    ((y + i * 17) % 256) as u8,
                    ((x * y / 64 + i * 11) % 256) as u8,
                ])
            });
            let path = dir.join(format!("img-{i:03}.png"));
            img.save(&path).unwrap();
            std::fs::copy(&path, dir.join(format!("img-{i:03}-copy.png"))).unwrap();
        }
        let scope = ScanScope::new(crate::scan_scope::ScopeKind::Current, vec![dir.clone()]);
        let files = walk_images(&[dir.clone()], false, 0, &AtomicBool::new(false), &PhotoProgress::default()).unwrap();
        println!("bench files={}", files.len());

        // 옛 방식 근사: 같은 크기 전체 해시 순차 + 대표 그림 열기 순차, 캐시 없음.
        let start = std::time::Instant::now();
        let mut by_size: std::collections::HashMap<u64, Vec<&DupFile>> = std::collections::HashMap::new();
        for file in &files {
            by_size.entry(file.size).or_default().push(file);
        }
        for group in by_size.values().filter(|g| g.len() > 1) {
            for file in group {
                let _ = crate::tools::hash_file(&file.path);
            }
        }
        for file in files.iter().step_by(2) {
            let _ = dhash(&file.path);
        }
        println!("bench sequential_no_cache_ms={}", start.elapsed().as_millis());

        let run_new = |label: &str| {
            let progress = PhotoProgress::default();
            let start = std::time::Instant::now();
            let mut state = scan_photo_cleanup_files(&scope, files.clone(), &AtomicBool::new(false), &progress, true).unwrap();
            let stage1 = start.elapsed().as_millis();
            let pending = std::mem::take(&mut state.similar_pending);
            let (similar, _) = scan_similar(&dir, pending, &AtomicBool::new(false), &progress, true).unwrap();
            println!(
                "bench {label} stage1_ms={stage1} total_ms={} exact={} similar={}",
                start.elapsed().as_millis(),
                state.exact.groups.len(),
                similar.len()
            );
        };
        run_new("parallel_cold_cache");
        run_new("parallel_warm_cache");
        std::env::remove_var("RS_ALLDIR_SCAN_CACHE_PATH");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_finds_exact_and_similar_images() {
        let dir = std::env::temp_dir().join(format!("rs-alldir-photo-cleanup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |path: &Path, width: u32, height: u32| {
            let img = image::RgbImage::from_fn(width, height, |x, y| {
                image::Rgb([((x * 255) / width.max(1)) as u8, ((y * 255) / height.max(1)) as u8, 80])
            });
            img.save(path).unwrap();
        };
        make(&dir.join("a.png"), 90, 80);
        std::fs::copy(dir.join("a.png"), dir.join("a - 복사본.png")).unwrap();
        make(&dir.join("small.png"), 45, 40);
        let progress = PhotoProgress::default();
        let mut state = scan_photo_cleanup(&dir, &AtomicBool::new(false), &progress).unwrap();
        assert_eq!(state.scanned, 3);
        assert_eq!(state.exact.groups.len(), 1);
        assert_eq!(state.exact.selected_count(), 0, "검사 직후에는 아무것도 고르지 않는다");
        assert!(!state.similar_pending.is_empty(), "비슷한 그림은 중간 결과 뒤에 이어서 검사한다");
        let pending = std::mem::take(&mut state.similar_pending);
        let (similar, _) = scan_similar(&dir, pending, &AtomicBool::new(false), &progress, true).unwrap();
        state.similar = similar;
        assert_eq!(state.similar.len(), 1);
        assert!(state.similar_selected.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
