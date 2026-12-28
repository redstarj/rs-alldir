//! 담기 바구니: 여러 폴더·검색 결과에서 고른 경로를 모아 한 번에 처리한다.
//! 왼쪽 사이드바를 만들지 않고, 상태줄 버튼과 팝업으로만 보여 준다.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketItem {
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

impl BasketItem {
    pub fn new(path: PathBuf, size: u64, is_dir: bool) -> Self {
        Self { path, size, is_dir }
    }

    pub fn encode(&self) -> String {
        format!("{}\t{}\t{}", self.path.to_string_lossy(), self.size, u8::from(self.is_dir))
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.rsplitn(3, '\t');
        let is_dir = parts.next()? == "1";
        let size = parts.next()?.parse().ok()?;
        let path = parts.next()?;
        (!path.is_empty()).then(|| Self::new(PathBuf::from(path), size, is_dir))
    }
}

fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// 중복 경로는 한 번만 담는다. 새로 담긴 개수를 돌려준다.
pub fn add_items(items: &mut Vec<BasketItem>, incoming: impl IntoIterator<Item = BasketItem>) -> usize {
    let mut added = 0;
    for item in incoming {
        if items.iter().any(|old| same_path(&old.path, &item.path)) {
            continue;
        }
        items.push(item);
        added += 1;
    }
    added
}

pub fn total_size(items: &[BasketItem]) -> u64 {
    items.iter().filter(|item| !item.is_dir).map(|item| item.size).sum()
}

/// 실행 직전에 사라진 항목을 가른다. 네트워크 경로는 확인이 오래 걸릴 수 있어
/// 호출자가 로컬 경로만 넘기거나, 확인 결과를 그대로 믿을 수 있을 때 쓴다.
pub fn partition_existing(items: &[BasketItem]) -> (Vec<BasketItem>, Vec<BasketItem>) {
    let mut existing = Vec::new();
    let mut missing = Vec::new();
    for item in items {
        if item.path.symlink_metadata().is_ok() {
            existing.push(item.clone());
        } else {
            missing.push(item.clone());
        }
    }
    (existing, missing)
}

pub fn remove_missing(items: &mut Vec<BasketItem>, missing: &[BasketItem]) {
    items.retain(|item| !missing.iter().any(|gone| same_path(&item.path, &gone.path)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_are_added_once_case_insensitively() {
        let mut items = Vec::new();
        let added = add_items(&mut items, [
            BasketItem::new(PathBuf::from(r"C:\Video\A.mp4"), 10, false),
            BasketItem::new(PathBuf::from(r"c:\video\a.MP4"), 10, false),
            BasketItem::new(PathBuf::from(r"D:\B.mp4"), 20, false),
        ]);
        assert_eq!(added, 2);
        assert_eq!(items.len(), 2);
        assert_eq!(total_size(&items), 30);
    }

    #[test]
    fn encode_round_trip_keeps_tabs_in_path() {
        let item = BasketItem::new(PathBuf::from("C:\\a\tb\\c.mp4"), 42, false);
        assert_eq!(BasketItem::decode(&item.encode()), Some(item));
    }

    #[test]
    fn missing_items_are_partitioned_and_removed() {
        let dir = std::env::temp_dir().join(format!("rsalldir-basket-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let here = dir.join("here.txt");
        std::fs::write(&here, b"x").unwrap();
        let mut items = vec![
            BasketItem::new(here, 1, false),
            BasketItem::new(dir.join("gone.txt"), 1, false),
        ];
        let (existing, missing) = partition_existing(&items);
        assert_eq!(existing.len(), 1);
        assert_eq!(missing.len(), 1);
        remove_missing(&mut items, &missing);
        assert_eq!(items.len(), 1);
    }
}
