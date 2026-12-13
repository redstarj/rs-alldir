//! 검색어 해석: 공백으로 나눈 낱말이 모두 맞아야 한다.

enum Term {
    /// 이름의 일부 (글자 그대로).
    Part(String),
    /// `*`(아무 글자들), `?`(한 글자)가 든 낱말은 이름 전체와 맞춘다.
    Wild(Vec<char>),
    /// `ext:jpg;png` 확장자 목록.
    Ext(Vec<String>),
}

pub struct Query {
    terms: Vec<Term>,
    /// 와일드카드를 맞출 때 쓰는 소문자 글자. 이름마다 새로 잡지 않고 돌려 쓴다.
    scratch: std::cell::RefCell<Vec<char>>,
}

impl Query {
    pub fn new(query: &str) -> Self {
        let terms = query
            .to_lowercase()
            .split_whitespace()
            .map(|w| {
                if let Some(list) = w.strip_prefix("ext:") {
                    let exts = list.split([';', ',']).map(|e| format!(".{}", e.trim_start_matches('.'))).filter(|e| e.len() > 1);
                    Term::Ext(exts.collect())
                } else if w.contains(['*', '?']) {
                    Term::Wild(w.chars().collect())
                } else {
                    Term::Part(w.to_string())
                }
            })
            .collect();
        Self { terms, scratch: Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// 파일 이름이 모든 낱말에 맞는지 (대소문자 구분 없음).
    /// 색인의 수십만 이름에 글자를 칠 때마다 부르므로 문자열을 새로 만들지 않는다.
    pub fn matches(&self, name: &str) -> bool {
        self.terms.iter().all(|t| match t {
            Term::Part(p) => contains(name, p),
            // `*.pdf`처럼 앞의 `*` 하나뿐이면 끝만 비교하면 된다.
            Term::Wild(p) => match p.split_first() {
                // `*낱말*`은 낱말이 들어 있는지와 같다.
                Some(('*', [middle @ .., '*'])) if !middle.is_empty() && !middle.contains(&'*') && !middle.contains(&'?') => {
                    contains(name, &middle.iter().collect::<String>())
                }
                Some(('*', tail)) if !tail.contains(&'*') && !tail.contains(&'?') => {
                    let mut back = name.chars().rev().flat_map(|c| c.to_lowercase().rev());
                    tail.iter().rev().all(|&c| back.next() == Some(c))
                }
                _ => {
                    let mut chars = self.scratch.borrow_mut();
                    chars.clear();
                    chars.extend(name.chars().flat_map(|c| {
                        // ASCII는 표를 찾지 않고 바로 바꾼다.
                        let ascii = c.is_ascii().then(|| c.to_ascii_lowercase());
                        ascii.into_iter().chain((!c.is_ascii()).then(|| c.to_lowercase()).into_iter().flatten())
                    }));
                    wildcard(p, &chars)
                }
            },
            Term::Ext(list) => list.is_empty() || list.iter().any(|e| ends_with(name, e)),
        })
    }
}

/// 소문자로 바꾼 글자들.
fn lower(text: &str) -> impl Iterator<Item = char> + Clone + '_ {
    text.chars().flat_map(char::to_lowercase)
}

/// `part`(소문자)가 이름에 들어 있는지.
fn contains(name: &str, part: &str) -> bool {
    if part.is_ascii() {
        // UTF-8에서 ASCII 바이트는 다른 글자의 일부가 되지 않는다.
        name.as_bytes().windows(part.len()).any(|w| w.eq_ignore_ascii_case(part.as_bytes()))
    } else if !part.chars().any(|c| c.is_lowercase() || c.is_uppercase()) {
        // 한글처럼 대소문자가 없는 글자는 그대로 찾는다.
        name.contains(part)
    } else {
        name.char_indices().any(|(at, _)| {
            let mut rest = lower(&name[at..]);
            part.chars().all(|c| rest.next() == Some(c))
        })
    }
}

fn ends_with(name: &str, end: &str) -> bool {
    if end.is_ascii() {
        let name = name.as_bytes();
        name.len() >= end.len() && name[name.len() - end.len()..].eq_ignore_ascii_case(end.as_bytes())
    } else {
        let mut back = name.chars().rev().flat_map(|c| c.to_lowercase().rev());
        end.chars().rev().all(|c| back.next() == Some(c))
    }
}

fn wildcard(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((sp, sn)) = star {
            p = sp + 1;
            n = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(q: &str, name: &str) -> bool {
        Query::new(q).matches(name)
    }

    #[test]
    fn plain_text_is_a_case_insensitive_part_of_the_name() {
        assert!(m("증명", "병적증명서.pdf"));
        assert!(m("PDF", "a.pdf"));
        assert!(!m("zip", "a.pdf"));
    }

    #[test]
    fn a_wildcard_word_matches_the_whole_name() {
        assert!(m("*.pdf", "병적증명서.PDF"));
        assert!(!m("*.pdf", "a.pdf.bak"));
        assert!(m("img_??.jpg", "IMG_01.jpg"));
        assert!(!m("img_??.jpg", "img_001.jpg"));
        assert!(m("*증명*", "병적증명서.pdf"));
        assert!(m("*", "아무거나"));
    }

    #[test]
    fn several_words_must_all_match() {
        assert!(m("*.pdf 증명", "병적증명서.pdf"));
        assert!(!m("*.pdf 계약", "병적증명서.pdf"));
        assert!(m("여행 2024", "2024 제주 여행.jpg"));
    }

    #[test]
    fn ext_prefix_picks_one_of_several_extensions() {
        assert!(m("ext:pdf", "a.PDF"));
        assert!(m("ext:jpg;png", "a.png"));
        assert!(m("ext:.jpg,png", "a.jpg"));
        assert!(!m("ext:jpg", "jpg"));
        assert!(!m("ext:jpg", "a.jpeg"));
    }

    #[test]
    fn letters_outside_ascii_ignore_case_too() {
        assert!(m("äpfel", "ÄPFEL.txt"));
        assert!(m("*.ДОК", "отчёт.док"));
        assert!(m("ext:док", "ОТЧЁТ.ДОК"));
        assert!(m("?pfel*", "Äpfel"));
        assert!(m("pdf", "병적증명서.PDF"));
        assert!(!m("서*pdf", "증명서.PDF"), "와일드카드는 이름 전체");
        assert!(m("*명서*", "증명서.PDF") && !m("*명서*", "증명.PDF"));
        assert!(!m("äpfel", "apfel"));
        assert!(!m("abcd", "abc"));
    }
}
