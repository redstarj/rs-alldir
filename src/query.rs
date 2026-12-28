//! 검색어 해석.
//!
//! 문법 (Everything과 비슷하게):
//! - 공백으로 나눈 낱말은 모두 맞아야 한다(AND). 낱말은 이름의 일부와
//!   대소문자 구분 없이 맞춘다. `*`(아무 글자들), `?`(한 글자)가 든 낱말은
//!   이름 전체와 맞춘다.
//! - `a | b` 또는 `a|b`: 둘 중 하나만 맞아도 된다(OR). AND가 OR보다 먼저 묶인다.
//! - `!낱말`, `!(그룹)`: 맞지 않아야 한다(NOT).
//! - `(a b) | c`: 괄호로 묶는다.
//! - `ext:jpg;png`: 확장자 중 하나.
//! - `size:>10mb`, `size:<=1gb`, `size:1mb..100mb`: 크기. 단위는
//!   b·kb·mb·gb·tb(1024씩), 단위가 없으면 바이트, `1.5gb`처럼 소수도 된다.
//!   비교 기호가 없으면 정확히 그 크기, 범위는 양쪽 끝을 포함한다.
//! - `date:>2026-01-01`, `date:2026-01-01..2026-01-31`, `date:today`,
//!   `date:yesterday`, `date:last7d`: 수정한 날짜(이 PC 시간대 기준). `modified:`·`dm:`도 같다.
//! - `tag:작업`, `label:빨강`/`label:red`: 앱 설정에 경로 기준으로 저장한 라벨·태그.
//!   날짜는 그 하루 전체를 뜻하므로 `>2026-01-01`은 1월 2일부터,
//!   `<=2026-01-01`은 1월 1일까지다. `date:2026`, `date:2026-01`처럼
//!   해·달만 적으면 그 기간 전체다.
//!
//! 크기·날짜처럼 이름만으로 알 수 없는 조건(메타 조건)이 든 검색어는
//! [`Query::matches_meta`]로 평가한다. [`Query::matches`]는 메타 조건을
//! "아직 모름"으로 두고 이름만으로 확실히 아닌 것만 걸러내므로,
//! 메타데이터를 읽기 전 단계의 거름망으로 쓸 수 있다.
//! 잘못 적은 메타 조건(`size:abc`, `date:2026-13-01`)은 낱말 그대로 찾는다.

enum Term {
    /// 이름의 일부 (글자 그대로). 비어 있으면 무엇에나 맞는다(`*`).
    Part(String),
    /// 이름의 끝 (글자 그대로). `*.pdf`처럼 앞의 `*` 하나뿐인 낱말.
    Suffix(String),
    /// `*`(아무 글자들), `?`(한 글자)가 든 낱말은 이름 전체와 맞춘다.
    Wild(Vec<char>),
    /// `ext:jpg;png` 확장자 목록.
    Ext(Vec<String>),
    /// 크기 범위. `lo` 이상, `hi` 미만(없는 쪽은 제한 없음).
    Size { lo: Option<u64>, hi: Option<u64> },
    /// 수정 시각 범위(유닉스 초). `lo` 이상, `hi` 미만.
    Date { lo: Option<i64>, hi: Option<i64> },
    /// `tag:작업` 텍스트 태그.
    Tag(String),
    /// `label:빨강` 색상 라벨 번호.
    Label(u8),
}

enum Expr {
    Term(Term),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

pub struct Query {
    root: Option<Expr>,
    has_meta: bool,
    has_classify: bool,
    /// 와일드카드를 맞출 때 쓰는 소문자 글자. 이름마다 새로 잡지 않고 돌려 쓴다.
    scratch: std::cell::RefCell<Vec<char>>,
}

impl Query {
    pub fn new(query: &str) -> Self {
        let lower = query.to_lowercase();
        let mut parser = Parser { text: &lower, pos: 0, has_meta: false, has_classify: false };
        let root = parser.parse_or(0);
        Self { root, has_meta: parser.has_meta, has_classify: parser.has_classify, scratch: Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// 크기·날짜 조건이 들어 있는지. 있으면 [`Query::matches_meta`]로 평가해야 한다.
    pub fn has_meta(&self) -> bool {
        self.has_meta
    }

    /// 라벨·태그 조건이 들어 있는지. 있으면 경로까지 넣어 평가해야 한다.
    pub fn has_classify(&self) -> bool {
        self.has_classify
    }

    /// 파일 이름만으로 평가한다 (대소문자 구분 없음).
    /// 메타 조건은 "아직 모름"으로 두므로, 이름만으로 확실히 아닌 경우에만
    /// 거짓이다. 메타 조건이 없는 검색어에서는 정확한 답이다.
    /// 색인의 수십만 이름에 글자를 칠 때마다 부르므로 문자열을 새로 만들지 않는다.
    pub fn matches(&self, name: &str) -> bool {
        self.eval(name, None) != Some(false)
    }

    /// 이름과 크기(바이트)·수정 시각(유닉스 초)까지 넣어 정확히 평가한다.
    pub fn matches_meta(&self, name: &str, size: u64, secs: u64) -> bool {
        self.eval(name, Some((size, secs))) == Some(true)
    }

    /// 이름·크기·수정 시각·경로까지 넣어 정확히 평가한다.
    pub fn matches_path(&self, name: &str, size: u64, secs: u64, path: &std::path::Path) -> bool {
        self.eval_path(name, Some((size, secs)), Some(path)) == Some(true)
    }

    /// 라벨·태그 조건만 모름으로 두고 이름·크기·날짜로 확실히 아닌 것을 거른다.
    /// 색인 전체의 경로를 만들기 전에 쓰는 거름망이다.
    pub fn could_match_without_classify(&self, name: &str, size: u64, secs: u64) -> bool {
        // 기록이 없는 파일로 먼저 평가한다. tag:작업처럼 기록이 있어야만 맞는
        // 조건은 여기서 걸러져, 색인 전체의 경로를 만들지 않는다. 기록이 있는
        // 파일은 호출 쪽이 태그 기록 목록에서 따로 합친다.
        self.eval_absent_classify(name, Some((size, secs))) != Some(false)
    }

    /// 문서 내용 검색에서 내용 낱말로 읽지 않을 분류 조건을 뺀 검색어.
    /// 분류 조건은 후보 경로를 거르는 데 따로 쓴다.
    pub fn content_terms(query: &str) -> Vec<String> {
        query
            .to_lowercase()
            .split_whitespace()
            .filter(|word| {
                let word = word.trim_start_matches('!');
                !word.starts_with("tag:") && !word.starts_with("label:")
            })
            .map(String::from)
            .collect()
    }

    /// 메타 조건을 모르면 `None`(모름)이 섞여 나올 수 있는 세 값 평가.
    /// AND는 하나라도 거짓이면 거짓, OR는 하나라도 참이면 참이라
    /// 모르는 조건이 있어도 이름만으로 결론이 나는 경우가 있다.
    fn eval(&self, name: &str, meta: Option<(u64, u64)>) -> Option<bool> {
        self.eval_path(name, meta, None)
    }

    fn eval_path(&self, name: &str, meta: Option<(u64, u64)>, path: Option<&std::path::Path>) -> Option<bool> {
        match &self.root {
            None => Some(true),
            Some(root) => self.eval_expr(root, name, meta, path, false),
        }
    }

    fn eval_absent_classify(&self, name: &str, meta: Option<(u64, u64)>) -> Option<bool> {
        match &self.root {
            None => Some(true),
            Some(root) => self.eval_expr(root, name, meta, None, true),
        }
    }

    fn eval_expr(
        &self,
        expr: &Expr,
        name: &str,
        meta: Option<(u64, u64)>,
        path: Option<&std::path::Path>,
        absent_classify: bool,
    ) -> Option<bool> {
        match expr {
            Expr::Term(term) => self.eval_term(term, name, meta, path, absent_classify),
            Expr::Not(inner) => self.eval_expr(inner, name, meta, path, absent_classify).map(|b| !b),
            Expr::And(list) => {
                let mut unknown = false;
                for inner in list {
                    match self.eval_expr(inner, name, meta, path, absent_classify) {
                        Some(false) => return Some(false),
                        None => unknown = true,
                        Some(true) => {}
                    }
                }
                if unknown { None } else { Some(true) }
            }
            Expr::Or(list) => {
                let mut unknown = false;
                for inner in list {
                    match self.eval_expr(inner, name, meta, path, absent_classify) {
                        Some(true) => return Some(true),
                        None => unknown = true,
                        Some(false) => {}
                    }
                }
                if unknown { None } else { Some(false) }
            }
        }
    }

    fn eval_term(
        &self,
        term: &Term,
        name: &str,
        meta: Option<(u64, u64)>,
        path: Option<&std::path::Path>,
        absent_classify: bool,
    ) -> Option<bool> {
        Some(match term {
            Term::Part(p) => contains(name, p),
            Term::Suffix(s) => ends_with(name, s),
            Term::Wild(p) => {
                let mut chars = self.scratch.borrow_mut();
                chars.clear();
                chars.extend(name.chars().flat_map(|c| {
                    // ASCII는 표를 찾지 않고 바로 바꾼다.
                    let ascii = c.is_ascii().then(|| c.to_ascii_lowercase());
                    ascii.into_iter().chain((!c.is_ascii()).then(|| c.to_lowercase()).into_iter().flatten())
                }));
                wildcard(p, &chars)
            }
            Term::Ext(list) => list.is_empty() || list.iter().any(|e| ends_with(name, e)),
            Term::Size { lo, hi } => {
                let (size, _) = meta?;
                return Some(lo.map_or(true, |lo| size >= lo) && hi.map_or(true, |hi| size < hi));
            }
            Term::Date { lo, hi } => {
                let (_, secs) = meta?;
                let secs = secs.min(i64::MAX as u64) as i64;
                return Some(lo.map_or(true, |lo| secs >= lo) && hi.map_or(true, |hi| secs < hi));
            }
            Term::Tag(tag) => {
                if absent_classify {
                    return Some(false);
                }
                let path = path?;
                return Some(crate::classify::record_matches(crate::classify::lookup(path).as_ref(), tag));
            }
            Term::Label(label) => {
                if absent_classify {
                    return Some(*label == 0);
                }
                let path = path?;
                return Some(crate::classify::lookup(path).map_or(0, |record| record.label) == *label);
            }
        })
    }
}

/// 소문자로 바꾼 검색어를 읽는 해석기. 낱말은 원문 조각을 그대로 쓴다.
struct Parser<'a> {
    text: &'a str,
    pos: usize,
    has_meta: bool,
    has_classify: bool,
}

/// 괄호와 `!`가 겹칠 수 있는 깊이. 넘으면 그 글자는 버린다.
const MAX_DEPTH: usize = 64;

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.bump();
        }
    }

    /// `a | b | c`. 빈 가지는 버린다(`a |`는 `a`와 같다).
    fn parse_or(&mut self, depth: usize) -> Option<Expr> {
        let mut branches = Vec::new();
        loop {
            if let Some(expr) = self.parse_and(depth) {
                branches.push(expr);
            }
            self.skip_ws();
            if self.peek() == Some('|') {
                self.bump();
            } else {
                break;
            }
        }
        match branches.len() {
            0 => None,
            1 => branches.pop(),
            _ => Some(Expr::Or(branches)),
        }
    }

    /// 공백으로 이어진 조건들(AND). `|`나 `)` 앞에서는 멈춘다.
    fn parse_and(&mut self, depth: usize) -> Option<Expr> {
        let mut factors = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None | Some('|') | Some(')') => break,
                _ => {}
            }
            if let Some(expr) = self.parse_factor(depth) {
                factors.push(expr);
            }
        }
        match factors.len() {
            0 => None,
            1 => factors.pop(),
            _ => Some(Expr::And(factors)),
        }
    }

    fn parse_factor(&mut self, depth: usize) -> Option<Expr> {
        self.skip_ws();
        if depth > MAX_DEPTH {
            self.bump();
            return None;
        }
        match self.peek()? {
            '!' => {
                self.bump();
                self.parse_factor(depth + 1).map(|inner| Expr::Not(Box::new(inner)))
            }
            '(' => {
                self.bump();
                let inner = self.parse_or(depth + 1);
                self.skip_ws();
                if self.peek() == Some(')') {
                    self.bump();
                }
                inner
            }
            '|' | ')' => None,
            _ => Some(Expr::Term(self.parse_word())),
        }
    }

    /// 공백·`|`·괄호·`!` 앞까지가 한 낱말이다.
    fn parse_word(&mut self) -> Term {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if !c.is_whitespace() && !"|()!".contains(c)) {
            self.bump();
        }
        let word = &self.text[start..self.pos];
        if let Some(list) = word.strip_prefix("ext:") {
            let exts = list.split([';', ',']).map(|e| format!(".{}", e.trim_start_matches('.'))).filter(|e| e.len() > 1);
            Term::Ext(exts.collect())
        } else if let Some(rest) = word.strip_prefix("size:") {
            match parse_size(rest) {
                Some(term) => {
                    self.has_meta = true;
                    term
                }
                None => Term::Part(word.to_string()),
            }
        } else if let Some(rest) = ["date:", "modified:", "dm:"].iter().find_map(|p| word.strip_prefix(p)) {
            match parse_date(rest) {
                Some(term) => {
                    self.has_meta = true;
                    term
                }
                None => Term::Part(word.to_string()),
            }
        } else if let Some(tag) = word.strip_prefix("tag:") {
            if tag.is_empty() {
                Term::Part(word.to_string())
            } else {
                self.has_classify = true;
                self.has_meta = true;
                Term::Tag(tag.trim_start_matches('#').to_string())
            }
        } else if let Some(label) = word.strip_prefix("label:") {
            match crate::classify::label_id(label) {
                Some(label) => {
                    self.has_classify = true;
                    self.has_meta = true;
                    Term::Label(label)
                }
                None => Term::Part(word.to_string()),
            }
        } else if word.contains(['*', '?']) {
            wild_term(word)
        } else {
            Term::Part(word.to_string())
        }
    }
}

/// 와일드카드 낱말을 평가가 싼 모양으로 바꾼다.
fn wild_term(word: &str) -> Term {
    let chars: Vec<char> = word.chars().collect();
    // `*낱말*`은 낱말이 들어 있는지와 같고, `**`는 무엇에나 맞는다.
    if chars.len() >= 2 && chars[0] == '*' && chars[chars.len() - 1] == '*' {
        let middle = &chars[1..chars.len() - 1];
        if !middle.contains(&'*') && !middle.contains(&'?') {
            return Term::Part(middle.iter().collect());
        }
    }
    // `*.pdf`처럼 앞의 `*` 하나뿐이면 끝만 비교하면 된다.
    if chars[0] == '*' && !chars[1..].contains(&'*') && !chars[1..].contains(&'?') {
        return Term::Suffix(chars[1..].iter().collect());
    }
    Term::Wild(chars)
}

/// 비교 기호를 떼어낸다. 없으면 `None`.
fn split_cmp(rest: &str) -> (Option<&'static str>, &str) {
    for cmp in [">=", "<=", "==", ">", "<", "="] {
        if let Some(tail) = rest.strip_prefix(cmp) {
            return (Some(cmp), tail);
        }
    }
    (None, rest)
}

/// `size:` 뒤를 크기 범위로. 잘못 적었으면 `None`(낱말 그대로 찾는다).
fn parse_size(rest: &str) -> Option<Term> {
    let (cmp, rest) = split_cmp(rest);
    if let Some((a, b)) = rest.split_once("..") {
        if cmp.is_some() || (a.is_empty() && b.is_empty()) {
            return None;
        }
        let lo = if a.is_empty() { None } else { Some(size_value(a)?) };
        let hi = if b.is_empty() { None } else { Some(size_value(b)?) };
        // 거꾸로 적은 범위는 바로잡는다. 양쪽 끝을 포함한다.
        let (lo, hi) = match (lo, hi) {
            (Some(a), Some(b)) if a > b => (Some(b), Some(a)),
            pair => pair,
        };
        return Some(Term::Size { lo: lo.map(|v| v.ceil() as u64), hi: hi.map(|v| (v.floor() as u64).saturating_add(1)) });
    }
    let value = size_value(rest)?;
    let (lo, hi) = match cmp {
        Some(">") => (Some((value.floor() as u64).saturating_add(1)), None),
        Some(">=") => (Some(value.ceil() as u64), None),
        Some("<") => (None, Some(value.ceil() as u64)),
        Some("<=") => (None, Some((value.floor() as u64).saturating_add(1))),
        // 비교 기호가 없으면 정확히 그 크기. 바이트로 딱 떨어지지 않으면 맞는 것이 없다.
        _ if value.fract() == 0.0 => (Some(value as u64), Some((value as u64).saturating_add(1))),
        _ => (Some(1), Some(0)),
    };
    Some(Term::Size { lo, hi })
}

/// `10mb`, `1.5gb`, `1024` 같은 크기 값(바이트).
fn size_value(text: &str) -> Option<f64> {
    let split = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    if number.is_empty() || number == "." {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let unit: f64 = match unit {
        "" | "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "p" | "pb" | "pib" => 1024.0 * 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((value * unit).min(u64::MAX as f64))
}

/// `date:` 뒤를 수정 시각 범위로. 잘못 적었으면 `None`(낱말 그대로 찾는다).
fn parse_date(rest: &str) -> Option<Term> {
    if let Some(days) = rest.strip_prefix("last").and_then(|v| v.strip_suffix('d')).and_then(|v| v.parse::<i64>().ok()) {
        if (1..=3650).contains(&days) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            return Some(Term::Date { lo: Some(now - days * 86_400), hi: None });
        }
        return None;
    }
    let (cmp, rest) = split_cmp(rest);
    if let Some((a, b)) = rest.split_once("..") {
        if cmp.is_some() || (a.is_empty() && b.is_empty()) {
            return None;
        }
        let first = if a.is_empty() { None } else { Some(date_period(a)?) };
        let second = if b.is_empty() { None } else { Some(date_period(b)?) };
        // 거꾸로 적은 범위는 바로잡는다. 양쪽 기간을 모두 포함한다.
        let (lo, hi) = match (first, second) {
            (Some(a), Some(b)) => (Some(a.0.min(b.0)), Some(a.1.max(b.1))),
            (Some(a), None) => (Some(a.0), None),
            (None, Some(b)) => (None, Some(b.1)),
            (None, None) => unreachable!(),
        };
        return Some(Term::Date { lo, hi });
    }
    let (start, end) = date_period(rest)?;
    let (lo, hi) = match cmp {
        // 날짜는 기간 전체를 뜻한다. `>2026-01-01`은 그날이 지난 뒤부터다.
        Some(">") => (Some(end), None),
        Some(">=") => (Some(start), None),
        Some("<") => (None, Some(start)),
        Some("<=") => (None, Some(end)),
        _ => (Some(start), Some(end)),
    };
    Some(Term::Date { lo, hi })
}

/// `today`, `2026`, `2026-01`, `2026-01-01`이 가리키는 기간 `[시작, 끝)`(유닉스 초).
/// 경계는 이 PC 시간대의 자정이다.
fn date_period(text: &str) -> Option<(i64, i64)> {
    let day = match text {
        "today" | "yesterday" | "tomorrow" => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            let today = (now + crate::format::utc_offset(now.max(0) as u64)).div_euclid(86_400);
            today + match text {
                "yesterday" => -1,
                "tomorrow" => 1,
                _ => 0,
            }
        }
        _ => {
            let parts: Vec<&str> = text.split(['-', '/']).collect();
            let digits = |p: &str, max: usize| !p.is_empty() && p.len() <= max && p.bytes().all(|b| b.is_ascii_digit());
            if parts.len() > 3 || parts[0].len() != 4 || !digits(parts[0], 4) || !parts[1..].iter().all(|p| digits(p, 2)) {
                return None;
            }
            let number = |p: &str| p.parse::<i64>().ok();
            let year = number(parts[0])?;
            let month = if parts.len() > 1 { number(parts[1])? } else { 1 };
            let day = if parts.len() > 2 { number(parts[2])? } else { 1 };
            if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
                return None;
            }
            let first = days_from_civil(year, month, day);
            let next = match parts.len() {
                1 => days_from_civil(year + 1, 1, 1),
                2 if month == 12 => days_from_civil(year + 1, 1, 1),
                2 => days_from_civil(year, month + 1, 1),
                _ => first + 1,
            };
            return Some((day_start(first), day_start(next)));
        }
    };
    Some((day_start(day), day_start(day + 1)))
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// 1970-01-01부터 며칠째인지 (Howard Hinnant의 days_from_civil).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 그날 자정(이 PC 시간대)의 유닉스 초.
fn day_start(days: i64) -> i64 {
    let guess = days * 86_400;
    let offset = crate::format::utc_offset(guess.max(0) as u64);
    let start = guess - offset;
    // 서머타임 경계에서는 자정 쪽 시간대로 한 번 더 맞춘다.
    let offset = crate::format::utc_offset(start.max(0) as u64);
    guess - offset
}

/// 소문자로 바꾼 글자들.
fn lower(text: &str) -> impl Iterator<Item = char> + Clone + '_ {
    text.chars().flat_map(char::to_lowercase)
}

/// `part`(소문자)가 이름에 들어 있는지.
fn contains(name: &str, part: &str) -> bool {
    if part.is_empty() {
        true
    } else if part.is_ascii() {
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

    fn mm(q: &str, name: &str, size: u64, secs: u64) -> bool {
        Query::new(q).matches_meta(name, size, secs)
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

    #[test]
    fn or_matches_either_side_with_or_without_spaces() {
        assert!(m("jpg|png", "a.png"));
        assert!(m("jpg | png", "a.jpg"));
        assert!(m("jpg| png", "a.png") && m("jpg |png", "a.jpg"));
        assert!(!m("jpg|png", "a.gif"));
        assert!(m("ext:jpg|ext:png", "a.png"));
        // AND가 OR보다 먼저 묶인다: (여행 2024) | 계약
        assert!(m("여행 2024|계약", "계약서.pdf"));
        assert!(m("여행 2024|계약", "2024 제주 여행.jpg"));
        assert!(!m("여행 2024|계약", "제주 여행.jpg"));
    }

    #[test]
    fn not_excludes_a_word_or_a_group() {
        assert!(m("보고서 !tmp", "보고서.pdf"));
        assert!(!m("보고서 !tmp", "보고서 tmp.pdf"));
        assert!(!m("!*.tmp", "a.tmp") && m("!*.tmp", "a.pdf"));
        assert!(!m("보고서 !(tmp|bak)", "보고서.bak"));
        assert!(m("보고서 !(tmp|bak)", "보고서.pdf"));
        assert!(!m("!ext:tmp", "a.tmp"));
        assert!(m("!!보고서", "보고서.pdf"));
    }

    #[test]
    fn parentheses_group_conditions() {
        assert!(m("(jpg|png) 여행", "제주 여행.png"));
        assert!(!m("(jpg|png) 여행", "제주 여행.gif"));
        assert!(m("(여행 계약)|회의", "회의록.txt"));
        assert!(m("(여행 계약)|회의", "여행 계약서.txt"));
        assert!(!m("(여행 계약)|회의", "여행 일정.txt"));
        assert!(m("((a|b) c)|d", "d.txt") && m("((a|b) c)|d", "ac.txt"));
    }

    #[test]
    fn unfinished_syntax_does_not_break_the_search() {
        assert!(Query::new("").is_empty() && Query::new("  ").is_empty());
        assert!(Query::new("|").is_empty() && Query::new("()").is_empty() && Query::new("!").is_empty());
        assert!(m("보고서 |", "보고서.pdf") && !m("보고서 |", "계약.pdf"));
        assert!(m("| 보고서", "보고서.pdf"));
        assert!(m("(보고서", "보고서.pdf"), "닫히지 않은 괄호는 끝까지 묶는다");
        assert!(m("보고서)", "보고서.pdf"));
        assert!(m("보고서 !", "보고서.pdf"));
    }

    #[test]
    fn size_conditions_compare_bytes() {
        const MB: u64 = 1024 * 1024;
        assert!(mm("size:>10mb", "a.bin", 10 * MB + 1, 0));
        assert!(!mm("size:>10mb", "a.bin", 10 * MB, 0));
        assert!(mm("size:<=1gb", "a.bin", 1024 * MB, 0));
        assert!(!mm("size:<=1gb", "a.bin", 1024 * MB + 1, 0));
        assert!(mm("size:>=10mb", "a.bin", 10 * MB, 0));
        assert!(mm("size:<10mb", "a.bin", 10 * MB - 1, 0) && !mm("size:<10mb", "a.bin", 10 * MB, 0));
        assert!(mm("size:1mb..100mb", "a.bin", MB, 0) && mm("size:1mb..100mb", "a.bin", 100 * MB, 0));
        assert!(!mm("size:1mb..100mb", "a.bin", MB - 1, 0) && !mm("size:1mb..100mb", "a.bin", 100 * MB + 1, 0));
        assert!(mm("size:100mb..1mb", "a.bin", 50 * MB, 0), "거꾸로 적은 범위도 된다");
        assert!(mm("size:>1.5kb", "a.bin", 1537, 0) && !mm("size:>1.5kb", "a.bin", 1536, 0));
        assert!(mm("size:1024", "a.bin", 1024, 0) && !mm("size:1024", "a.bin", 1025, 0));
        assert!(mm("보고서 size:>10mb", "보고서.pdf", 20 * MB, 0));
        assert!(!mm("보고서 size:>10mb", "보고서.pdf", MB, 0));
        assert!(mm("계약|size:>10mb", "계약.pdf", 1, 0));
        assert!(mm("계약|size:>10mb", "보고서.pdf", 20 * MB, 0));
        assert!(!mm("계약|size:>10mb", "보고서.pdf", 1, 0));
        assert!(mm("!size:>10mb", "a.bin", 1, 0) && !mm("!size:>10mb", "a.bin", 20 * MB, 0));
    }

    #[test]
    fn date_conditions_use_whole_days() {
        // 그날 자정(이 PC 시간대) 기준이라 어느 시간대에서도 같은 결과다.
        let jan1 = day_start(days_from_civil(2026, 1, 1)) as u64;
        let noon = jan1 + 12 * 3600;
        let jan2 = jan1 + 86_400;
        assert!(mm("date:2026-01-01", "a.txt", 0, noon));
        assert!(!mm("date:2026-01-01", "a.txt", 0, jan2));
        assert!(!mm("date:>2026-01-01", "a.txt", 0, noon), ">날짜는 그날이 지난 뒤부터");
        assert!(mm("date:>2026-01-01", "a.txt", 0, jan2));
        assert!(mm("date:>=2026-01-01", "a.txt", 0, jan1));
        assert!(!mm("date:<2026-01-01", "a.txt", 0, jan1));
        assert!(mm("date:<=2026-01-01", "a.txt", 0, noon) && !mm("date:<=2026-01-01", "a.txt", 0, jan2));
        assert!(mm("date:2026-01-01..2026-01-31", "a.txt", 0, noon));
        assert!(!mm("date:2026-01-01..2026-01-31", "a.txt", 0, jan1 - 1));
        assert!(mm("modified:2026-01", "a.txt", 0, noon) && mm("dm:2026", "a.txt", 0, noon));
        assert!(!mm("date:2025", "a.txt", 0, noon));
        let (today, _) = date_period("today").unwrap();
        assert!(mm("date:today", "a.txt", 0, today as u64 + 1));
        assert!(mm("date:yesterday", "a.txt", 0, today as u64 - 1));
        assert!(!mm("date:yesterday", "a.txt", 0, today as u64 + 1));
    }

    #[test]
    fn meta_conditions_are_unknown_to_name_only_matching() {
        let q = Query::new("보고서 size:>10mb");
        assert!(q.has_meta());
        assert!(q.matches("보고서.pdf"), "이름이 맞으면 메타데이터를 읽기 전에는 통과");
        assert!(!q.matches("계약.pdf"), "이름만으로 확실히 아니면 거른다");
        assert!(Query::new("!size:>10mb").matches("아무거나"), "NOT 뒤의 메타 조건은 모름");
        assert!(!Query::new("보고서").has_meta());
        assert!(!Query::new("ext:jpg|png").has_meta());
    }

    #[test]
    fn tag_and_label_conditions_use_path_records() {
        let path = std::path::PathBuf::from(r"C:\작업\회의.mp4");
        crate::classify::set_records(&[crate::classify::TagRecord { path: path.clone(), label: 1, tags: vec!["작업".into()] }]);
        assert!(Query::new("tag:작업").matches_path("회의.mp4", 0, 0, &path));
        assert!(Query::new("label:빨강 ext:mp4").matches_path("회의.mp4", 0, 0, &path));
        assert!(Query::new("tag:보관|label:red").matches_path("회의.mp4", 0, 0, &path));
        assert!(!Query::new("!tag:작업").matches_path("회의.mp4", 0, 0, &path));
        assert!(Query::new("tag:작업").matches("회의.mp4"), "경로 전에는 모름으로 통과");
        assert!(!Query::new("tag:작업").could_match_without_classify("회의.mp4", 0, 0), "기록 없는 파일은 태그 조건을 못 넘는다");
        assert!(Query::new("회의|tag:작업").could_match_without_classify("회의.mp4", 0, 0));
        assert!(Query::new("!tag:작업").could_match_without_classify("회의.mp4", 0, 0));
        assert!(Query::new("label:none").could_match_without_classify("회의.mp4", 0, 0));
        crate::classify::set_records(&[]);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(mm("date:last7d", "a.txt", 0, now));
        assert!(!mm("date:last7d", "a.txt", 0, now - 8 * 86_400));
    }

    #[test]
    fn mistyped_meta_conditions_are_searched_as_words() {
        assert!(!Query::new("size:abc").has_meta());
        assert!(m("size:abc", "size:abc 메모.txt"));
        assert!(!Query::new("date:2026-13-01").has_meta());
        assert!(m("date:2026-13-01", "date:2026-13-01.txt"));
        assert!(!m("date:2026-02-30", "a.txt"));
    }
}
