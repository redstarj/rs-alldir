//! 바꿀 수 있는 단축키: 액션 목록, 기본값, `"Ctrl+Shift+F"` 꼴 파싱, 사용자 덮어쓰기.
//!
//! 0.17 `keymap.rs`를 egui 의존 없이 옮겼다. gpui 키 이벤트에서는
//! `keymap.action_for(mods.control, mods.alt, mods.shift, &ks.key)`처럼 부른다.
//! 방향키·Enter·Backspace·Tab(패널 전환) 같은 탐색 키는 여기서 다루지 않는다.

/// 단축키로 실행할 수 있는 액션. 저장 이름(`id`)은 설정 파일에 그대로 적힌다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    QuickSearch,
    FindWindow,
    Settings,
    NewTab,
    CloseTab,
    NextTab,
    SelectAll,
    Rename,
    BatchRename,
    Delete,
    DeletePermanent,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    Refresh,
    NewFolder,
    Preview,
    PathInput,
    CopyOther,
    MoveOther,
    Edit,
    /// 0.21.35: 숨은 고정 키·탐색 키를 표로 옮기고 새 기능을 더했다.
    NewFolderAlt,
    PrevTab,
    ReopenTab,
    Back,
    Forward,
    Up,
    Properties,
    Filter,
    SelectPattern,
    InvertSelection,
    SelectNone,
    Panels1,
    Panels2,
    Panels3,
    Panels4,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    CommandPalette,
    BasketAdd,
    BasketOpen,
}

/// (액션, 저장 이름, 기본 단축키). 이름표 문구는 `lang`의 `key.<저장 이름>` 키를 쓴다.
/// 기본 단축키가 빈 글이면 처음에는 키가 없다(설정에서 정할 수 있다).
pub const ALL: &[(Action, &str, &str)] = &[
    (Action::QuickSearch, "quick_search", "Ctrl+F"),
    (Action::FindWindow, "find_window", "Ctrl+Shift+F"),
    (Action::Settings, "settings", "Ctrl+,"),
    (Action::NewTab, "new_tab", "Ctrl+T"),
    (Action::CloseTab, "close_tab", "Ctrl+W"),
    (Action::NextTab, "next_tab", "Ctrl+Tab"),
    (Action::SelectAll, "select_all", "Ctrl+A"),
    (Action::Rename, "rename", "F2"),
    (Action::BatchRename, "batch_rename", "Ctrl+F2"),
    (Action::Delete, "delete", "Delete"),
    (Action::DeletePermanent, "delete_permanent", "Shift+Delete"),
    (Action::Undo, "undo", "Ctrl+Z"),
    (Action::Redo, "redo", "Ctrl+Y"),
    (Action::Copy, "copy", "Ctrl+C"),
    (Action::Cut, "cut", "Ctrl+X"),
    (Action::Paste, "paste", "Ctrl+V"),
    (Action::Refresh, "refresh", "F5"),
    (Action::NewFolder, "new_folder", "Ctrl+Shift+N"),
    (Action::Preview, "preview", "Ctrl+P"),
    (Action::PathInput, "path_input", "Ctrl+L"),
    (Action::CopyOther, "copy_other", "Ctrl+F5"),
    (Action::MoveOther, "move_other", "Ctrl+F6"),
    (Action::Edit, "edit", "F4"),
    (Action::NewFolderAlt, "new_folder_alt", "Ctrl+N"),
    (Action::PrevTab, "prev_tab", "Ctrl+Shift+Tab"),
    (Action::ReopenTab, "reopen_tab", "Ctrl+Shift+T"),
    (Action::Back, "back", "Alt+Left"),
    (Action::Forward, "forward", "Alt+Right"),
    (Action::Up, "up", "Alt+Up"),
    (Action::Properties, "properties", "Alt+Enter"),
    (Action::Filter, "filter", "Ctrl+E"),
    (Action::SelectPattern, "select_pattern", "Ctrl+M"),
    (Action::InvertSelection, "invert_selection", "Ctrl+I"),
    (Action::SelectNone, "select_none", ""),
    (Action::Panels1, "panels_1", "Ctrl+1"),
    (Action::Panels2, "panels_2", "Ctrl+2"),
    (Action::Panels3, "panels_3", "Ctrl+3"),
    (Action::Panels4, "panels_4", "Ctrl+4"),
    (Action::ZoomIn, "zoom_in", "Ctrl+="),
    (Action::ZoomOut, "zoom_out", "Ctrl+-"),
    (Action::ZoomReset, "zoom_reset", "Ctrl+0"),
    (Action::CommandPalette, "command_palette", "Ctrl+K"),
    (Action::BasketAdd, "basket_add", "Ctrl+B"),
    (Action::BasketOpen, "basket_open", "Ctrl+Shift+B"),
];

impl Action {
    pub fn id(self) -> &'static str {
        ALL.iter().find(|(a, ..)| *a == self).map(|(_, id, _)| *id).unwrap_or("")
    }

    pub fn from_id(id: &str) -> Option<Action> {
        // 0.17 저장 이름(하이픈)도 받아 준다.
        let id = id.trim().replace('-', "_");
        ALL.iter().find(|(_, name, _)| *name == id).map(|(a, ..)| *a)
    }

    /// 기본 단축키. 표에 빈 글이면 None(처음부터 키가 없는 액션).
    pub fn default_shortcut(self) -> Option<Shortcut> {
        let text = ALL.iter().find(|(a, ..)| *a == self).map(|(.., s)| *s).unwrap_or("");
        if text.is_empty() {
            return None;
        }
        Some(Shortcut::parse(text).expect("기본 단축키 표가 잘못됐다"))
    }
}

/// 조합키 + 키 하나. `key`는 정규화된 이름이다(대문자 한 글자, `F2`, `Delete`, `,`, …).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Shortcut {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: &str) -> Option<Shortcut> {
        Some(Shortcut { ctrl, alt, shift, key: normalize_key(key)? })
    }

    /// `"Ctrl+Shift+F"`, `"f2"`, `"Shift+Del"` 꼴. 조합키 순서는 상관없고 대소문자를 가리지 않는다.
    pub fn parse(text: &str) -> Option<Shortcut> {
        let mut parts: Vec<&str> = text.trim().split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
        let key = parts.pop()?;
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" | "meta" | "super" | "win" => ctrl = true,
                "alt" | "option" => alt = true,
                "shift" => shift = true,
                _ => return None,
            }
        }
        Shortcut::new(ctrl, alt, shift, key)
    }

    /// 화면·설정 파일에 적는 꼴: `Ctrl+Alt+Shift+키`.
    pub fn text(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        out.push_str(&self.key);
        out
    }

    /// 눌린 키와 정확히 같은지. `Ctrl+F`는 `Ctrl+Shift+F`에 반응하지 않는다.
    pub fn matches(&self, ctrl: bool, alt: bool, shift: bool, key: &str) -> bool {
        self.ctrl == ctrl && self.alt == alt && self.shift == shift && normalize_key(key).as_deref() == Some(&self.key)
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text())
    }
}

/// gpui·egui·설정 파일이 제각각 적는 키 이름을 하나로 맞춘다. 모르는 이름은 `None`.
pub fn normalize_key(key: &str) -> Option<String> {
    let key = key.trim();
    if key.chars().count() == 1 {
        let c = key.chars().next().unwrap();
        return Some(if c.is_ascii_alphabetic() { c.to_ascii_uppercase().to_string() } else { c.to_string() });
    }
    let lower = key.to_ascii_lowercase();
    // F1..F24
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    let name = match lower.as_str() {
        "del" | "delete" => "Delete",
        "esc" | "escape" => "Escape",
        "return" | "enter" => "Enter",
        "space" | "spacebar" => "Space",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" | "page_up" => "PageUp",
        "pagedown" | "pgdn" | "page_down" => "PageDown",
        "arrowup" | "up" => "Up",
        "arrowdown" | "down" => "Down",
        "arrowleft" | "left" => "Left",
        "arrowright" | "right" => "Right",
        "comma" => ",",
        "period" | "dot" => ".",
        "minus" => "-",
        "equal" | "equals" => "=",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "quote" | "apostrophe" => "'",
        "bracketleft" | "leftbracket" => "[",
        "bracketright" | "rightbracket" => "]",
        "grave" | "backquote" => "`",
        _ => return None,
    };
    Some(name.to_string())
}

#[derive(Clone, Debug)]
pub struct Keymap {
    bindings: Vec<(Action, Option<Shortcut>)>,
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap { bindings: ALL.iter().map(|(a, ..)| (*a, a.default_shortcut())).collect() }
    }
}

impl Keymap {
    /// 기본값 위에 사용자 설정(액션 id, 단축키 표기)을 덮는다.
    /// 빈 표기는 "단축키 없음". 잘못된 줄은 건너뛰고 그 사유를 모아 돌려준다.
    pub fn from_overrides<'a>(overrides: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Keymap, Vec<String>) {
        let mut map = Keymap::default();
        let errors = map.apply_overrides(overrides);
        (map, errors)
    }

    /// 설정 파일(`settings.shortcuts`의 `(이름, 표기)` 쌍)에서 바로 만든다.
    pub fn from_pairs(pairs: &[(String, String)]) -> (Keymap, Vec<String>) {
        Keymap::from_overrides(pairs.iter().map(|(id, text)| (id.as_str(), text.as_str())))
    }

    pub fn apply_overrides<'a>(&mut self, overrides: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<String> {
        let mut errors = Vec::new();
        for (id, text) in overrides {
            let Some(action) = Action::from_id(id) else {
                errors.push(tf!("모르는 액션: {id}"; id));
                continue;
            };
            let text = text.trim();
            if text.is_empty() {
                self.set(action, None);
            } else if let Some(shortcut) = Shortcut::parse(text) {
                self.set(action, Some(shortcut));
            } else {
                errors.push(tf!("단축키를 읽을 수 없습니다: {id}={text}"; id, text));
            }
        }
        errors
    }

    pub fn get(&self, action: Action) -> Option<&Shortcut> {
        self.bindings.iter().find(|(a, _)| *a == action).and_then(|(_, s)| s.as_ref())
    }

    /// 화면에 보여 줄 글자. 없으면 빈 문자열.
    pub fn label(&self, action: Action) -> String {
        self.get(action).map(Shortcut::text).unwrap_or_default()
    }

    /// 단축키를 정한다. 같은 키를 쓰던 다른 액션은 비우고 그 액션을 돌려준다.
    pub fn set(&mut self, action: Action, shortcut: Option<Shortcut>) -> Option<Action> {
        let mut taken = None;
        for (other, bound) in self.bindings.iter_mut() {
            if *other != action && shortcut.is_some() && *bound == shortcut {
                *bound = None;
                taken = Some(*other);
            }
        }
        if let Some((_, bound)) = self.bindings.iter_mut().find(|(other, _)| *other == action) {
            *bound = shortcut;
        }
        taken
    }

    #[cfg(test)]
    pub fn reset(&mut self, action: Action) {
        self.set(action, action.default_shortcut());
    }

    /// 눌린 키에 맞는 액션. 조합키는 정확히 같아야 한다.
    pub fn action_for(&self, ctrl: bool, alt: bool, shift: bool, key: &str) -> Option<Action> {
        let found = self
            .bindings
            .iter()
            .find(|(_, s)| s.as_ref().is_some_and(|s| s.matches(ctrl, alt, shift, key)))
            .map(|(a, _)| *a);
        if found.is_some() {
            return found;
        }
        // 새로 고침은 윈도우처럼 F5가 기본이고, 옛 Ctrl+R도 함께 받는다
        // (사용자가 새로 고침 키를 직접 바꿨으면 그 키만 쓴다).
        if ctrl && !alt && !shift && normalize_key(key).as_deref() == Some("R")
            && self.get(Action::Refresh) == Action::Refresh.default_shortcut().as_ref()
        {
            return Some(Action::Refresh);
        }
        None
    }

    /// 기본값과 다른 것만 `(액션 id, 표기)`로. 설정 파일에 그대로 저장한다.
    pub fn overrides(&self) -> Vec<(String, String)> {
        self.bindings
            .iter()
            .filter(|(a, s)| *s != a.default_shortcut())
            .map(|(a, s)| (a.id().to_string(), s.as_ref().map(Shortcut::text).unwrap_or_default()))
            .collect()
    }

    /// `id=Ctrl+Shift+F` 한 줄씩인 글. `parse_text`와 짝이다. (시험에서만 쓴다.
    /// 설정 저장은 [`Keymap::overrides`] 쌍을 그대로 쓴다.)
    #[cfg(test)]
    pub fn to_text(&self) -> String {
        self.overrides().iter().map(|(id, text)| format!("{id}={text}\n")).collect()
    }

    #[cfg(test)]
    pub fn parse_text(text: &str) -> (Keymap, Vec<String>) {
        let pairs: Vec<(&str, &str)> = text.lines().filter_map(|line| line.trim().split_once('=')).collect();
        Keymap::from_overrides(pairs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f5_refreshes_and_ctrl_f5_f6_transfer() {
        let map = Keymap::default();
        assert_eq!(map.action_for(false, false, false, "F5"), Some(Action::Refresh));
        assert_eq!(map.action_for(true, false, false, "R"), Some(Action::Refresh));
        assert_eq!(map.action_for(false, false, false, "F6"), None);
        assert_eq!(map.action_for(true, false, false, "F5"), Some(Action::CopyOther));
        assert_eq!(map.action_for(true, false, false, "F6"), Some(Action::MoveOther));
    }

    #[test]
    fn parse_and_display_round_trip() {
        assert_eq!(Shortcut::parse("Ctrl+Shift+F").unwrap().text(), "Ctrl+Shift+F");
        assert_eq!(Shortcut::parse("shift+ctrl+f").unwrap().text(), "Ctrl+Shift+F");
        assert_eq!(Shortcut::parse("f2").unwrap().text(), "F2");
        assert_eq!(Shortcut::parse("Ctrl+,").unwrap().text(), "Ctrl+,");
        assert_eq!(Shortcut::parse("Shift+Del").unwrap().text(), "Shift+Delete");
        assert!(Shortcut::parse("Ctrl+없는키").is_none());
        assert!(Shortcut::parse("").is_none());
        assert!(Shortcut::parse("Ctrl+").is_none());
    }

    #[test]
    fn matching_is_exact() {
        let map = Keymap::default();
        assert_eq!(map.action_for(true, false, false, "f"), Some(Action::QuickSearch));
        assert_eq!(map.action_for(true, false, true, "F"), Some(Action::FindWindow));
        assert_eq!(map.action_for(false, false, false, "F2"), Some(Action::Rename));
        assert_eq!(map.action_for(true, false, false, ","), Some(Action::Settings));
        assert_eq!(map.action_for(true, true, false, "f"), None);
    }

    #[test]
    fn overrides_steal_clear_and_round_trip() {
        let (mut map, errors) = Keymap::from_overrides([("new-tab", "Ctrl+F"), ("rename", ""), ("모름", "Ctrl+Q"), ("copy", "이상함")]);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(map.label(Action::NewTab), "Ctrl+F");
        assert_eq!(map.label(Action::QuickSearch), "", "뺏긴 쪽은 비운다");
        assert_eq!(map.label(Action::Rename), "");
        let (again, errors) = Keymap::parse_text(&map.to_text());
        assert!(errors.is_empty());
        assert_eq!(again.label(Action::NewTab), "Ctrl+F");
        assert_eq!(again.label(Action::QuickSearch), "");
        map.reset(Action::Rename);
        assert_eq!(map.label(Action::Rename), "F2");
    }

    #[test]
    fn every_default_parses_and_no_two_share_a_key() {
        let mut seen = std::collections::HashSet::new();
        for (action, id, text) in ALL {
            if text.is_empty() {
                assert!(action.default_shortcut().is_none(), "{id}");
                continue;
            }
            let shortcut = action.default_shortcut().unwrap_or_else(|| panic!("{id}"));
            assert!(seen.insert(shortcut.text()), "{id}: {text} 가 겹친다");
        }
    }

    #[test]
    fn moved_fixed_keys_keep_their_old_meaning() {
        let map = Keymap::default();
        assert_eq!(map.action_for(true, false, false, "n"), Some(Action::NewFolderAlt));
        assert_eq!(map.action_for(true, false, true, "tab"), Some(Action::PrevTab));
        assert_eq!(map.action_for(true, false, false, "tab"), Some(Action::NextTab));
        assert_eq!(map.action_for(true, false, true, "t"), Some(Action::ReopenTab));
        assert_eq!(map.action_for(false, true, false, "left"), Some(Action::Back));
        assert_eq!(map.action_for(false, true, false, "enter"), Some(Action::Properties));
        assert_eq!(map.action_for(true, false, false, "3"), Some(Action::Panels3));
        assert_eq!(map.action_for(true, false, false, "equal"), Some(Action::ZoomIn));
        assert_eq!(map.action_for(true, false, false, "minus"), Some(Action::ZoomOut));
        assert_eq!(map.action_for(true, false, false, "0"), Some(Action::ZoomReset));
        assert_eq!(map.label(Action::SelectNone), "");
        assert!(map.overrides().is_empty(), "기본값은 설정 파일에 적지 않는다");
    }
}
