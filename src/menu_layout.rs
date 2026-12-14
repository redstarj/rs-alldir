//! 우클릭 메뉴의 항목 순서와 표시 여부.

/// 구분선. 여러 번 나올 수 있다.
pub const SEP: &str = "-";

/// 파일·폴더 위 메뉴의 기본 순서.
pub const ITEM: &[&str] = &[
    "open", "open_tab", "open_with", "reveal", SEP, "copy", "cut", "paste", SEP, "copy_path", "shortcut", "zip", SEP,
    "rename", "delete", "select_all", SEP, "properties", "windows",
];

/// 빈 곳 메뉴의 기본 순서.
pub const FOLDER: &[&str] = &[
    "new_folder", "new_text", SEP, "paste", "refresh", "select_all", "sort", SEP, "terminal", "properties", "windows",
];

/// 숨길 수 없는 항목.
pub fn locked(id: &str) -> bool {
    matches!(id, "open" | "copy" | "cut" | "paste" | "rename" | "delete")
}

/// (항목, 보이기) 목록. 순서가 메뉴 순서다.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout(pub Vec<(&'static str, bool)>);

impl Layout {
    pub fn new(defaults: &[&'static str]) -> Self {
        Layout(defaults.iter().map(|&id| (id, true)).collect())
    }

    /// `name`으로 시작하는 줄(`name 항목 0|1`)을 읽는다. 모르는 항목은 버리고,
    /// 빠진 항목(새 버전에서 생긴 것)은 끝에 붙인다.
    pub fn parse(text: &str, name: &str, defaults: &[&'static str]) -> Self {
        let mut list: Vec<(&'static str, bool)> = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if parts.next() != Some(name) {
                continue;
            }
            let Some(&id) = parts.next().and_then(|w| defaults.iter().find(|&&d| d == w)) else { continue };
            if id != SEP && list.iter().any(|(have, _)| *have == id) {
                continue;
            }
            list.push((id, parts.next() != Some("0") || locked(id)));
        }
        if list.is_empty() {
            return Self::new(defaults);
        }
        for &id in defaults {
            if id != SEP && !list.iter().any(|(have, _)| *have == id) {
                list.push((id, true));
            }
        }
        Layout(list)
    }

    pub fn serialize(&self, name: &str) -> String {
        self.0.iter().map(|(id, on)| format!("{name} {id} {}\n", u8::from(*on))).collect()
    }

    /// `at`의 항목을 한 칸 위(`up`)나 아래로. 끝이면 그대로.
    pub fn shift(&mut self, at: usize, up: bool) {
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.filter(|&to| to < self.0.len() && at < self.0.len()) {
            self.0.swap(at, to);
        }
    }

    /// 보이는 항목만.
    pub fn shown(&self) -> Vec<&'static str> {
        self.0.iter().filter(|(_, on)| *on).map(|(id, _)| *id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_order_and_hidden_items_come_back() {
        let mut l = Layout::new(ITEM);
        l.shift(1, true);
        assert_eq!(l.0[0].0, "open_tab");
        l.0[0].1 = false;
        let back = Layout::parse(&l.serialize("item"), "item", ITEM);
        assert_eq!(back, l);
        assert!(!back.shown().contains(&"open_tab"));
        // 다른 메뉴의 줄은 읽지 않는다.
        assert_eq!(Layout::parse(&l.serialize("item"), "folder", FOLDER), Layout::new(FOLDER));
    }

    #[test]
    fn a_broken_or_old_file_still_gives_every_item_and_essentials_stay() {
        let l = Layout::parse("item zip 0\nitem nonsense 1\nitem delete 0\nitem zip 1\n", "item", ITEM);
        assert_eq!(&l.0[..2], &[("zip", false), ("delete", true)]);
        for id in ITEM.iter().filter(|&&d| d != SEP) {
            assert_eq!(l.0.iter().filter(|(have, _)| have == id).count(), 1, "{id}");
        }
    }

    #[test]
    fn moving_past_the_ends_does_nothing() {
        let mut l = Layout::new(FOLDER);
        l.shift(0, true);
        l.shift(FOLDER.len() - 1, false);
        l.shift(99, true);
        assert_eq!(l, Layout::new(FOLDER));
    }
}
