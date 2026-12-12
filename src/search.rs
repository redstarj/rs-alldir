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
        Self { terms }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// 파일 이름이 모든 낱말에 맞는지 (대소문자 구분 없음).
    pub fn matches(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.terms.iter().all(|t| match t {
            Term::Part(p) => name.contains(p.as_str()),
            Term::Wild(p) => wildcard(p, &name),
            Term::Ext(list) => list.is_empty() || list.iter().any(|e| name.ends_with(e.as_str())),
        })
    }
}

fn wildcard(pattern: &[char], name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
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
}
