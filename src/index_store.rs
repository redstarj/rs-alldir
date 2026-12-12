//! 검색 색인을 작게 담는 저장소.
//!
//! 항목마다 전체 경로를 두지 않는다. 폴더 경로는 한 번만 저장하고, 항목은 폴더 번호와
//! 이름만 가진다. 이름은 큰 덩어리 하나에 이어 붙여 항목마다 메모리를 따로 잡지 않는다.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 지운 항목. 자리는 남기고 모았다가 한 번에 정리한다.
const DEAD: u16 = 1;
/// 다시 읽기를 시작한 뒤 아직 디스크에서 못 본 항목.
const STALE: u16 = 2;
/// 지운 자리가 이만큼 넘고 전체의 1/4을 넘으면 정리한다.
const COMPACT_MIN: usize = 1024;

#[derive(Clone, Copy)]
struct Entry {
    size: u64,
    /// 수정 시간 (1970년부터의 초).
    secs: u32,
    dir: u32,
    name_off: u32,
    name_len: u16,
    flags: u16,
}

#[derive(Clone, Default)]
pub struct Index {
    names: Vec<u8>,
    entries: Vec<Entry>,
    dirs: Vec<Arc<Path>>,
    dir_ids: HashMap<Arc<Path>, u32>,
    /// (폴더, 이름)의 해시 → 항목 번호. 표를 작게 두려고 해시는 32비트만 쓴다.
    lookup: HashMap<u32, u32>,
    /// 해시가 겹친 항목 (사실상 비어 있다).
    collided: Vec<u32>,
    dead: usize,
    hasher: RandomState,
}

/// 색인의 항목 하나.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    index: &'a Index,
    id: u32,
}

impl<'a> Item<'a> {
    fn entry(&self) -> &'a Entry {
        &self.index.entries[self.id as usize]
    }

    /// 검색에 쓰는 이름. 드라이브처럼 이름이 없는 경로는 None.
    pub fn name(&self) -> Option<&'a str> {
        if self.index.dirs[self.entry().dir as usize].as_os_str().is_empty() {
            return Path::new(self.index.name_of(self.id)).file_name().and_then(OsStr::to_str);
        }
        self.index.name_of(self.id).to_str()
    }

    pub fn dir(&self) -> &'a Path {
        &self.index.dirs[self.entry().dir as usize]
    }

    pub fn raw_name(&self) -> &'a OsStr {
        self.index.name_of(self.id)
    }

    pub fn path(&self) -> PathBuf {
        let dir = self.dir();
        if dir.as_os_str().is_empty() {
            PathBuf::from(self.raw_name())
        } else {
            dir.join(self.raw_name())
        }
    }

    pub fn size(&self) -> u64 {
        self.entry().size
    }

    pub fn secs(&self) -> u64 {
        u64::from(self.entry().secs)
    }
}

/// 경로를 (폴더, 이름)으로 나눈다. 나눌 수 없으면 폴더를 비우고 전체를 이름으로 둔다.
fn split(path: &Path) -> (&Path, &OsStr) {
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => (dir, name),
        _ => (Path::new(""), path.as_os_str()),
    }
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.len() - self.dead
    }

    fn name_of(&self, id: u32) -> &OsStr {
        let e = &self.entries[id as usize];
        let bytes = &self.names[e.name_off as usize..e.name_off as usize + usize::from(e.name_len)];
        // SAFETY: `push`가 `OsStr::as_encoded_bytes`의 결과를 잘라내지 않고 그대로 넣었다.
        unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
    }

    fn hash(&self, dir: u32, name: &OsStr) -> u32 {
        self.hasher.hash_one((dir, name.as_encoded_bytes())) as u32
    }

    fn is(&self, id: u32, dir: u32, name: &OsStr) -> bool {
        let e = &self.entries[id as usize];
        e.flags & DEAD == 0 && e.dir == dir && self.name_of(id) == name
    }

    fn find(&self, dir: u32, name: &OsStr) -> Option<u32> {
        let id = *self.lookup.get(&self.hash(dir, name))?;
        if self.is(id, dir, name) {
            return Some(id);
        }
        self.collided.iter().copied().find(|&id| self.is(id, dir, name))
    }

    fn id_of(&self, path: &Path) -> Option<u32> {
        let (dir, name) = split(path);
        self.find(*self.dir_ids.get(dir)?, name)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.id_of(path).is_some()
    }

    fn dir_id(&mut self, dir: &Path) -> u32 {
        if let Some(&id) = self.dir_ids.get(dir) {
            return id;
        }
        let shared: Arc<Path> = Arc::from(dir);
        let id = self.dirs.len() as u32;
        self.dirs.push(shared.clone());
        self.dir_ids.insert(shared, id);
        id
    }

    fn push(&mut self, dir: u32, name: &OsStr, size: u64, secs: u32, flags: u16) {
        let bytes = name.as_encoded_bytes();
        let Ok(name_len) = u16::try_from(bytes.len()) else { return };
        let id = self.entries.len() as u32;
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(bytes);
        self.entries.push(Entry { size, secs, dir, name_off, name_len, flags });
        let key = self.hash(dir, name);
        match self.lookup.get(&key) {
            Some(&old) if self.entries[old as usize].flags & DEAD == 0 => self.collided.push(id),
            _ => {
                self.lookup.insert(key, id);
            }
        }
    }

    /// 새 경로면 넣고 true. 이미 있으면 "디스크에서 봤다"고만 표시한다.
    pub fn insert(&mut self, path: &Path, size: u64, secs: u64) -> bool {
        let (dir, name) = split(path);
        let dir = self.dir_id(dir);
        if let Some(id) = self.find(dir, name) {
            self.entries[id as usize].flags &= !STALE;
            return false;
        }
        self.push(dir, name, size, u32::try_from(secs).unwrap_or(u32::MAX), 0);
        true
    }

    pub fn items(&self) -> impl Iterator<Item = Item<'_>> {
        (0..self.entries.len() as u32)
            .filter(|&id| self.entries[id as usize].flags & DEAD == 0)
            .map(move |id| Item { index: self, id })
    }

    /// 디스크를 처음부터 다시 읽기 시작한다.
    pub fn begin_scan(&mut self) {
        for e in &mut self.entries {
            e.flags |= STALE;
        }
    }

    /// 다시 읽는 동안 못 본 항목(지워진 파일)을 뺀다. 뺀 게 있으면 true.
    pub fn end_scan(&mut self) -> bool {
        let mut any = false;
        for e in &mut self.entries {
            if e.flags & STALE != 0 && e.flags & DEAD == 0 {
                e.flags |= DEAD;
                self.dead += 1;
                any = true;
            }
        }
        self.compact_if_wasteful();
        self.shrink();
        any
    }

    /// 자라면서 남긴 빈 자리를 돌려준다.
    fn shrink(&mut self) {
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
        self.dirs.shrink_to_fit();
        self.dir_ids.shrink_to_fit();
        self.lookup.shrink_to_fit();
    }

    /// `keep`이 거짓인 항목을 뺀다. 뺀 게 있으면 true.
    pub fn retain(&mut self, mut keep: impl FnMut(&Item) -> bool) -> bool {
        let gone: Vec<u32> = self.items().filter(|i| !keep(i)).map(|i| i.id).collect();
        self.kill(&gone)
    }

    /// 주어진 경로와 그 아래 항목을 모두 뺀다. 뺀 게 있으면 true.
    pub fn remove_under(&mut self, removed: &HashSet<PathBuf>) -> bool {
        if removed.is_empty() {
            return false;
        }
        // 폴더마다 한 번만 판단한다.
        let dir_gone: Vec<bool> = self.dirs.iter().map(|d| d.ancestors().any(|a| removed.contains(a))).collect();
        let mut gone: Vec<u32> = self.items().filter(|i| dir_gone[i.entry().dir as usize]).map(|i| i.id).collect();
        gone.extend(removed.iter().filter_map(|p| self.id_of(p)));
        self.kill(&gone)
    }

    fn kill(&mut self, ids: &[u32]) -> bool {
        let mut any = false;
        for &id in ids {
            let e = &mut self.entries[id as usize];
            if e.flags & DEAD == 0 {
                e.flags |= DEAD;
                self.dead += 1;
                any = true;
            }
        }
        self.compact_if_wasteful();
        any
    }

    fn compact_if_wasteful(&mut self) {
        if self.dead < COMPACT_MIN || self.dead * 4 < self.entries.len() {
            return;
        }
        let mut fresh = Index::default();
        for item in self.items() {
            let e = item.entry();
            let dir = fresh.dir_id(item.dir());
            fresh.push(dir, item.raw_name(), e.size, e.secs, e.flags);
        }
        *self = fresh;
    }
}

impl FromIterator<PathBuf> for Index {
    fn from_iter<T: IntoIterator<Item = PathBuf>>(paths: T) -> Self {
        let mut index = Index::default();
        for p in paths {
            index.insert(&p, 0, 0);
        }
        index
    }
}

#[cfg(test)]
impl Index {
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, path: &Path) -> Option<Item<'_>> {
        self.id_of(path).map(|id| Item { index: self, id })
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.items().map(|i| i.path()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn paths_come_back_whole_and_a_folder_is_stored_once() {
        let list = [p(r"C:\"), p(r"C:\a"), p(r"C:\a\x.txt"), p(r"C:\a\한글 파일.pdf"), p("alone")];
        let index: Index = list.iter().cloned().collect();
        assert_eq!(index.paths(), list);
        assert_eq!(index.dirs.iter().filter(|d| d.as_ref() == Path::new(r"C:\a")).count(), 1);
        let item = index.get(Path::new(r"C:\a\x.txt")).unwrap();
        assert_eq!(item.name(), Some("x.txt"));
        assert_eq!(index.get(Path::new(r"C:\")).unwrap().name(), None, "드라이브는 검색 결과가 아니다");
    }

    #[test]
    fn inserting_twice_keeps_one_entry_with_its_first_details() {
        let mut index = Index::default();
        assert!(index.insert(&p("d/a.txt"), 5, 100));
        assert!(!index.insert(&p("d/a.txt"), 9, 900));
        assert_eq!(index.len(), 1);
        let item = index.get(&p("d/a.txt")).unwrap();
        assert_eq!((item.size(), item.secs()), (5, 100));
    }

    #[test]
    fn a_scan_drops_only_what_was_not_seen_again() {
        let mut index: Index = [p("d/kept"), p("d/deleted")].into_iter().collect();
        index.begin_scan();
        index.insert(&p("d/kept"), 0, 0);
        index.insert(&p("d/created-while-scanning"), 0, 0);
        assert!(index.end_scan());
        assert_eq!(index.paths(), [p("d/kept"), p("d/created-while-scanning")]);
    }

    #[test]
    fn removing_a_folder_takes_everything_below_it() {
        let mut index: Index = [p("r/d"), p("r/d/x"), p("r/d/e/y"), p("r/dx"), p("r/f")].into_iter().collect();
        assert!(index.remove_under(&[p("r/d"), p("r/never")].into_iter().collect()));
        assert_eq!(index.paths(), [p("r/dx"), p("r/f")]);
        assert!(!index.contains(&p("r/d/x")));
        assert!(index.insert(&p("r/d/x"), 0, 0), "지운 경로는 다시 넣을 수 있다");
        assert!(index.contains(&p("r/d/x")));
    }

    #[test]
    fn many_removals_are_compacted_without_losing_the_rest() {
        let mut index: Index = (0..4000).map(|i| p(&format!("d/{i}"))).collect();
        assert!(index.retain(|i| i.name().is_some_and(|n| n.ends_with('7'))));
        assert_eq!(index.len(), 400);
        assert_eq!(index.entries.len(), 400, "지운 자리를 정리");
        assert!(index.contains(&p("d/17")) && !index.contains(&p("d/18")));
    }
}
