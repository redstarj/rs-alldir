//! 중복 묶음의 추천·선택 상태. 화면과 떨어져 있어 다음 그림 정리 모드도 그대로 재사용한다.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use crate::scan_scope::{ScanScope, ScopeKind};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DupFile {
    pub path: PathBuf,
    pub size: u64,
    /// 유닉스 초. 모르면 0.
    pub modified: u64,
}

#[derive(Clone, Debug)]
pub struct DupGroup {
    pub size: u64,
    pub files: Vec<DupFile>,
    /// 남기길 추천하는 파일의 위치.
    pub keep: usize,
    /// 추천 이유를 설명하는 문자열 표의 한국어 키.
    pub keep_reason: &'static str,
}

#[derive(Clone, Debug)]
pub struct DuplicateState {
    pub root: PathBuf,
    pub scope: ScanScope,
    pub scanned: usize,
    pub groups: Vec<DupGroup>,
    pub selected: HashSet<PathBuf>,
    /// 화면에 펼친 묶음 수. 섬네일은 이 범위만 만든다.
    pub shown_groups: usize,
}

impl DuplicateState {
    pub fn new(root: PathBuf, scanned: usize, raw_groups: Vec<(u64, Vec<DupFile>)>) -> Self {
        let groups: Vec<DupGroup> = raw_groups
            .into_iter()
            .filter(|(_, files)| files.len() > 1)
            .map(|(size, files)| {
                let (keep, keep_reason) = recommend_keep(&root, &files);
                DupGroup { size, files, keep, keep_reason }
            })
            .collect();
        let scope = ScanScope::new(ScopeKind::Current, vec![root.clone()]);
        // 안전: 검사 직후에는 아무것도 고르지 않는다. 추천 선택은 사용자가
        // "추천대로 선택"을 눌렀을 때만 적용한다.
        DuplicateState { root, scope, scanned, groups, selected: HashSet::new(), shown_groups: 40 }
    }

    pub fn reclaimable(&self) -> u64 {
        self.groups.iter().map(|g| g.size.saturating_mul(g.files.len().saturating_sub(1) as u64)).sum()
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub fn selected_size(&self) -> u64 {
        self.groups
            .iter()
            .flat_map(|g| &g.files)
            .filter(|f| self.selected.contains(&f.path))
            .map(|f| f.size)
            .sum()
    }

    pub fn selected_files(&self) -> Vec<DupFile> {
        self.groups
            .iter()
            .flat_map(|g| &g.files)
            .filter(|f| self.selected.contains(&f.path))
            .cloned()
            .collect()
    }

    pub fn apply_recommendations(&mut self) {
        self.selected.clear();
        for group in &self.groups {
            for (i, file) in group.files.iter().enumerate() {
                if i != group.keep {
                    self.selected.insert(file.path.clone());
                }
            }
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    /// 한 묶음에서 추천 파일만 남기고 나머지를 고른다.
    pub fn select_group_recommendation(&mut self, group_index: usize) {
        let Some(group) = self.groups.get(group_index) else { return };
        for (i, file) in group.files.iter().enumerate() {
            if i == group.keep {
                self.selected.remove(&file.path);
            } else {
                self.selected.insert(file.path.clone());
            }
        }
    }

    pub fn clear_group(&mut self, group_index: usize) {
        if let Some(group) = self.groups.get(group_index) {
            for file in &group.files {
                self.selected.remove(&file.path);
            }
        }
    }

    /// 체크를 뒤집는다. 묶음의 마지막 한 개까지 고르는 것은 막아 최소 한 개는 남긴다.
    pub fn toggle(&mut self, group_index: usize, file_index: usize) -> bool {
        let Some(group) = self.groups.get(group_index) else { return false };
        let Some(file) = group.files.get(file_index) else { return false };
        if self.selected.remove(&file.path) {
            return true;
        }
        let selected_in_group = group.files.iter().filter(|f| self.selected.contains(&f.path)).count();
        if selected_in_group + 1 >= group.files.len() {
            return false;
        }
        self.selected.insert(file.path.clone());
        true
    }

    #[allow(dead_code)] // 다음 그림 정리 모드가 같은 선택 상태를 재사용한다.
    pub fn is_selected(&self, path: &Path) -> bool {
        self.selected.contains(path)
    }

    /// 휴지통 작업에 넣은 파일을 화면 목록에서 뺀다. 실패하면 다시 검사하면 된다.
    pub fn remove_paths(&mut self, paths: &HashSet<PathBuf>) {
        for group in &mut self.groups {
            group.files.retain(|f| !paths.contains(&f.path));
            if !group.files.is_empty() {
                let (keep, reason) = recommend_keep(&self.root, &group.files);
                group.keep = keep;
                group.keep_reason = reason;
            }
        }
        self.groups.retain(|g| g.files.len() > 1);
        self.selected.retain(|p| !paths.contains(p));
        self.shown_groups = self.shown_groups.min(self.groups.len().max(40));
    }
}

const PREFIX_HASH_MIN_BYTES: u64 = 1024 * 1024;

/// 완전히 같은 파일 묶음. 같은 크기만 보고, 큰 파일은 앞부분 해시로
/// 먼저 거른 뒤 남은 후보만 전체 해시한다. 설정 병렬 옵션과 무관하게
/// 로컬 최대 4개, 네트워크 최대 2개로 나눠 읽는다.
pub fn exact_groups(
    files: &[DupFile],
    cancel: &AtomicBool,
    progress: &crate::scan_cache::ScanProgress,
    cache: &Mutex<crate::scan_cache::ScanCache>,
) -> Option<Vec<(u64, Vec<DupFile>)>> {
    let mut by_size: HashMap<u64, Vec<DupFile>> = HashMap::new();
    for file in files {
        if file.size > 0 {
            by_size.entry(file.size).or_default().push(file.clone());
        }
    }
    let candidates: Vec<DupFile> = by_size
        .values()
        .filter(|files| files.len() > 1)
        .flat_map(|files| files.iter().cloned())
        .collect();
    let workers = crate::scan_cache::scan_workers(candidates.iter().map(|f| f.path.as_path()));
    progress.workers.store(workers, Ordering::Relaxed);

    // 1단계: 큰 파일만 앞부분 해시. 작은 파일은 전체 해시가 곧 앞부분이다.
    let large: Vec<DupFile> = candidates.iter().filter(|f| f.size > PREFIX_HASH_MIN_BYTES).cloned().collect();
    let mut prefix_groups: HashMap<(u64, [u8; 32]), Vec<DupFile>> = HashMap::new();
    if !large.is_empty() {
        progress.set_stage(crate::scan_cache::STAGE_PREFIX, large.len());
        let hashes = crate::parallel::map_ordered_limit(&large, workers, |file| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(hash) = cache.lock().unwrap_or_else(|e| e.into_inner()).prefix(file) {
                progress.cached.fetch_add(1, Ordering::Relaxed);
                progress.hashed.fetch_add(1, Ordering::Relaxed);
                return Some(hash);
            }
            let hash = crate::tools::hash_file_prefix_cancel(&file.path, cancel);
            if let Some(hash) = hash {
                cache.lock().unwrap_or_else(|e| e.into_inner()).put_prefix(file, hash);
            }
            progress.hashed.fetch_add(1, Ordering::Relaxed);
            hash
        });
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        for (file, hash) in large.into_iter().zip(hashes) {
            if let Some(hash) = hash {
                prefix_groups.entry((file.size, hash)).or_default().push(file);
            }
        }
    }

    // 2단계: 작은 파일 전부 + 앞부분이 같은 큰 파일만 전체 해시.
    let mut full_candidates: Vec<DupFile> =
        candidates.into_iter().filter(|f| f.size <= PREFIX_HASH_MIN_BYTES).collect();
    for (_, files) in prefix_groups {
        if files.len() > 1 {
            full_candidates.extend(files);
        }
    }
    progress.set_stage(crate::scan_cache::STAGE_FULL, full_candidates.len());
    let hashes = crate::parallel::map_ordered_limit(&full_candidates, workers, |file| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(hash) = cache.lock().unwrap_or_else(|e| e.into_inner()).full(file) {
            progress.cached.fetch_add(1, Ordering::Relaxed);
            progress.hashed.fetch_add(1, Ordering::Relaxed);
            return Some(hash);
        }
        let hash = crate::tools::hash_file_cancel(&file.path, cancel);
        if let Some(hash) = hash {
            cache.lock().unwrap_or_else(|e| e.into_inner()).put_full(file, hash);
        }
        progress.hashed.fetch_add(1, Ordering::Relaxed);
        hash
    });
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut by_hash: HashMap<(u64, [u8; 32]), Vec<DupFile>> = HashMap::new();
    for (file, hash) in full_candidates.into_iter().zip(hashes) {
        if let Some(hash) = hash {
            by_hash.entry((file.size, hash)).or_default().push(file);
        }
    }
    let mut groups: Vec<(u64, Vec<DupFile>)> = by_hash
        .into_iter()
        .filter(|(_, files)| files.len() > 1)
        .map(|((size, _), mut files)| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            (size, files)
        })
        .collect();
    groups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1[0].path.cmp(&b.1[0].path)));
    Some(groups)
}

pub(crate) fn copy_like_name(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    stem.contains("복사본")
        || stem.contains("copy")
        || stem.ends_with(" (1)")
        || stem.ends_with(" (2)")
        || stem.ends_with(" (3)")
        || stem.ends_with(" (4)")
        || stem.ends_with(" (5)")
        || stem.contains("- 복사")
        || stem.contains("_copy")
        || stem.contains(" copy")
}

pub(crate) fn temporary_like_path(path: &Path) -> bool {
    path.components().any(|c| {
        let text = c.as_os_str().to_string_lossy().to_lowercase();
        matches!(text.as_str(), "temp" | "tmp" | "cache" | "downloads" | "download" | "다운로드" | "임시")
    })
}

fn depth_below(root: &Path, path: &Path) -> usize {
    path.strip_prefix(root).map(|rel| rel.components().count()).unwrap_or_else(|_| path.components().count())
}

/// 안전한 순서로 남길 파일을 고른다.
/// 복사본 이름이 아니고, 임시·다운로드 폴더가 아니며, 검사 폴더에 가깝고,
/// 더 오래됐고, 경로가 짧은 쪽을 우선한다.
pub fn recommend_keep(root: &Path, files: &[DupFile]) -> (usize, &'static str) {
    let mut best = 0usize;
    let mut best_score: Option<(bool, bool, usize, u64, usize, usize)> = None;
    for (i, file) in files.iter().enumerate() {
        let score = (
            copy_like_name(&file.path),
            temporary_like_path(&file.path),
            depth_below(root, &file.path),
            if file.modified == 0 { u64::MAX } else { file.modified },
            file.path.as_os_str().len(),
            i,
        );
        if best_score.is_none_or(|old| score < old) {
            best = i;
            best_score = Some(score);
        }
    }
    let chosen = &files[best];
    let reason = if files.iter().any(|f| copy_like_name(&f.path)) && !copy_like_name(&chosen.path) {
        "복사본 이름이 아닌 파일을 남기길 추천합니다"
    } else if files.iter().any(|f| temporary_like_path(&f.path)) && !temporary_like_path(&chosen.path) {
        "임시·다운로드 폴더가 아닌 파일을 남기길 추천합니다"
    } else if files.iter().map(|f| depth_below(root, &f.path)).min() == Some(depth_below(root, &chosen.path))
        && files.iter().any(|f| depth_below(root, &f.path) > depth_below(root, &chosen.path))
    {
        "검사 폴더에 더 가까운 파일을 남기길 추천합니다"
    } else if chosen.modified != 0
        && files.iter().filter(|f| f.modified != 0).map(|f| f.modified).min() == Some(chosen.modified)
        && files.iter().any(|f| f.modified > chosen.modified)
    {
        "더 오래된 원본으로 보이는 파일을 남기길 추천합니다"
    } else {
        "경로가 가장 짧은 파일을 남기길 추천합니다"
    };
    (best, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, modified: u64) -> DupFile {
        DupFile { path: PathBuf::from(path), size: 100, modified }
    }

    #[test]
    fn recommendation_avoids_copy_name_and_selects_nothing_by_default() {
        let root = PathBuf::from("/photos");
        let mut state = DuplicateState::new(
            root,
            3,
            vec![(
                100,
                vec![
                    file("/photos/가족 - 복사본.jpg", 10),
                    file("/photos/가족.jpg", 20),
                    file("/photos/백업/가족.jpg", 5),
                ],
            )],
        );
        assert_eq!(state.groups[0].files[state.groups[0].keep].path, PathBuf::from("/photos/가족.jpg"));
        assert_eq!(state.selected_count(), 0);
        assert_eq!(state.selected_size(), 0);
        assert_eq!(state.reclaimable(), 200);
        state.apply_recommendations();
        assert_eq!(state.selected_count(), 2);
        assert_eq!(state.selected_size(), 200);
    }

    #[test]
    fn last_remaining_file_cannot_be_selected() {
        let root = PathBuf::from("/photos");
        let mut state = DuplicateState::new(root, 2, vec![(100, vec![file("/photos/a.jpg", 1), file("/photos/b.jpg", 2)])]);
        assert_eq!(state.selected_count(), 0);
        state.apply_recommendations();
        assert_eq!(state.selected_count(), 1);
        let keep = state.groups[0].keep;
        assert!(!state.toggle(0, keep));
        assert_eq!(state.selected_count(), 1);
        state.clear_selection();
        assert!(state.toggle(0, keep));
        assert_eq!(state.selected_count(), 1);
    }

    #[test]
    fn group_selection_and_removal_keep_state_consistent() {
        let root = PathBuf::from("/photos");
        let mut state = DuplicateState::new(
            root,
            4,
            vec![
                (100, vec![file("/photos/a.jpg", 1), file("/photos/b.jpg", 2)]),
                (100, vec![file("/photos/c.jpg", 1), file("/photos/d.jpg", 2)]),
            ],
        );
        state.apply_recommendations();
        state.clear_group(0);
        assert_eq!(state.selected_count(), 1);
        state.select_group_recommendation(0);
        assert_eq!(state.selected_count(), 2);
        let paths: HashSet<PathBuf> = state.selected_files().into_iter().map(|f| f.path).collect();
        state.remove_paths(&paths);
        assert!(state.groups.is_empty());
        assert_eq!(state.selected_count(), 0);
    }
}
