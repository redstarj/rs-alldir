//! 바꿀 수 있는 단축키: 명령 목록, 기본값, 파일 저장 형식.
//! 복사·잘라내기·붙여넣기와 방향키·Enter·Backspace는 고정이다.

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    QuickSearch,
    FindWindow,
    Settings,
    NewTab,
    CloseTab,
    NextTab,
    SelectAll,
    Rename,
    Delete,
}

/// (명령, 저장 이름, 한국어 이름, 영어 이름)
pub const ALL: [(Cmd, &str, &str, &str); 9] = [
    (Cmd::QuickSearch, "quick-search", "빠른 검색", "Quick search"),
    (Cmd::FindWindow, "find-window", "검색 창", "Search window"),
    (Cmd::Settings, "settings", "설정", "Settings"),
    (Cmd::NewTab, "new-tab", "새 탭", "New tab"),
    (Cmd::CloseTab, "close-tab", "탭 닫기", "Close tab"),
    (Cmd::NextTab, "next-tab", "다음 탭", "Next tab"),
    (Cmd::SelectAll, "select-all", "모두 선택", "Select all"),
    (Cmd::Rename, "rename", "이름 변경", "Rename"),
    (Cmd::Delete, "delete", "삭제", "Delete"),
];

fn default_of(cmd: Cmd) -> KeyboardShortcut {
    let ctrl = Modifiers::COMMAND;
    let key = |m, k| KeyboardShortcut::new(m, k);
    match cmd {
        Cmd::QuickSearch => key(ctrl, Key::F),
        Cmd::FindWindow => key(ctrl | Modifiers::SHIFT, Key::F),
        Cmd::Settings => key(ctrl, Key::Comma),
        Cmd::NewTab => key(ctrl, Key::T),
        Cmd::CloseTab => key(ctrl, Key::W),
        Cmd::NextTab => key(ctrl, Key::Tab),
        Cmd::SelectAll => key(ctrl, Key::A),
        Cmd::Rename => key(Modifiers::NONE, Key::F2),
        Cmd::Delete => key(Modifiers::NONE, Key::Delete),
    }
}

/// "Ctrl+Shift+F" 꼴.
pub fn text(s: &KeyboardShortcut) -> String {
    let mut out = String::new();
    if s.modifiers.command || s.modifiers.ctrl {
        out.push_str("Ctrl+");
    }
    if s.modifiers.alt {
        out.push_str("Alt+");
    }
    if s.modifiers.shift {
        out.push_str("Shift+");
    }
    out.push_str(if s.logical_key == Key::Comma { "," } else { s.logical_key.name() });
    out
}

pub fn parse(t: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = t.trim();
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            modifiers |= Modifiers::COMMAND;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            modifiers |= Modifiers::ALT;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            modifiers |= Modifiers::SHIFT;
            rest = r;
        } else {
            break;
        }
    }
    let key = if rest == "," { Key::Comma } else { Key::from_name(rest)? };
    Some(KeyboardShortcut::new(modifiers, key))
}

#[derive(Clone)]
pub struct Keymap(Vec<(Cmd, Option<KeyboardShortcut>)>);

impl Default for Keymap {
    fn default() -> Self {
        Keymap(ALL.iter().map(|&(c, ..)| (c, Some(default_of(c)))).collect())
    }
}

impl Keymap {
    pub fn get(&self, cmd: Cmd) -> Option<KeyboardShortcut> {
        self.0.iter().find(|e| e.0 == cmd).and_then(|e| e.1)
    }

    /// 화면에 보여 줄 글자. 없으면 빈 문자열.
    pub fn label(&self, cmd: Cmd) -> String {
        self.get(cmd).map(|s| text(&s)).unwrap_or_default()
    }

    /// 단축키를 정한다. 같은 키를 쓰던 다른 명령은 비우고 그 명령을 돌려준다.
    pub fn set(&mut self, cmd: Cmd, shortcut: Option<KeyboardShortcut>) -> Option<Cmd> {
        let mut taken = None;
        for e in self.0.iter_mut() {
            if e.0 != cmd && shortcut.is_some() && e.1 == shortcut {
                e.1 = None;
                taken = Some(e.0);
            }
        }
        for e in self.0.iter_mut() {
            if e.0 == cmd {
                e.1 = shortcut;
            }
        }
        taken
    }

    pub fn serialize(&self) -> String {
        ALL.iter().map(|&(c, id, ..)| format!("{id}={}\n", self.label(c))).collect()
    }

    pub fn parse(saved: &str) -> Keymap {
        let mut map = Keymap::default();
        for line in saved.lines() {
            let Some((id, value)) = line.split_once('=') else { continue };
            let Some(&(cmd, ..)) = ALL.iter().find(|a| a.1 == id) else { continue };
            let value = value.trim();
            if value.is_empty() {
                map.set(cmd, None);
            } else if let Some(s) = parse(value) {
                map.set(cmd, Some(s));
            }
        }
        map
    }

    /// 이번 프레임에 눌렸으면 입력에서 빼고 true. 조합키는 정확히 같아야 한다
    /// (Ctrl+F가 Ctrl+Shift+F에 반응하지 않게).
    pub fn take(&self, ctx: &egui::Context, cmd: Cmd) -> bool {
        let Some(s) = self.get(cmd) else { return false };
        ctx.input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|e| {
                !matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
                    if *key == s.logical_key && same(*modifiers, s.modifiers))
            });
            i.events.len() != before
        })
    }
}

fn same(pressed: Modifiers, wanted: Modifiers) -> bool {
    (pressed.command || pressed.ctrl) == (wanted.command || wanted.ctrl)
        && pressed.alt == wanted.alt
        && pressed.shift == wanted.shift
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_round_trip_and_a_reused_key_leaves_the_old_command() {
        let mut map = Keymap::default();
        assert_eq!(map.label(Cmd::QuickSearch), "Ctrl+F");
        assert_eq!(map.label(Cmd::Settings), "Ctrl+,");
        assert_eq!(map.set(Cmd::NewTab, parse("Ctrl+F")), Some(Cmd::QuickSearch));
        assert_eq!(map.label(Cmd::QuickSearch), "");
        let again = Keymap::parse(&map.serialize());
        assert_eq!(again.label(Cmd::NewTab), "Ctrl+F");
        assert_eq!(again.label(Cmd::QuickSearch), "");
        assert_eq!(again.label(Cmd::FindWindow), "Ctrl+Shift+F");
    }
}
