//! 한 줄 입력. 위치는 IME가 쓰는 UTF-16 단위다. 글자는 IME·WM_CHAR 경로로만 들어온다.
use std::ops::Range;

#[derive(Default)]
pub struct TextInput {
    pub text: String,
    pub cursor: usize,
    pub marked: Option<Range<usize>>,
    /// 처음에 골라 둔 부분. 글자를 치면 통째로 바뀐다.
    pub selection: Option<Range<usize>>,
}

impl TextInput {
    pub fn set(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = self.len();
        self.marked = None;
        self.selection = None;
    }

    /// 전체를 고른 채로 넣는다.
    pub fn set_selected(&mut self, text: impl Into<String>) {
        self.set(text);
        self.selection = (self.cursor > 0).then_some(0..self.cursor);
    }

    /// 확장자를 뺀 이름만 고른다 (탐색기의 이름 변경처럼).
    pub fn set_stem_selected(&mut self, name: impl Into<String>) {
        self.set(name);
        if let Some(dot) = self.text.rfind('.').filter(|&i| i > 0) {
            self.cursor = self.text[..dot].encode_utf16().count();
        }
        self.selection = (self.cursor > 0).then_some(0..self.cursor);
    }

    pub fn clear(&mut self) {
        self.set("");
    }

    pub fn len(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// UTF-16 위치를 글자 경계의 바이트 위치로.
    fn byte_at(&self, units: usize) -> usize {
        let mut seen = 0;
        for (i, c) in self.text.char_indices() {
            if seen >= units {
                return i;
            }
            seen += c.len_utf16();
        }
        self.text.len()
    }

    fn splice(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let selection = self.selection.take();
        let r = range.or_else(|| self.marked.clone()).or(selection).unwrap_or(self.cursor..self.cursor);
        let start = self.byte_at(r.start);
        let end = self.byte_at(r.end).max(start);
        let new: String = new.chars().filter(|c| !c.is_control()).collect();
        let from = self.text[..start].encode_utf16().count();
        self.text.replace_range(start..end, &new);
        let to = from + new.encode_utf16().count();
        self.cursor = to;
        from..to
    }

    /// 확정된 글자.
    pub fn replace(&mut self, range: Option<Range<usize>>, new: &str) {
        self.splice(range, new);
        self.marked = None;
    }

    /// 조합 중인 글자. 다음 호출이 이 자리를 덮어쓴다.
    pub fn mark(&mut self, range: Option<Range<usize>>, new: &str) {
        let at = self.splice(range, new);
        self.marked = (!at.is_empty()).then_some(at);
    }

    fn previous(&self) -> usize {
        let before = &self.text[..self.byte_at(self.cursor)];
        self.cursor - before.chars().next_back().map_or(0, char::len_utf16)
    }

    fn next(&self) -> usize {
        let after = &self.text[self.byte_at(self.cursor)..];
        self.cursor + after.chars().next().map_or(0, char::len_utf16)
    }

    pub fn backspace(&mut self) {
        if self.selection.is_some() {
            return self.replace(None, "");
        }
        let r = self.previous()..self.cursor;
        self.replace(Some(r), "");
    }

    pub fn delete(&mut self) {
        if self.selection.is_some() {
            return self.replace(None, "");
        }
        let r = self.cursor..self.next();
        self.replace(Some(r), "");
    }

    pub fn left(&mut self) {
        self.cursor = self.selection.take().map_or_else(|| self.previous(), |s| s.start);
    }

    pub fn right(&mut self) {
        self.cursor = self.selection.take().map_or_else(|| self.next(), |s| s.end);
    }

    pub fn home(&mut self) {
        self.selection = None;
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.selection = None;
        self.cursor = self.len();
    }

    /// 표시용: (앞, 고른 부분, 뒤). 고른 것이 없으면 커서를 앞 조각 끝에 넣는다.
    pub fn parts(&self) -> (String, String, String) {
        match &self.selection {
            Some(s) => {
                let (a, b) = (self.byte_at(s.start), self.byte_at(s.end));
                (self.text[..a].into(), self.text[a..b].into(), self.text[b..].into())
            }
            None => {
                let at = self.byte_at(self.cursor);
                (format!("{}▏", &self.text[..at]), String::new(), self.text[at..].into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hangul_composition_does_not_pile_up() {
        let mut t = TextInput::default();
        for step in ["ㅎ", "하", "한"] {
            t.mark(None, step);
        }
        t.replace(None, "한");
        t.mark(None, "ㄱ");
        t.mark(None, "그");
        t.replace(None, "글");
        assert_eq!(t.text, "한글");
    }

    #[test]
    fn typing_replaces_what_was_preselected() {
        let mut t = TextInput::default();
        t.set_stem_selected("old.txt");
        t.replace(None, "n");
        t.replace(None, "ew");
        assert_eq!(t.text, "new.txt");
        t.set_selected("새 폴더");
        t.mark(None, "ㄱ");
        t.replace(None, "글");
        assert_eq!(t.text, "글");
    }

    #[test]
    fn edits_happen_at_the_cursor() {
        let mut t = TextInput::default();
        t.set_stem_selected("사진.png");
        t.right();
        t.backspace();
        t.replace(None, "진관");
        assert_eq!(t.text, "사진관.png");
        t.home();
        t.delete();
        assert_eq!(t.text, "진관.png");
        t.end();
        t.left();
        t.right();
        t.replace(None, "x\r\n");
        assert_eq!(t.text, "진관.pngx");
    }
}
