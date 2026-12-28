//! 검색 색인을 작게 담는 저장소.
//!
//! 항목마다 전체 경로를 두지 않는다. 폴더는 (부모 폴더 번호, 폴더 이름)으로 한 번만
//! 저장하고, 항목은 폴더 번호와 이름만 가진다. 이름은 큰 덩어리 하나에 이어 붙여
//! 항목마다 메모리를 따로 잡지 않는다. 찾기용 표에는 번호만 둔다.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};

use hashbrown::HashTable;

/// 지운 항목. 자리는 남기고 모았다가 한 번에 정리한다.
const DEAD: u8 = 1;
/// 다시 읽기를 시작한 뒤 아직 디스크에서 못 본 항목.
const STALE: u8 = 2;
/// 지운 자리가 이만큼 넘고 전체의 1/8을 넘으면 정리한다. 이름 덩어리도 함께 줄어든다.
const COMPACT_MIN: usize = 1024;

/// 부모가 없는 폴더(`C:\` 같은 맨 위, 상대 경로의 빈 폴더)의 부모 번호.
const NO_PARENT: u32 = u32::MAX;
/// 담을 수 있는 가장 큰 크기 (40비트, 약 1TB). 넘으면 이 값으로 적는다.
const MAX_SIZE: u64 = (1 << 40) - 1;

/// 항목 하나 (20바이트). 크기는 40비트로 나눠 담는다.
#[derive(Clone, Copy)]
struct Entry {
    size_low: u32,
    /// 수정 시간 (1970년부터의 초).
    secs: u32,
    dir: u32,
    name_off: u32,
    name_len: u16,
    size_high: u8,
    flags: u8,
}

/// 폴더 하나. 부모는 언제나 자기보다 앞 번호다.
#[derive(Clone, Copy)]
struct Dir {
    parent: u32,
    name_off: u32,
    name_len: u16,
}

#[derive(Clone, Default)]
pub struct Index {
    names: Vec<u8>,
    entries: Vec<Entry>,
    dirs: Vec<Dir>,
    /// (부모, 이름)으로 폴더 번호를 찾는다.
    dir_table: HashTable<u32>,
    /// (폴더, 이름)으로 살아 있는 항목 번호를 찾는다.
    lookup: HashTable<u32>,
    /// 방금 쓴 폴더. 목록은 폴더별로 몰려 오므로 대부분 여기서 끝난다.
    last_dir: Option<(PathBuf, u32)>,
    dead: usize,
    hasher: RandomState,
}

fn slice(names: &[u8], off: u32, len: u16) -> &OsStr {
    let bytes = &names[off as usize..off as usize + usize::from(len)];
    // SAFETY: `OsStr::as_encoded_bytes`의 결과를 잘라내지 않고 그대로 넣은 구간만 읽는다.
    unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
}

/// 자랄 때 두 배로 늘리지 않는다. 색인이 크면 두 배 성장이 수십 MB의 빈자리를 남긴다.
fn grow<T>(vec: &mut Vec<T>, need: usize) {
    if vec.len() + need > vec.capacity() {
        vec.reserve_exact((vec.capacity() / 8).max(need).max(64));
    }
}

fn key_hash(hasher: &RandomState, owner: u32, name: &OsStr) -> u64 {
    hasher.hash_one((owner, name.as_encoded_bytes()))
}

/// 색인의 항목 하나.
#[derive(Clone, Copy)]
pub struct Item<'a> {
    index: &'a Index,
    id: u32,
}

impl<'a> Item<'a> {
    pub fn id(&self) -> u32 {
        self.id
    }

    fn entry(&self) -> &'a Entry {
        &self.index.entries[self.id as usize]
    }

    /// 검색에 쓰는 이름. 드라이브처럼 이름이 없는 경로는 None.
    pub fn name(&self) -> Option<&'a str> {
        let dir = &self.index.dirs[self.entry().dir as usize];
        if dir.parent == NO_PARENT && dir.name_len == 0 {
            return Path::new(self.index.name_of(self.id)).file_name().and_then(OsStr::to_str);
        }
        self.index.name_of(self.id).to_str()
    }

    pub fn raw_name(&self) -> &'a OsStr {
        self.index.name_of(self.id)
    }

    pub fn path(&self) -> PathBuf {
        let mut path = self.index.dir_path(self.entry().dir);
        path.push(self.raw_name());
        path
    }

    /// 자식이 색인돼 있어 폴더임이 확실한 항목인지. 빈 폴더는 자식이 없어 여기서 알 수 없다.
    /// 디스크를 읽지 않으므로 검색에서 `path.is_dir()`(stat) 대신 먼저 쓴다.
    pub fn is_known_dir(&self) -> bool {
        self.index.find_dir_part(self.entry().dir, self.raw_name()).is_some()
    }

    /// 경로 맨 앞 글자(대문자). 드라이브 조건을 경로 문자열을 만들지 않고 거른다.
    pub fn drive_letter(&self) -> Option<char> {
        let mut chain = vec![self.entry().dir];
        let mut at = self.entry().dir;
        while self.index.dirs[at as usize].parent != NO_PARENT {
            at = self.index.dirs[at as usize].parent;
            chain.push(at);
        }
        chain.iter().rev().find_map(|&d| {
            let d = &self.index.dirs[d as usize];
            slice(&self.index.names, d.name_off, d.name_len).to_str().and_then(|n| n.chars().next())
        }).map(|c| c.to_ascii_uppercase())
    }

    pub fn size(&self) -> u64 {
        u64::from(self.entry().size_high) << 32 | u64::from(self.entry().size_low)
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
        slice(&self.names, e.name_off, e.name_len)
    }

    fn find(&self, dir: u32, name: &OsStr) -> Option<u32> {
        self.lookup
            .find(key_hash(&self.hasher, dir, name), |&id| self.entries[id as usize].dir == dir && self.name_of(id) == name)
            .copied()
    }

    fn find_dir_part(&self, parent: u32, name: &OsStr) -> Option<u32> {
        self.dir_table
            .find(key_hash(&self.hasher, parent, name), |&id| {
                let d = &self.dirs[id as usize];
                d.parent == parent && slice(&self.names, d.name_off, d.name_len) == name
            })
            .copied()
    }

    fn find_dir(&self, path: &Path) -> Option<u32> {
        if let Some((last, id)) = &self.last_dir {
            if last.as_os_str() == path.as_os_str() {
                return Some(*id);
            }
        }
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => self.find_dir_part(self.find_dir(parent)?, name),
            _ => self.find_dir_part(NO_PARENT, path.as_os_str()),
        }
    }

    /// 폴더 번호. 없으면 부모부터 차례로 만든다.
    fn make_dir(&mut self, path: &Path) -> u32 {
        let (parent, name) = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => (self.make_dir(parent), name),
            _ => (NO_PARENT, path.as_os_str()),
        };
        if let Some(id) = self.find_dir_part(parent, name) {
            return id;
        }
        let id = self.dirs.len() as u32;
        let name_off = self.names.len() as u32;
        grow(&mut self.names, name.len());
        grow(&mut self.dirs, 1);
        self.names.extend_from_slice(name.as_encoded_bytes());
        self.dirs.push(Dir { parent, name_off, name_len: name.len() as u16 });
        let Self { dir_table, dirs, names, hasher, .. } = self;
        dir_table.insert_unique(key_hash(hasher, parent, name), id, |&other| {
            let d = &dirs[other as usize];
            key_hash(hasher, d.parent, slice(names, d.name_off, d.name_len))
        });
        id
    }

    fn dir_id(&mut self, path: &Path) -> u32 {
        if let Some((last, id)) = &self.last_dir {
            if last.as_os_str() == path.as_os_str() {
                return *id;
            }
        }
        let id = self.make_dir(path);
        self.last_dir = Some((path.to_path_buf(), id));
        id
    }

    fn dir_path(&self, id: u32) -> PathBuf {
        let mut chain = vec![id];
        let mut at = id;
        while self.dirs[at as usize].parent != NO_PARENT {
            at = self.dirs[at as usize].parent;
            chain.push(at);
        }
        let mut path = PathBuf::new();
        for &d in chain.iter().rev() {
            let d = &self.dirs[d as usize];
            let name = slice(&self.names, d.name_off, d.name_len);
            // 빈 이름을 붙이면 끝에 구분자가 생긴다.
            if !name.is_empty() {
                path.push(name);
            }
        }
        path
    }

    /// 모든 폴더의 경로. 부모가 먼저라서 한 번에 만들어진다.
    fn all_dir_paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = Vec::with_capacity(self.dirs.len());
        for d in &self.dirs {
            let name = slice(&self.names, d.name_off, d.name_len);
            let path = match d.parent {
                NO_PARENT => PathBuf::from(name),
                parent => paths[parent as usize].join(name),
            };
            paths.push(path);
        }
        paths
    }

    fn id_of(&self, path: &Path) -> Option<u32> {
        let (dir, name) = split(path);
        self.find(self.find_dir(dir)?, name)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.id_of(path).is_some()
    }

    fn push(&mut self, dir: u32, name: &OsStr, size: u64, secs: u32, flags: u8) {
        let bytes = name.as_encoded_bytes();
        let Ok(name_len) = u16::try_from(bytes.len()) else { return };
        let id = self.entries.len() as u32;
        let name_off = self.names.len() as u32;
        grow(&mut self.names, bytes.len());
        grow(&mut self.entries, 1);
        self.names.extend_from_slice(bytes);
        let size = size.min(MAX_SIZE);
        self.entries.push(Entry { size_low: size as u32, size_high: (size >> 32) as u8, secs, dir, name_off, name_len, flags });
        let Self { lookup, entries, names, hasher, .. } = self;
        lookup.insert_unique(key_hash(hasher, dir, name), id, |&other| {
            let e = &entries[other as usize];
            key_hash(hasher, e.dir, slice(names, e.name_off, e.name_len))
        });
    }

    /// 새 경로면 넣고 true. 이미 있으면 크기·수정시간을 새 값으로 고치고,
    /// 달라졌으면 true. (0, 0)은 "모름"이라 옛 값을 지우지 않는다.
    pub fn insert(&mut self, path: &Path, size: u64, secs: u64) -> bool {
        let (dir, name) = split(path);
        let dir = self.dir_id(dir);
        if let Some(id) = self.find(dir, name) {
            let entry = &mut self.entries[id as usize];
            entry.flags &= !STALE;
            if size == 0 && secs == 0 {
                return false;
            }
            let capped = size.min(MAX_SIZE);
            let secs = u32::try_from(secs).unwrap_or(u32::MAX);
            let changed = entry.size_low != capped as u32
                || entry.size_high != (capped >> 32) as u8
                || entry.secs != secs;
            entry.size_low = capped as u32;
            entry.size_high = (capped >> 32) as u8;
            entry.secs = secs;
            return changed;
        }
        self.push(dir, name, size, u32::try_from(secs).unwrap_or(u32::MAX), 0);
        true
    }

    /// 항목 번호로 경로를 만든다. 후보를 번호만 모아 두고 골라낸 뒤에만
    /// 경로를 만들 때 쓴다 (전부 경로로 만들면 메모리를 크게 잡는다).
    pub fn path_of(&self, id: u32) -> PathBuf {
        Item { index: self, id }.path()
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
        for id in 0..self.entries.len() as u32 {
            let flags = self.entries[id as usize].flags;
            if flags & STALE != 0 && flags & DEAD == 0 {
                self.bury(id);
                any = true;
            }
        }
        self.compact_if_wasteful();
        self.shrink();
        any
    }

    /// 자라면서 남긴 빈 자리를 돌려준다. 딱 맞게 줄이면 다음 항목 하나에
    /// 용량이 다시 크게 자라므로 조금(1/16) 여유를 남긴다.
    pub fn shrink(&mut self) {
        self.names.shrink_to(self.names.len() + self.names.len() / 16 + 1024);
        self.entries.shrink_to(self.entries.len() + self.entries.len() / 16 + 64);
        self.dirs.shrink_to(self.dirs.len() + self.dirs.len() / 16 + 64);
        // 찾기 표는 칸 수가 2의 거듭제곱이라, 조금 줄여 봐야 다음 삽입에서
        // 다시 두 배가 된다. 두 배 넘게 남을 때만 줄인다.
        let Self { lookup, entries, dir_table, dirs, names, hasher, .. } = self;
        if lookup.capacity() > lookup.len() * 2 {
            lookup.shrink_to_fit(|&id| {
                let e = &entries[id as usize];
                key_hash(hasher, e.dir, slice(names, e.name_off, e.name_len))
            });
        }
        if dir_table.capacity() > dir_table.len() * 2 {
            dir_table.shrink_to_fit(|&id| {
                let d = &dirs[id as usize];
                key_hash(hasher, d.parent, slice(names, d.name_off, d.name_len))
            });
        }
    }

    /// 보이는 폴더들의 크기를 색인 한 번 훑기로 합친다.
    /// 폴더마다 합계를 저장하지 않으므로 색인 메모리는 늘지 않는다.
    pub fn folder_sizes(&self, paths: &[PathBuf]) -> HashMap<PathBuf, u64> {
        let wanted: HashMap<u32, usize> = paths
            .iter()
            .enumerate()
            .filter_map(|(at, path)| self.find_dir(path).map(|dir| (dir, at)))
            .collect();
        let mut totals = vec![0u64; paths.len()];
        if wanted.is_empty() {
            return HashMap::new();
        }
        for item in self.items() {
            if item.is_known_dir() {
                continue;
            }
            let mut dir = item.entry().dir;
            loop {
                if let Some(&at) = wanted.get(&dir) {
                    totals[at] = totals[at].saturating_add(item.size());
                }
                let parent = self.dirs[dir as usize].parent;
                if parent == NO_PARENT {
                    break;
                }
                dir = parent;
            }
        }
        wanted.into_iter().map(|(_, at)| (paths[at].clone(), totals[at])).collect()
    }

    /// 한 폴더 아래 공간 사용량. 맨 위 자식별 합계와 큰 파일 상위만 돌려준다.
    pub fn space_usage(&self, root: &Path) -> Option<crate::space::SpaceReport> {
        let root_dir = self.find_dir(root)?;
        let mut totals: HashMap<PathBuf, (u64, u64, bool)> = HashMap::new();
        let mut large = crate::space::LargeFiles::new(crate::space::TOP_FILES);
        let mut total = 0u64;
        let mut scanned = 0u64;
        for item in self.items() {
            if item.is_known_dir() {
                continue;
            }
            // 파일이 든 폴더에서 위로 올라가며 root의 바로 아래 자식을 찾는다.
            let mut dir = item.entry().dir;
            let top = if dir == root_dir {
                item.path()
            } else {
                let mut found = None;
                while dir != root_dir {
                    let parent = self.dirs[dir as usize].parent;
                    if parent == NO_PARENT {
                        break;
                    }
                    if parent == root_dir {
                        found = Some(self.dir_path(dir));
                        break;
                    }
                    dir = parent;
                }
                let Some(top) = found else { continue };
                top
            };
            let size = item.size();
            total = total.saturating_add(size);
            scanned += 1;
            let slot = totals.entry(top).or_insert((0, item.secs(), false));
            slot.0 = slot.0.saturating_add(size);
            slot.1 = slot.1.max(item.secs());
            slot.2 = slot.2 || item.entry().dir != root_dir;
            large.push(item.path(), size, item.secs());
        }
        let items = crate::space::finish_items(
            totals
                .into_iter()
                .map(|(path, (size, secs, is_dir))| crate::space::SpaceItem { path, size, secs, is_dir })
                .collect(),
        );
        let large_files = large.finish();
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let candidates = crate::space::candidates_from_items(&items, &large_files, now_secs);
        Some(crate::space::SpaceReport {
            root: root.to_path_buf(),
            total,
            scanned,
            items,
            large_files,
            candidates,
            skipped_folders: 0,
            read_errors: 0,
            from_index: true,
            partial: false,
        })
    }

    /// `dirs`에 바로 들어 있는 항목의 이름.
    pub fn children(&self, dirs: &HashSet<PathBuf>) -> HashMap<PathBuf, Vec<OsString>> {
        let wanted: HashMap<u32, &PathBuf> = dirs.iter().filter_map(|p| Some((self.find_dir(p)?, p))).collect();
        let mut found: HashMap<PathBuf, Vec<OsString>> = HashMap::new();
        for item in self.items() {
            if let Some(path) = wanted.get(&item.entry().dir) {
                found.entry((*path).clone()).or_default().push(item.raw_name().to_os_string());
            }
        }
        found
    }

    /// 폴더 경로, 이름 순으로 모든 항목을 넘긴다 (캐시를 늘 같은 순서로 쓴다).
    pub fn visit_sorted(&self, mut visit: impl FnMut(Item<'_>, &Path) -> io::Result<()>) -> io::Result<()> {
        let paths = self.all_dir_paths();
        let mut order: Vec<u32> = (0..self.dirs.len() as u32).collect();
        order.sort_by(|&a, &b| paths[a as usize].cmp(&paths[b as usize]));
        let mut rank = vec![0u32; self.dirs.len()];
        for (at, &dir) in order.iter().enumerate() {
            rank[dir as usize] = at as u32;
        }
        let mut ids: Vec<u32> = self.items().map(|i| i.id).collect();
        ids.sort_by(|&a, &b| {
            let at = |id: u32| rank[self.entries[id as usize].dir as usize];
            at(a).cmp(&at(b)).then_with(|| self.name_of(a).cmp(self.name_of(b)))
        });
        let mut full = PathBuf::new();
        for id in ids {
            let item = Item { index: self, id };
            full.clone_from(&paths[item.entry().dir as usize]);
            full.push(item.raw_name());
            visit(item, &full)?;
        }
        Ok(())
    }

    /// 색인이 잡고 있는 힙 크기.
    #[cfg(test)]
    fn heap_bytes(&self) -> usize {
        self.names.capacity()
            + self.entries.capacity() * std::mem::size_of::<Entry>()
            + self.dirs.capacity() * std::mem::size_of::<Dir>()
            + self.lookup.allocation_size()
            + self.dir_table.allocation_size()
    }

    /// 항목 하나를 지운 것으로 표시하고 찾기 표에서 뺀다.
    fn bury(&mut self, id: u32) {
        let dir = self.entries[id as usize].dir;
        let hash = key_hash(&self.hasher, dir, self.name_of(id));
        if let Ok(slot) = self.lookup.find_entry(hash, |&other| other == id) {
            slot.remove();
        }
        self.entries[id as usize].flags |= DEAD;
        self.dead += 1;
    }

    /// `keep`이 거짓인 항목을 뺀다. 뺀 게 있으면 true. (시험에서만 쓴다.
    /// 화면 쪽 지우기는 `remove_under`로 한다.)
    #[cfg(test)]
    pub fn retain(&mut self, mut keep: impl FnMut(&Item) -> bool) -> bool {
        let gone: Vec<u32> = self.items().filter(|i| !keep(i)).map(|i| i.id).collect();
        self.kill(&gone)
    }

    /// 주어진 경로와 그 아래 항목을 모두 뺀다. 뺀 게 있으면 true.
    pub fn remove_under(&mut self, removed: &HashSet<PathBuf>) -> bool {
        if removed.is_empty() {
            return false;
        }
        // 부모가 앞 번호라서 한 번 훑으면 아래 폴더까지 정해진다.
        let mut dir_gone = vec![false; self.dirs.len()];
        for path in removed {
            if let Some(id) = self.find_dir(path) {
                dir_gone[id as usize] = true;
            }
        }
        for i in 0..self.dirs.len() {
            let parent = self.dirs[i].parent;
            if parent != NO_PARENT && dir_gone[parent as usize] {
                dir_gone[i] = true;
            }
        }
        let mut gone: Vec<u32> = self.items().filter(|i| dir_gone[i.entry().dir as usize]).map(|i| i.id).collect();
        gone.extend(removed.iter().filter_map(|p| self.id_of(p)));
        self.kill(&gone)
    }

    fn kill(&mut self, ids: &[u32]) -> bool {
        let mut any = false;
        for &id in ids {
            if self.entries[id as usize].flags & DEAD == 0 {
                self.bury(id);
                any = true;
            }
        }
        self.compact_if_wasteful();
        any
    }

    fn compact_if_wasteful(&mut self) {
        if self.dead < COMPACT_MIN || self.dead * 8 < self.entries.len() {
            return;
        }
        // 새 색인을 통째로 만들면 그 순간 메모리가 두 배가 되고, 힙이 그만큼을
        // 붙잡아 둔다. 제자리에서 당기고 이름 덩어리만 새로 만든다.
        let mut used = vec![false; self.dirs.len()];
        for e in &self.entries {
            if e.flags & DEAD == 0 {
                used[e.dir as usize] = true;
            }
        }
        for i in (0..self.dirs.len()).rev() {
            let parent = self.dirs[i].parent;
            if used[i] && parent != NO_PARENT {
                used[parent as usize] = true;
            }
        }
        let live_bytes: usize = self.entries.iter().filter(|e| e.flags & DEAD == 0).map(|e| usize::from(e.name_len)).sum::<usize>()
            + self.dirs.iter().zip(&used).filter(|(_, &u)| u).map(|(d, _)| usize::from(d.name_len)).sum::<usize>();
        let mut names: Vec<u8> = Vec::with_capacity(live_bytes + live_bytes / 16 + 1024);
        let mut remap = vec![NO_PARENT; self.dirs.len()];
        let mut dirs: Vec<Dir> = Vec::with_capacity(used.iter().filter(|&&u| u).count());
        for (i, d) in self.dirs.iter().enumerate() {
            if !used[i] {
                continue;
            }
            remap[i] = dirs.len() as u32;
            let name_off = names.len() as u32;
            names.extend_from_slice(&self.names[d.name_off as usize..d.name_off as usize + usize::from(d.name_len)]);
            let parent = if d.parent == NO_PARENT { NO_PARENT } else { remap[d.parent as usize] };
            dirs.push(Dir { parent, name_off, name_len: d.name_len });
        }
        let mut write = 0usize;
        for read in 0..self.entries.len() {
            let mut e = self.entries[read];
            if e.flags & DEAD != 0 {
                continue;
            }
            let name_off = names.len() as u32;
            names.extend_from_slice(&self.names[e.name_off as usize..e.name_off as usize + usize::from(e.name_len)]);
            e.name_off = name_off;
            e.dir = remap[e.dir as usize];
            self.entries[write] = e;
            write += 1;
        }
        self.entries.truncate(write);
        self.names = names;
        self.dirs = dirs;
        self.dead = 0;
        self.last_dir = None;
        self.lookup.clear();
        self.dir_table.clear();
        let Self { lookup, entries, dir_table, dirs, names, hasher, .. } = self;
        for id in 0..entries.len() as u32 {
            let e = &entries[id as usize];
            lookup.insert_unique(key_hash(hasher, e.dir, slice(names, e.name_off, e.name_len)), id, |&other| {
                let e = &entries[other as usize];
                key_hash(hasher, e.dir, slice(names, e.name_off, e.name_len))
            });
        }
        for id in 0..dirs.len() as u32 {
            let d = &dirs[id as usize];
            dir_table.insert_unique(key_hash(hasher, d.parent, slice(names, d.name_off, d.name_len)), id, |&other| {
                let d = &dirs[other as usize];
                key_hash(hasher, d.parent, slice(names, d.name_off, d.name_len))
            });
        }
        self.shrink();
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
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn paths_come_back_whole_and_a_folder_is_stored_once() {
        let list = [p(r"C:\"), p(r"C:\a"), p(r"C:\a\x.txt"), p(r"C:\a\한글 파일.pdf"), p("alone")];
        let index: Index = list.iter().cloned().collect();
        assert_eq!(index.paths(), list);
        assert_eq!(index.all_dir_paths().iter().filter(|d| d.as_path() == Path::new(r"C:\a")).count(), 1);
        let item = index.get(Path::new(r"C:\a\x.txt")).unwrap();
        assert_eq!(item.name(), Some("x.txt"));
        assert_eq!(index.get(Path::new(r"C:\")).unwrap().name(), None, "드라이브는 검색 결과가 아니다");
    }

    #[test]
    fn inserting_twice_keeps_one_entry_and_updates_its_details() {
        let mut index = Index::default();
        assert!(index.insert(&p("d/a.txt"), 5, 100));
        assert!(index.insert(&p("d/a.txt"), 9, 900), "크기·시간이 달라지면 바뀐 것으로 본다");
        assert!(!index.insert(&p("d/a.txt"), 9, 900), "같으면 바뀌지 않았다");
        assert!(!index.insert(&p("d/a.txt"), 0, 0), "모름(0,0)은 옛 값을 지우지 않는다");
        assert_eq!(index.len(), 1);
        let item = index.get(&p("d/a.txt")).unwrap();
        assert_eq!((item.size(), item.secs()), (9, 900));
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

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn folders_that_are_entries_and_odd_roots_come_back_whole() {
        let list = [p(r"C:\"), p(r"C:\Users"), p(r"C:\Users\me"), p(r"C:\Users\me\a.txt"), p(r"D:\"), p(r"d\rel.txt")];
        let mut index: Index = list.iter().cloned().collect();
        assert_eq!(index.paths(), list);
        assert!(list.iter().all(|path| index.contains(path)));
        assert!(!index.contains(&p(r"C:\Users\me\b.txt")) && !index.contains(&p(r"E:\Users")));
        assert!(index.remove_under(&[p(r"C:\Users")].into_iter().collect()));
        assert_eq!(index.paths(), [p(r"C:\"), p(r"D:\"), p(r"d\rel.txt")]);
        assert!(index.insert(&p(r"C:\Users\me\a.txt"), 0, 0));
        assert!(index.contains(&p(r"C:\Users\me\a.txt")));
    }

    #[test]
    fn sizes_survive_and_huge_ones_are_capped() {
        let mut index = Index::default();
        index.insert(&p("d/big"), 5 << 32, 1);
        index.insert(&p("d/huge"), u64::MAX, 2);
        assert_eq!(index.get(&p("d/big")).unwrap().size(), 5 << 32);
        assert_eq!(index.get(&p("d/huge")).unwrap().size(), (1 << 40) - 1);
    }

    #[test]
    fn folder_sizes_and_space_usage_come_from_the_index() {
        let mut index = Index::default();
        index.insert(&p("r/a/one.bin"), 30, 100);
        index.insert(&p("r/a/deep/two.bin"), 20, 200);
        index.insert(&p("r/b/three.bin"), 10, 300);
        index.insert(&p("r/top.bin"), 5, 400);
        index.insert(&p("elsewhere/big.bin"), 999, 500);

        let sizes = index.folder_sizes(&[p("r/a"), p("r/b"), p("r/none")]);
        assert_eq!(sizes[&p("r/a")], 50);
        assert_eq!(sizes[&p("r/b")], 10);
        assert!(!sizes.contains_key(&p("r/none")));

        let report = index.space_usage(Path::new("r")).unwrap();
        assert!(report.from_index);
        assert_eq!(report.total, 65);
        assert_eq!(report.scanned, 4);
        assert_eq!(report.items[0].path, p("r/a"));
        assert_eq!(report.items[0].size, 50);
        assert!(report.items[0].is_dir);
        assert_eq!(report.large_files[0].path, p("r/a/one.bin"));
    }

    #[test]
    fn compaction_keeps_nested_folders_whole() {
        let mut index: Index = (0..3000).map(|i| p(&format!(r"C:\a\b{}\f{i}", i % 7))).collect();
        assert!(index.retain(|i| i.name().is_some_and(|n| n.ends_with('1'))));
        assert!(index.contains(&p(r"C:\a\b4\f11")));
        assert_eq!(index.len(), 300);
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn children_lists_only_direct_entries() {
        let index: Index = [p(r"C:\a\x"), p(r"C:\a\sub"), p(r"C:\a\sub\y"), p(r"C:\b\z")].into_iter().collect();
        let found = index.children(&[p(r"C:\a"), p(r"C:\none")].into_iter().collect());
        let mut names = found[&p(r"C:\a")].clone();
        names.sort();
        assert_eq!(names, ["sub", "x"]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn a_large_index_stays_within_its_memory_budget() {
        // 실제 드라이브처럼: 폴더 하나에 파일 20개, 폴더 깊이 6, 이름 16바이트.
        let mut index = Index::default();
        for i in 0..100_000u32 {
            let dir = i / 20;
            index.insert(&p(&format!("/home/someone/projects/group{:02}/folder{:05}/file{i:08}.dat", dir % 50, dir)), 1, 1);
        }
        index.shrink();
        let per_entry = index.heap_bytes() / index.len();
        assert!(per_entry <= 50, "항목당 {per_entry}바이트");
    }

    #[test]
    fn growth_after_shrink_stays_small() {
        let mut index = Index::default();
        for i in 0..100_000u32 {
            index.insert(&p(&format!("d{}/file{i:08}.dat", i / 20)), 1, 1);
        }
        index.shrink();
        let before = index.heap_bytes();
        // 감시로 새 파일이 조금씩 들어오는 상황. 용량이 두 배로 뛰면 안 된다.
        for i in 100_000..101_000u32 {
            index.insert(&p(&format!("d{}/file{i:08}.dat", i / 20)), 1, 1);
        }
        let after = index.heap_bytes();
        assert!(after < before + before / 8, "조금 늘었는데 힙이 {before} -> {after}");
    }

    /// 114만 개 색인의 힙 크기 측정 (수동 실행).
    #[test]
    #[ignore]
    fn measure_1_14m() {
        let mut index = Index::default();
        for i in 0..1_143_608u32 {
            let dir = i / 20;
            index.insert(&p(&format!("/home/someone/projects/group{:02}/folder{:05}/file{i:08}.dat", dir % 50, dir)), 1, 1);
        }
        eprintln!("names cap={} len={} entries cap={} dirs cap={} len={} lookup cap={} len={} alloc={} dir_table cap={} alloc={}", index.names.capacity(), index.names.len(), index.entries.capacity(), index.dirs.capacity(), index.dirs.len(), index.lookup.capacity(), index.lookup.len(), index.lookup.allocation_size(), index.dir_table.capacity(), index.dir_table.allocation_size());
        eprintln!("scan done: len={} heap={:.1}MB per={}B", index.len(), index.heap_bytes() as f64 / 1e6, index.heap_bytes() / index.len());
        index.shrink();
        eprintln!("shrunk:    heap={:.1}MB per={}B", index.heap_bytes() as f64 / 1e6, index.heap_bytes() / index.len());
        for i in 1_143_608..1_153_608u32 {
            let dir = i / 20;
            index.insert(&p(&format!("/home/someone/projects/group{:02}/folder{:05}/file{i:08}.dat", dir % 50, dir)), 1, 1);
        }
        eprintln!("+10k watch inserts: heap={:.1}MB", index.heap_bytes() as f64 / 1e6);
    }
}
