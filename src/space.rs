//! 공간 정리: 큰 폴더·큰 파일을 모아 보여 준다.
//! 삭제는 하지 않는다. 상위 항목만 남겨 메모리를 묶는다.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const TOP_ITEMS: usize = 60;
pub const TOP_FILES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceItem {
    pub path: PathBuf,
    pub size: u64,
    pub secs: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct SpaceReport {
    pub root: PathBuf,
    pub total: u64,
    pub scanned: u64,
    pub items: Vec<SpaceItem>,
    pub large_files: Vec<SpaceItem>,
    pub from_index: bool,
    pub partial: bool,
}

#[derive(Default)]
pub struct SpaceProgress {
    pub scanned: AtomicU64,
    pub bytes: AtomicU64,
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
    let mut totals: HashMap<PathBuf, (u64, u64, bool)> = HashMap::new();
    let mut large = LargeFiles::new(TOP_FILES);
    let mut total = 0u64;
    let mut scanned = 0u64;
    let mut partial = false;
    // (읽을 폴더, 맨 위 자식)
    let mut stack: Vec<(PathBuf, Option<PathBuf>)> = vec![(root.to_path_buf(), None)];

    while let Some((dir, top)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            partial = true;
            continue;
        };
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let Ok(entry) = entry else {
                partial = true;
                continue;
            };
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                partial = true;
                continue;
            };
            let child_top = top.clone().unwrap_or_else(|| path.clone());
            if meta.is_dir() {
                totals.entry(child_top.clone()).or_insert((0, secs(&meta), true)).2 = true;
                if entry.file_type().is_ok_and(|kind| !kind.is_symlink()) {
                    stack.push((path, Some(child_top)));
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
                large.push(path, size, at);
            }
        }
    }

    let items = finish_items(
        totals
            .into_iter()
            .map(|(path, (size, at, is_dir))| SpaceItem { path, size, secs: at, is_dir })
            .collect(),
    );
    Some(SpaceReport {
        root: root.to_path_buf(),
        total,
        scanned,
        items,
        large_files: large.finish(),
        from_index: false,
        partial,
    })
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
