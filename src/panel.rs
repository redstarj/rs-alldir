//! QDir식 4분할 탐색기의 한 패널.
//!
//! 각 패널은 독립적인 현재 폴더를 가지며, 폴더 진입/상위 이동이 가능하다.

use crate::lang::tr;
use std::fs;
use std::path::{Path, PathBuf};

/// "내 PC"(드라이브 목록)를 가리키는 가상 위치. 실제 폴더 경로와 겹치지 않는 값이다.
pub const MY_PC_NAME: &str = "::mypc::";

pub fn my_pc() -> PathBuf {
    PathBuf::from(MY_PC_NAME)
}

pub fn is_my_pc(path: &Path) -> bool {
    path.as_os_str() == MY_PC_NAME
}

/// "내 PC" 화면의 줄 종류.
#[derive(Debug, Clone)]
pub enum PcRow {
    /// 구역 제목 ("폴더(6)").
    Header,
    /// 폴더나 드라이브 한 줄.
    Item { kind: String, total: Option<u64>, free: Option<u64>, is_drive: bool },
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<String>,
    /// "내 PC" 화면에서만 쓰는 추가 정보.
    pub pc: Option<PcRow>,
}

impl Entry {
    /// 선택할 수 없는 구역 제목 줄인지.
    pub fn is_header(&self) -> bool {
        matches!(self.pc, Some(PcRow::Header))
    }
}

/// 목록 정렬 기준.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Date,
    Kind,
}

/// "내 PC" 화면의 정렬 열.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcSort {
    Name,
    Kind,
    Total,
    Free,
}

/// 구역 제목 줄은 그대로 두고, 제목 사이의 항목만 정렬한다.
fn sort_pc_entries(entries: &mut [Entry], key: PcSort, asc: bool) {
    fn value(e: &Entry) -> (String, Option<u64>, Option<u64>) {
        match &e.pc {
            Some(PcRow::Item { kind, total, free, .. }) => (kind.clone(), *total, *free),
            _ => (String::new(), None, None),
        }
    }
    // Windows 탐색기처럼 드라이브의 "이름"순은 볼륨 이름이 아니라 드라이브 문자순이다.
    fn name_key(e: &Entry) -> String {
        match e.pc {
            Some(PcRow::Item { is_drive: true, .. }) => e.path.to_string_lossy().to_lowercase(),
            _ => e.name.to_lowercase(),
        }
    }
    for section in entries.split_mut(Entry::is_header) {
        section.sort_by(|a, b| {
            let (va, vb) = (value(a), value(b));
            let by_name = name_key(a).cmp(&name_key(b));
            let order = match key {
                PcSort::Name => by_name,
                PcSort::Kind => va.0.cmp(&vb.0).then(by_name),
                PcSort::Total => va.1.cmp(&vb.1).then(by_name),
                PcSort::Free => va.2.cmp(&vb.2).then(by_name),
            };
            if asc { order } else { order.reverse() }
        });
    }
}

fn kind_of(e: &Entry) -> String {
    Path::new(&e.name)
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// 보기 메뉴의 정렬 기준이 "내 PC"에서 가리키는 열.
fn pc_column(key: SortKey) -> Option<PcSort> {
    match key {
        SortKey::Name => Some(PcSort::Name),
        SortKey::Kind => Some(PcSort::Kind),
        SortKey::Size => Some(PcSort::Total),
        SortKey::Date => None,
    }
}

/// 폴더는 항상 먼저, 그 안에서 `key` 기준 (내림차순이면 뒤집는다).
pub fn sort_entries(entries: &mut [Entry], key: SortKey, asc: bool) {
    entries.sort_by(|a, b| {
        let by_key = match key {
            SortKey::Name => std::cmp::Ordering::Equal,
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Date => a.modified.cmp(&b.modified),
            SortKey::Kind => kind_of(a).cmp(&kind_of(b)),
        };
        let by_key = if asc { by_key } else { by_key.reverse() };
        let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
        let by_name = if key == SortKey::Name && !asc { by_name.reverse() } else { by_name };
        b.is_dir.cmp(&a.is_dir).then(by_key).then(by_name)
    });
}

/// 사진이 대부분인 폴더인지 (파일 3개 이상, 그중 60% 이상이 이미지).
pub fn looks_like_photo_folder(entries: &[Entry]) -> bool {
    let files: Vec<&Entry> = entries.iter().filter(|e| !e.is_dir && !e.is_header()).collect();
    let images = files.iter().filter(|e| crate::preview::is_image_path(&e.path)).count();
    files.len() >= 3 && images * 100 >= files.len() * 60
}

#[derive(Debug, Clone)]
pub struct Panel {
    /// 뒤로·앞으로 이동에 쓰는 지나온 폴더.
    pub history: History,
    /// 목록에 이미지 썸네일을 보여 줄지 (보기 메뉴, 사진 폴더는 자동).
    pub thumbs: bool,
    /// 숨김·시스템 파일도 목록에 보일지.
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    /// "내 PC" 화면의 정렬 (고르기 전에는 원래 순서).
    pub pc_sort: Option<(PcSort, bool)>,
    pub current_dir: PathBuf,
    pub entries: Vec<Entry>,
    /// 4단계: 이 패널에서 선택한 항목들 (Ctrl/Shift 다중 선택).
    pub selection: Vec<PathBuf>,
    /// Shift+클릭 범위 선택의 기준점.
    pub anchor: Option<PathBuf>,
    /// 압축 파일 안을 못 열었을 때의 이유 (암호가 필요하다 등). 정상이면 None.
    pub archive_error: Option<String>,
    /// 키보드(방향키)로 움직이는 현재 행. 클릭하면 그 행이 된다.
    pub cursor: Option<PathBuf>,
}

/// 지나온 폴더 (탭마다 따로 가진다).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
}

const HISTORY_LIMIT: usize = 50;

impl Panel {
    /// 지금 "내 PC"(드라이브 목록)를 보고 있는지.
    pub fn is_my_pc(&self) -> bool {
        is_my_pc(&self.current_dir)
    }

    /// 지금 압축 파일 안을 보고 있는지.
    pub fn is_archive(&self) -> bool {
        crate::archive::split(&self.current_dir).is_some()
    }

    pub fn new(dir: PathBuf) -> Self {
        let mut p = Self {
            history: History::default(),
            thumbs: false,
            show_hidden: false,
            sort_key: SortKey::Name,
            sort_asc: true,
            pc_sort: None,
            current_dir: dir,
            entries: Vec::new(),
            selection: Vec::new(),
            anchor: None,
            archive_error: None,
            cursor: None,
        };
        p.refresh();
        p
    }

    /// 클릭으로 선택 상태를 바꾼다 (4단계 다중 선택).
    /// - Ctrl+클릭: 해당 항목만 추가/제거 (토글)
    /// - Shift+클릭: 기준점(anchor)부터 클릭한 항목까지 범위 선택
    /// - 그냥 클릭: 해당 항목 하나만 선택
    pub fn click_select(&mut self, path: &Path, ctrl: bool, shift: bool) {
        self.cursor = Some(path.to_path_buf());
        if ctrl {
            if let Some(pos) = self.selection.iter().position(|p| p == path) {
                self.selection.remove(pos);
            } else {
                self.selection.push(path.to_path_buf());
                self.anchor = Some(path.to_path_buf());
            }
            return;
        }
        if shift {
            if let Some(anchor) = self.anchor.clone() {
                let a = self.entries.iter().position(|e| e.path == anchor);
                let b = self.entries.iter().position(|e| e.path == path);
                if let (Some(a), Some(b)) = (a, b) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    self.selection = self.entries[lo..=hi]
                        .iter()
                        .map(|e| e.path.clone())
                        .collect();
                    return;
                }
            }
            // 기준점이 없으면 그냥 하나만 선택한다.
            self.selection = vec![path.to_path_buf()];
            self.anchor = Some(path.to_path_buf());
            return;
        }
        self.selection = vec![path.to_path_buf()];
        self.anchor = Some(path.to_path_buf());
    }

    /// 미리보기가 `path`로 옮겨갔을 때 선택도 따라간다.
    /// 목록에 없는 파일이면 비운다 (안 보이는 파일이 작업 대상이 되지 않게).
    pub fn follow(&mut self, path: &Path) {
        if self.entries.iter().any(|e| e.path == path) {
            self.selection = vec![path.to_path_buf()];
            self.anchor = Some(path.to_path_buf());
        } else {
            self.clear_selection();
        }
    }

    /// 현재 행의 항목 (방향키가 서 있는 곳).
    pub fn cursor_entry(&self) -> Option<&Entry> {
        let c = self.cursor.as_ref()?;
        self.entries.iter().find(|e| &e.path == c)
    }

    /// 방향키로 현재 행을 `delta`칸 옮긴다. `extend`(Shift)면 기준점부터 범위를 선택한다.
    /// 옮긴 뒤의 행 번호를 돌려준다 (목록이 비어 있으면 None).
    pub fn move_cursor(&mut self, delta: isize, extend: bool) -> Option<usize> {
        let n = self.entries.len() as isize;
        if n == 0 {
            return None;
        }
        let cur = self.cursor_entry().and_then(|c| self.entries.iter().position(|e| e.path == c.path));
        let base = match cur {
            Some(i) => i as isize,
            None if delta > 0 => -1,
            None => n,
        };
        let mut next = base.saturating_add(delta).clamp(0, n - 1) as usize;
        // 구역 제목 줄은 건너뛴다 (가는 방향으로, 없으면 반대 방향으로).
        if self.entries[next].is_header() {
            let dir: isize = if delta < 0 { -1 } else { 1 };
            let find = |from: isize, step: isize| {
                let mut i = from;
                while i >= 0 && i < n {
                    if !self.entries[i as usize].is_header() {
                        return Some(i as usize);
                    }
                    i += step;
                }
                None
            };
            match find(next as isize, dir).or_else(|| find(next as isize, -dir)) {
                Some(i) => next = i,
                None => return None,
            }
        }
        let path = self.entries[next].path.clone();
        if extend {
            let anchor = self
                .anchor
                .as_ref()
                .and_then(|a| self.entries.iter().position(|e| &e.path == a))
                .or(cur)
                .unwrap_or(next);
            let (lo, hi) = (anchor.min(next), anchor.max(next));
            self.selection = self.entries[lo..=hi].iter().map(|e| e.path.clone()).collect();
            if self.anchor.is_none() {
                self.anchor = Some(self.entries[anchor].path.clone());
            }
        } else {
            self.selection = vec![path.clone()];
            self.anchor = Some(path.clone());
        }
        self.cursor = Some(path);
        Some(next)
    }

    /// 이 패널의 모든 항목을 선택한다 (Ctrl+A).
    pub fn select_all(&mut self) {
        self.selection = self.entries.iter().filter(|e| !e.is_header()).map(|e| e.path.clone()).collect();
        self.anchor = self.entries.iter().find(|e| !e.is_header()).map(|e| e.path.clone());
    }

    /// 선택을 비운다.
    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.anchor = None;
    }

    /// 목록에 없는 경로는 선택에서 뺀다 (폴더 이동/새로고침 후).
    fn prune_selection(&mut self) {
        let present: std::collections::HashSet<&PathBuf> =
            self.entries.iter().map(|e| &e.path).collect();
        self.selection.retain(|p| present.contains(p));
        if let Some(a) = &self.anchor {
            if !present.contains(a) {
                self.anchor = None;
            }
        }
        if self.cursor.as_ref().is_some_and(|c| !present.contains(c)) {
            self.cursor = None;
        }
    }

    /// 현재 폴더의 항목 목록을 다시 읽는다. 디렉터리 먼저, 이름순.
    pub fn refresh(&mut self) {
        self.archive_error = None;
        if self.is_my_pc() {
            self.entries = my_pc_entries();
            if let Some((key, asc)) = self.pc_sort {
                sort_pc_entries(&mut self.entries, key, asc);
            }
            self.prune_selection();
            return;
        }
        if let Some((zip, inner)) = crate::archive::split(&self.current_dir) {
            let listed = match crate::archive::list(&zip, &inner) {
                Ok(v) => v,
                Err(e) => {
                    self.archive_error = Some(e);
                    Vec::new()
                }
            };
            let mut entries: Vec<Entry> = listed
                .into_iter()
                .map(|i| Entry {
                    path: crate::archive::join(&zip, &i.inner),
                    name: i.name,
                    is_dir: i.is_dir,
                    size: i.size,
                    modified: i.modified,
                    pc: None,
                })
                .collect();
            sort_entries(&mut entries, self.sort_key, self.sort_asc);
            self.entries = entries;
            self.prune_selection();
            return;
        }
        let mut entries: Vec<Entry> = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.current_dir) {
            for item in rd.flatten() {
                let path = item.path();
                let name = item.file_name().to_string_lossy().into_owned();
                let md = item.metadata().ok();
                #[cfg(windows)]
                if !self.show_hidden {
                    use std::os::windows::fs::MetadataExt;
                    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
                    if md.as_ref().is_some_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0) {
                        continue;
                    }
                }
                let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = md.and_then(|m| m.modified().ok()).map(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    dt.format("%Y-%m-%d %H:%M").to_string()
                });
                entries.push(Entry {
                    path,
                    name,
                    is_dir,
                    size,
                    modified,
                    pc: None,
                });
            }
        }
        sort_entries(&mut entries, self.sort_key, self.sort_asc);
        self.entries = entries;
        self.prune_selection();
    }

    /// 정렬 기준을 바꾼다. 같은 기준을 다시 고르면 오름/내림차순이 바뀐다.
    pub fn set_sort(&mut self, key: SortKey) {
        if self.is_my_pc() {
            if let Some(pc) = pc_column(key) {
                self.toggle_pc_sort(pc);
            }
            return;
        }
        if self.sort_key == key {
            self.sort_asc = !self.sort_asc;
        } else {
            self.sort_key = key;
            self.sort_asc = true;
        }
        self.refresh();
    }

    /// "내 PC"의 열 머리글: 처음에는 오름차순, 같은 열을 다시 누르면 내림차순.
    pub fn toggle_pc_sort(&mut self, key: PcSort) {
        let asc = !matches!(self.pc_sort, Some((k, true)) if k == key);
        self.pc_sort = Some((key, asc));
        sort_pc_entries(&mut self.entries, key, asc);
    }

    /// 지금 이 기준으로 정렬 중이면 오름차순인지를 돌려준다.
    pub fn sort_mark(&self, key: SortKey) -> Option<bool> {
        if self.is_my_pc() {
            let (current, asc) = self.pc_sort?;
            (Some(current) == pc_column(key)).then_some(asc)
        } else {
            (self.sort_key == key).then_some(self.sort_asc)
        }
    }

    /// 폴더로 이동한다. 성공하면 true.
    pub fn go_to(&mut self, dir: &Path) -> bool {
        let from = self.current_dir.clone();
        if !self.visit(dir) {
            return false;
        }
        if from != self.current_dir {
            self.history.back.push(from);
            if self.history.back.len() > HISTORY_LIMIT {
                self.history.back.remove(0);
            }
            self.history.forward.clear();
        }
        true
    }

    /// 이전에 보던 폴더로 간다. 사라진 폴더는 건너뛴다.
    pub fn go_back(&mut self) -> bool {
        while let Some(dir) = self.history.back.pop() {
            let from = self.current_dir.clone();
            if self.visit(&dir) {
                self.history.forward.push(from);
                return true;
            }
        }
        false
    }

    pub fn go_forward(&mut self) -> bool {
        while let Some(dir) = self.history.forward.pop() {
            let from = self.current_dir.clone();
            if self.visit(&dir) {
                self.history.back.push(from);
                return true;
            }
        }
        false
    }

    /// 기록을 남기지 않고 폴더를 연다.
    fn visit(&mut self, dir: &Path) -> bool {
        if is_my_pc(dir) || dir.is_dir() || crate::archive::exists(dir) {
            self.current_dir = dir.to_path_buf();
            self.refresh();
            true
        } else {
            false
        }
    }

    /// 상위 폴더로 이동한다. 성공하면 true.
    pub fn go_up(&mut self) -> bool {
        if self.is_my_pc() {
            return false;
        }
        if let Some(up) = crate::archive::parent(&self.current_dir) {
            return self.go_to(&up);
        }
        match self.current_dir.parent() {
            Some(parent) => {
                let parent = parent.to_path_buf();
                self.go_to(&parent)
            }
            // 드라이브 루트의 위는 내 PC다.
            None => self.go_to(&my_pc()),
        }
    }
}

/// 지금 접근할 수 있는 드라이브 루트 (Windows). 다른 OS에서는 `/` 하나.
#[allow(dead_code)] // Windows에서는 mypc::drives()가 대신하고, 테스트와 다른 OS에서 쓴다
pub fn drive_roots() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec![PathBuf::from("/")];
    }
    ('A'..='Z')
        .map(|c| PathBuf::from(format!("{c}:\\")))
        .filter(|p| p.is_dir())
        .collect()
}

/// "내 PC" 화면의 줄들: 폴더 구역, 장치 및 드라이브 구역, (있으면) 네트워크 위치 구역.
fn my_pc_entries() -> Vec<Entry> {
    let mut out = Vec::new();
    let header = |name: String| Entry {
        path: PathBuf::from(format!("{MY_PC_NAME}header:{name}")),
        name,
        is_dir: false,
        size: 0,
        modified: None,
        pc: Some(PcRow::Header),
    };
    let folders = crate::mypc::known_folders();
    out.push(header(tf!("폴더({})", "Folders ({})", folders.len())));
    for (name, path) in folders {
        out.push(Entry {
            path,
            name,
            is_dir: true,
            size: 0,
            modified: None,
            pc: Some(PcRow::Item { kind: tr("시스템 폴더", "System folder").into(), total: None, free: None, is_drive: false }),
        });
    }
    let drives = crate::mypc::drives();
    let (net, local): (Vec<_>, Vec<_>) = drives.into_iter().partition(|d| d.kind == crate::mypc::DriveKind::Network);
    for (title, group) in [(tr("장치 및 드라이브", "Devices and drives"), local), (tr("네트워크 위치", "Network locations"), net)] {
        if group.is_empty() {
            continue;
        }
        out.push(header(format!("{title}({})", group.len())));
        for d in group {
            out.push(Entry {
                name: d.display_name(),
                path: d.root.clone(),
                is_dir: true,
                size: 0,
                modified: None,
                pc: Some(PcRow::Item { kind: d.kind.text().into(), total: d.total, free: d.free, is_drive: true }),
            });
        }
    }
    out
}

/// 사람이 읽기 좋은 바이트 크기 표시 (예: 1.5 MB).
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.1} {}", size, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel_with_entries() -> Panel {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("qh_panel_sel_test_{}_{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let p = Panel::new(dir);
        assert_eq!(p.entries.len(), 4);
        p
    }

    fn names(p: &Panel) -> Vec<String> {
        p.entries.iter().map(|e| e.name.clone()).collect()
    }

    #[test]
    fn sorting_by_size_and_back_keeps_folders_first() {
        let mut p = panel_with_entries();
        std::fs::write(p.current_dir.join("a.txt"), "aaaaaaaaaa").unwrap(); // 10바이트
        std::fs::write(p.current_dir.join("b.txt"), "b").unwrap(); // 1바이트
        std::fs::create_dir(p.current_dir.join("zdir")).unwrap();
        p.set_sort(SortKey::Size);
        assert_eq!(names(&p)[0], "zdir", "폴더가 먼저");
        assert_eq!(names(&p)[1..3], ["b.txt".to_string(), "c.txt".to_string()].to_vec()[..], "작은 것부터");
        assert_eq!(names(&p).last().unwrap(), "a.txt");
        // 같은 열을 다시 누르면 내림차순.
        p.set_sort(SortKey::Size);
        assert_eq!(names(&p)[0], "zdir", "내림차순에서도 폴더가 먼저");
        assert_eq!(names(&p)[1], "a.txt");
    }

    #[test]
    fn sorting_by_kind_groups_extensions_and_survives_refresh() {
        let mut p = panel_with_entries();
        std::fs::write(p.current_dir.join("a.png"), "x").unwrap();
        p.set_sort(SortKey::Kind);
        let n = names(&p);
        assert_eq!(n[0], "a.png", "확장자 png가 txt보다 앞");
        p.refresh();
        assert_eq!(names(&p)[0], "a.png", "새로고침해도 정렬 유지");
    }

    #[test]
    fn click_select_single_ctrl_toggle() {
        let mut p = panel_with_entries();
        let a = p.entries[0].path.clone();
        let b = p.entries[1].path.clone();

        p.click_select(&a, false, false);
        assert_eq!(p.selection, vec![a.clone()]);

        // Ctrl+클릭으로 b를 추가한다.
        p.click_select(&b, true, false);
        assert_eq!(p.selection, vec![a.clone(), b.clone()]);

        // Ctrl+클릭으로 a를 빼낸다 (토글).
        p.click_select(&a, true, false);
        assert_eq!(p.selection, vec![b.clone()]);

        // 그냥 클릭은 하나만 남긴다.
        p.click_select(&a, false, false);
        assert_eq!(p.selection, vec![a.clone()]);
    }

    #[test]
    fn shift_click_selects_range() {
        let mut p = panel_with_entries();
        let a = p.entries[0].path.clone();
        let c = p.entries[2].path.clone();

        p.click_select(&a, false, false); // 기준점 = a
        p.click_select(&c, false, true); // Shift+클릭: a~c
        assert_eq!(p.selection.len(), 3);
        assert_eq!(p.selection[0], a);
        assert_eq!(p.selection[2], c);

        // 역방향 범위도 된다.
        p.click_select(&c, false, false); // 기준점 = c
        p.click_select(&a, false, true);
        assert_eq!(p.selection.len(), 3);
    }

    #[test]
    fn select_all_and_prune() {
        let mut p = panel_with_entries();
        p.select_all();
        assert_eq!(p.selection.len(), 4);
        // 목록에서 빠진 항목은 선택에서도 빠진다.
        let removed = p.entries[0].path.clone();
        std::fs::remove_file(&removed).unwrap();
        p.refresh();
        assert_eq!(p.selection.len(), 3);
        assert!(!p.selection.contains(&removed));
        p.clear_selection();
        assert!(p.selection.is_empty());
    }

    fn drive_items(p: &Panel) -> Vec<&Entry> {
        p.entries.iter().filter(|e| matches!(e.pc, Some(PcRow::Item { is_drive: true, .. }))).collect()
    }

    #[test]
    fn my_pc_has_sections_with_counts_known_folders_and_the_drives() {
        let p = Panel::new(my_pc());
        assert!(p.is_my_pc());
        let headers: Vec<&str> = p.entries.iter().filter(|e| e.is_header()).map(|e| e.name.as_str()).collect();
        assert!(headers[0].starts_with("폴더("), "{headers:?}");
        let folders = p.entries.iter().skip(1).take_while(|e| !e.is_header()).count();
        assert_eq!(headers[0], format!("폴더({folders})"));
        let drives = drive_items(&p);
        assert!(headers.iter().any(|h| h.starts_with("장치 및 드라이브(")), "{headers:?}");
        let counted: usize = headers
            .iter()
            .skip(1)
            .map(|h| h.rsplit('(').next().unwrap().trim_end_matches(')').parse::<usize>().unwrap())
            .sum();
        assert_eq!(counted, drives.len(), "구역 제목의 개수가 실제 항목 수와 같아야 한다");
        let roots = drive_roots();
        assert!(roots.iter().all(|r| drives.iter().any(|d| &d.path == r)), "모든 드라이브가 보여야 한다");
        assert!(p.entries.iter().filter(|e| !e.is_header()).all(|e| e.is_dir), "항목은 모두 열 수 있다");
    }

    #[test]
    fn my_pc_rows_that_are_headers_cannot_be_selected_or_stopped_on() {
        let mut p = Panel::new(my_pc());
        let first = p.move_cursor(1, false).unwrap();
        assert!(!p.entries[first].is_header(), "아래 화살표는 구역 제목을 건너뛴다");
        p.select_all();
        assert!(p.selection.iter().all(|s| p.entries.iter().any(|e| &e.path == s && !e.is_header())));
        let last = p.move_cursor(isize::MAX / 2, false).unwrap();
        assert!(!p.entries[last].is_header());
        let top = p.move_cursor(isize::MIN / 2, false).unwrap();
        assert!(!p.entries[top].is_header());
    }

    #[test]
    fn going_up_from_a_drive_root_reaches_my_pc_and_stops_there() {
        let root = drive_roots().remove(0);
        let mut p = Panel::new(root);
        assert!(p.go_up());
        assert!(p.is_my_pc());
        assert!(!p.go_up(), "내 PC 위에는 더 없다");
    }

    #[test]
    fn a_drive_can_be_entered_from_my_pc() {
        let mut p = Panel::new(my_pc());
        let root = p.entries.iter().find(|e| !e.is_header()).unwrap().path.clone();
        assert!(p.go_to(&root));
        assert_eq!(p.current_dir, root);
        assert!(!p.is_my_pc());
    }

    fn zip_in_temp(tag: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("rsalldir-panelzip-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let z = d.join("pack.zip");
        crate::archive::make_test_zip(&z, &[("a.txt", b"1"), ("pics/x.png", b"2"), ("pics/y.png", b"3")]);
        (d, z)
    }

    #[test]
    fn a_zip_can_be_entered_listed_and_left_step_by_step() {
        let (d, z) = zip_in_temp("walk");
        let mut p = Panel::new(d.clone());
        assert!(p.go_to(&crate::archive::join(&z, "")));
        assert!(p.is_archive());
        let names: Vec<&str> = p.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["pics", "a.txt"], "폴더가 먼저");
        assert_eq!(p.entries[0].path, crate::archive::join(&z, "pics"));
        assert!(p.go_to(&crate::archive::join(&z, "pics")));
        assert_eq!(p.entries.len(), 2);
        assert!(p.go_up());
        assert_eq!(p.current_dir, crate::archive::join(&z, ""));
        assert!(p.go_up());
        assert_eq!(p.current_dir, d, "압축 파일의 맨 위에서 위로 가면 그 파일이 있던 폴더");
        assert!(!p.is_archive());
    }

    #[test]
    fn going_into_a_missing_zip_folder_fails_and_stays_put() {
        let (d, z) = zip_in_temp("missing");
        let mut p = Panel::new(d.clone());
        assert!(!p.go_to(&crate::archive::join(&z, "ghost")));
        assert_eq!(p.current_dir, d);
    }

    fn names_selected(p: &Panel) -> Vec<String> {
        p.entries.iter().filter(|e| p.selection.contains(&e.path)).map(|e| e.name.clone()).collect()
    }

    fn five_files(tag: &str) -> Panel {
        let d = std::env::temp_dir().join(format!("rsalldir-cursor-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for n in ["a", "b", "c", "d", "e"] {
            fs::write(d.join(n), b"x").unwrap();
        }
        Panel::new(d)
    }

    #[test]
    fn arrow_keys_move_one_selection_and_stop_at_the_ends() {
        let mut p = five_files("arrows");
        assert_eq!(p.move_cursor(1, false), Some(0), "선택이 없을 때 아래는 첫 항목");
        assert_eq!(names_selected(&p), vec!["a"]);
        assert_eq!(p.move_cursor(1, false), Some(1));
        assert_eq!(p.move_cursor(-1, false), Some(0));
        assert_eq!(p.move_cursor(-1, false), Some(0), "맨 위에서 멈춘다");
        p.move_cursor(isize::MAX, false);
        assert_eq!(names_selected(&p), vec!["e"], "End");
        assert_eq!(p.move_cursor(1, false), Some(4), "맨 아래에서 멈춘다");
        p.move_cursor(isize::MIN, false);
        assert_eq!(names_selected(&p), vec!["a"], "Home");
    }

    #[test]
    fn up_with_nothing_selected_starts_from_the_last_item() {
        let mut p = five_files("up_first");
        assert_eq!(p.move_cursor(-1, false), Some(4));
    }

    #[test]
    fn shift_arrows_extend_and_shrink_the_selection_from_the_anchor() {
        let mut p = five_files("shift_arrows");
        p.move_cursor(1, false); // a
        p.move_cursor(1, false); // b
        p.move_cursor(1, true);
        p.move_cursor(1, true);
        assert_eq!(names_selected(&p), vec!["b", "c", "d"]);
        p.move_cursor(-1, true);
        assert_eq!(names_selected(&p), vec!["b", "c"]);
        p.move_cursor(-3, true);
        assert_eq!(names_selected(&p), vec!["a", "b"], "기준점을 넘어가면 반대쪽으로");
    }

    #[test]
    fn a_click_sets_where_the_arrow_keys_continue_from() {
        let mut p = five_files("click_then_arrow");
        let c = p.entries[2].path.clone();
        p.click_select(&c, false, false);
        p.move_cursor(1, false);
        assert_eq!(names_selected(&p), vec!["d"]);
        let b = p.entries[1].path.clone();
        p.click_select(&b, true, false); // Ctrl+클릭
        assert_eq!(p.move_cursor(1, false), Some(2), "Ctrl+클릭한 항목에서 이어간다");
    }

    #[test]
    fn the_cursor_row_is_reported_for_scrolling_and_enter() {
        let mut p = five_files("cursor_row");
        assert!(p.cursor_entry().is_none());
        p.move_cursor(2, false);
        assert_eq!(p.cursor_entry().map(|e| e.name.clone()).as_deref(), Some("b"));
    }
}

#[cfg(all(test, windows))]
mod drive_tests {
    #[test]
    fn the_system_drive_shows_kind_total_and_free_space() {
        let p = super::Panel::new(super::my_pc());
        let system = std::path::PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
        let e = p.entries.iter().find(|e| e.path == system).expect("시스템 드라이브");
        match &e.pc {
            Some(super::PcRow::Item { kind, total, free, .. }) => {
                assert_eq!(kind, "로컬 디스크");
                assert!(total.unwrap() > 0);
                assert!(free.unwrap() <= total.unwrap());
            }
            other => panic!("{other:?}"),
        }
        assert!(e.name.ends_with("(C:)") || e.name.contains(':'), "{}", e.name);
    }

    #[test]
    fn drive_list_includes_the_system_drive() {
        let system = std::env::var("SystemDrive").unwrap() + "\\";
        assert!(super::drive_roots().contains(&std::path::PathBuf::from(system)));
    }

    #[test]
    fn my_pc_columns_sort_inside_each_section_both_ways() {
        use super::{my_pc, Entry, Panel, PcRow, PcSort};
        let row = |name: &str, total: Option<u64>| Entry {
            path: name.into(),
            name: name.into(),
            is_dir: true,
            size: 0,
            modified: None,
            pc: Some(match total {
                Some(0) => PcRow::Header,
                _ => PcRow::Item { kind: "k".into(), total, free: total, is_drive: true },
            }),
        };
        let mut p = Panel::new(my_pc());
        p.entries = vec![row("H1", Some(0)), row("b", Some(1)), row("a", Some(3)), row("H2", Some(0)), row("z", Some(2)), row("c", Some(9))];
        let names = |p: &Panel| p.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>().join(" ");

        p.toggle_pc_sort(PcSort::Name);
        assert_eq!(names(&p), "H1 a b H2 c z");
        p.toggle_pc_sort(PcSort::Name);
        assert_eq!(names(&p), "H1 b a H2 z c", "다시 누르면 역순");
        p.toggle_pc_sort(PcSort::Total);
        assert_eq!(names(&p), "H1 b a H2 z c");
        p.toggle_pc_sort(PcSort::Total);
        assert_eq!(names(&p), "H1 a b H2 c z");
    }

    #[test]
    fn sorting_by_name_keeps_drives_in_letter_order() {
        use super::{my_pc, Entry, Panel, PcRow, PcSort};
        let drive = |name: &str, root: &str| Entry {
            path: root.into(),
            name: name.into(),
            is_dir: true,
            size: 0,
            modified: None,
            pc: Some(PcRow::Item { kind: "k".into(), total: None, free: None, is_drive: true }),
        };
        let mut p = Panel::new(my_pc());
        p.entries = vec![drive("z (E:)", "E:\\"), drive("y (C:)", "C:\\"), drive("a (D:)", "D:\\")];
        let roots = |p: &Panel| p.entries.iter().map(|e| e.path.to_string_lossy()[..1].to_string()).collect::<String>();

        p.toggle_pc_sort(PcSort::Name);
        assert_eq!(roots(&p), "CDE");
        p.toggle_pc_sort(PcSort::Name);
        assert_eq!(roots(&p), "EDC");
    }

    #[test]
    fn back_and_forward_walk_the_visited_folders() {
        use super::Panel;
        use std::fs;
        let root = std::env::temp_dir().join(format!("qh_hist_{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let mut p = Panel::new(a.clone());
        assert!(!p.go_back(), "처음에는 뒤로 갈 곳이 없다");
        assert!(p.go_to(&b));
        assert!(p.go_back());
        assert_eq!(p.current_dir, a);
        assert!(p.go_forward());
        assert_eq!(p.current_dir, b);
        assert!(p.go_back());
        assert!(p.go_to(&root), "새로 이동하면");
        assert!(!p.go_forward(), "앞으로 목록은 비워진다");
    }
}
