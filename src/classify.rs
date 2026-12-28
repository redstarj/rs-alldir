//! 분류 묶음의 순수 로직: 라벨·태그와 저장 검색.
//!
//! 태그는 파일 자체나 NTFS 부가 데이터에 쓰지 않고 앱 설정에 **경로 기준**으로
//! 저장한다. 앱 안에서 이름 변경·이동한 것은 기록 경로를 함께 옮기지만,
//! 복사본이나 앱 밖에서 옮긴 파일에는 따라가지 않는다.
//! 기록을 조용히 지우지 않으므로, 원래 경로에 파일이 다시 생기면 태그도 다시 보인다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

pub const MAX_TAG_RECORDS: usize = 20_000;
pub const MAX_SAVED_SEARCHES: usize = 100;
pub const LABEL_NAMES: [&str; 7] = ["없음", "빨강", "주황", "노랑", "초록", "파랑", "보라"];
pub const LABEL_COLORS: [u32; 7] = [0x000000, 0xe74c3c, 0xf39c12, 0xf1c40f, 0x2ecc71, 0x3498db, 0x9b59b6];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagRecord {
    pub path: PathBuf,
    /// 0 없음, 1~6 LABEL_NAMES.
    pub label: u8,
    pub tags: Vec<String>,
}

impl TagRecord {
    pub fn is_empty(&self) -> bool {
        self.label == 0 && self.tags.is_empty()
    }
    pub fn encode(&self) -> String {
        format!("{}\t{}\t{}", self.label.min(6), self.tags.join(","), self.path.to_string_lossy())
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '\t');
        let label = parts.next()?.parse::<u8>().ok()?.min(6);
        let tags = parse_tags(parts.next()?);
        let path = parts.next()?;
        (!path.is_empty()).then(|| Self { path: PathBuf::from(path), label, tags })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedSearch {
    pub name: String,
    pub query: String,
    pub all: bool,
    pub kinds: u8,
    pub content: bool,
}

impl SavedSearch {
    pub fn encode(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            u8::from(self.all),
            self.kinds,
            u8::from(self.content),
            clean_field(&self.name),
            clean_field(&self.query)
        )
    }
    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.splitn(5, '\t');
        let all = parts.next()? == "1";
        let kinds = parts.next()?.parse().ok()?;
        let content = parts.next()? == "1";
        let name = parts.next()?.trim().to_string();
        let query = parts.next().unwrap_or_default().trim().to_string();
        (!name.is_empty()).then_some(Self { name, query, all, kinds, content })
    }
}

fn clean_field(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

/// 쉼표·세미콜론으로 나눈 태그를 다듬는다. 중복은 대소문자 무시로 한 번만 둔다.
pub fn parse_tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split([',', ';']) {
        let tag = raw.trim().trim_start_matches('#').replace(['\t', '\r', '\n'], " ");
        let tag = tag.trim().chars().take(40).collect::<String>();
        if !tag.is_empty() && !out.iter().any(|old| old.eq_ignore_ascii_case(&tag)) {
            out.push(tag);
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}

pub fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn store() -> &'static RwLock<HashMap<String, TagRecord>> {
    static STORE: OnceLock<RwLock<HashMap<String, TagRecord>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// 설정에서 읽은 기록을 검색·목록 읽기가 함께 쓰는 표에 올린다.
pub fn set_records(records: &[TagRecord]) {
    let mut map = store().write().unwrap_or_else(|e| e.into_inner());
    map.clear();
    for record in records.iter().take(MAX_TAG_RECORDS) {
        if !record.is_empty() {
            map.insert(path_key(&record.path), record.clone());
        }
    }
}

pub fn lookup(path: &Path) -> Option<TagRecord> {
    let map = store().read().unwrap_or_else(|e| e.into_inner());
    // 태그를 하나도 안 쓰는 사용자는 큰 폴더를 읽을 때마다 경로 문자열을 만들 필요가 없다.
    if map.is_empty() {
        return None;
    }
    map.get(&path_key(path)).cloned()
}

/// 목록 표시에 필요한 라벨과 태그 글만 가져온다. 기록 전체(경로·태그 목록)를 복사하지 않는다.
pub fn lookup_summary(path: &Path) -> Option<(u8, String)> {
    let map = store().read().unwrap_or_else(|e| e.into_inner());
    if map.is_empty() {
        return None;
    }
    map.get(&path_key(path)).map(|record| (record.label, record.tags.join(", ")))
}

pub fn records_snapshot() -> Vec<TagRecord> {
    store().read().unwrap_or_else(|e| e.into_inner()).values().cloned().collect()
}

/// 선택 경로들에 라벨·태그를 적용한 새 기록 목록. 빈 기록은 목록에서 뺀다.
pub fn apply(records: &mut Vec<TagRecord>, paths: &[PathBuf], label: u8, tags: Vec<String>) -> usize {
    let mut changed = 0;
    for path in paths {
        let key = path_key(path);
        records.retain(|record| path_key(&record.path) != key);
        if label != 0 || !tags.is_empty() {
            if records.len() >= MAX_TAG_RECORDS {
                break;
            }
            records.push(TagRecord { path: path.clone(), label: label.min(6), tags: tags.clone() });
        }
        changed += 1;
    }
    records.sort_by_cached_key(|record| path_key(&record.path));
    set_records(records);
    changed
}

/// 앱 안에서 이름 변경·이동한 경로의 기록을 새 경로로 옮긴다.
/// 폴더를 옮기면 그 아래 기록도 함께 옮긴다. 새 자리에 이미 기록이 있으면
/// 옮겨 온 기록이 이긴다(파일이 그 자리를 차지했으므로).
pub fn remap(records: &mut Vec<TagRecord>, pairs: &[(PathBuf, PathBuf)]) -> usize {
    if pairs.is_empty() || records.is_empty() {
        return 0;
    }
    let mut changed = 0;
    let mut kept: Vec<TagRecord> = Vec::new();
    let mut moved: Vec<TagRecord> = Vec::new();
    for record in records.drain(..) {
        let key = path_key(&record.path);
        let mut best: Option<(usize, PathBuf)> = None;
        for (from, to) in pairs {
            let from_key = path_key(from);
            let suffix = if key == from_key {
                Some(String::new())
            } else {
                key.strip_prefix(&format!("{from_key}\\")).map(|rest| format!("\\{rest}"))
            };
            if let Some(suffix) = suffix {
                if best.as_ref().is_none_or(|(len, _)| from_key.len() > *len) {
                    best = Some((from_key.len(), PathBuf::from(format!("{}{}", to.to_string_lossy(), suffix))));
                }
            }
        }
        match best {
            Some((_, path)) => {
                changed += 1;
                moved.push(TagRecord { path, ..record });
            }
            None => kept.push(record),
        }
    }
    if changed == 0 {
        *records = kept;
        return 0;
    }
    let moved_keys: std::collections::HashSet<String> = moved.iter().map(|r| path_key(&r.path)).collect();
    kept.retain(|r| !moved_keys.contains(&path_key(&r.path)));
    kept.extend(moved);
    kept.sort_by_cached_key(|record| path_key(&record.path));
    *records = kept;
    set_records(records);
    changed
}

pub fn label_id(text: &str) -> Option<u8> {
    let text = text.trim().to_lowercase();
    LABEL_NAMES.iter().position(|name| name.to_lowercase() == text).map(|i| i as u8).or_else(|| {
        match text.as_str() {
            "red" => Some(1),
            "orange" => Some(2),
            "yellow" => Some(3),
            "green" => Some(4),
            "blue" => Some(5),
            "purple" | "violet" => Some(6),
            "none" => Some(0),
            _ => text.parse::<u8>().ok().filter(|n| *n <= 6),
        }
    })
}

pub fn record_matches(record: Option<&TagRecord>, tag: &str) -> bool {
    let Some(record) = record else { return false };
    record.tags.iter().any(|old| old.eq_ignore_ascii_case(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_records_round_trip() {
        assert_eq!(parse_tags(" 작업, 중요;작업, #보관 "), ["작업", "중요", "보관"]);
        let record = TagRecord { path: PathBuf::from(r"C:\a b\회의.mp4"), label: 1, tags: vec!["작업".into(), "중요".into()] };
        assert_eq!(TagRecord::decode(&record.encode()), Some(record));
        let saved = SavedSearch { name: "작업 영상".into(), query: "tag:작업 ext:mp4".into(), all: true, kinds: 8, content: false };
        assert_eq!(SavedSearch::decode(&saved.encode()), Some(saved));
    }

    #[test]
    fn applying_empty_record_removes_it_but_keeps_others() {
        let mut records = vec![TagRecord { path: PathBuf::from(r"C:\a.txt"), label: 1, tags: vec!["작업".into()] }];
        apply(&mut records, &[PathBuf::from(r"c:\A.TXT")], 0, Vec::new());
        assert!(records.is_empty());
        apply(&mut records, &[PathBuf::from(r"C:\b.txt")], 5, vec!["보관".into()]);
        assert_eq!(lookup(Path::new(r"c:\b.txt")).unwrap().label, 5);
        set_records(&[]);
    }

    #[test]
    fn remap_moves_folder_records_and_descendants() {
        let mut records = vec![
            TagRecord { path: PathBuf::from(r"C:\old"), label: 1, tags: vec!["작업".into()] },
            TagRecord { path: PathBuf::from(r"C:\old\sub\a.txt"), label: 5, tags: vec![] },
            TagRecord { path: PathBuf::from(r"C:\other\a.txt"), label: 2, tags: vec![] },
        ];
        let changed = remap(&mut records, &[(PathBuf::from(r"c:\OLD"), PathBuf::from(r"D:\new"))]);
        assert_eq!(changed, 2);
        assert!(lookup(Path::new(r"d:\new")).is_some());
        assert!(lookup(Path::new(r"D:\new\sub\a.txt")).is_some());
        assert!(lookup(Path::new(r"C:\other\a.txt")).is_some());
        set_records(&[]);
    }
}
