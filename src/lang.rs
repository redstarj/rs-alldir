//! 화면 언어: 한국어 / English / 언어 파일. 문구는 쓰는 자리에 두 언어를 나란히 적는다.
//!
//! 언어 파일(`lang/<코드>.txt`)은 영어 문구를 열쇠로 번역을 담는다. 파일에 없거나 자리 표시
//! (`{}`, `{name}`)가 영어와 다른 줄은 영어로 보인다. 파일에서는 글자만 읽는다.

use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};

/// 읽어 들인 언어 파일.
pub struct Pack {
    pub name: String,
    texts: HashMap<String, &'static str>,
}

/// 언어 파일로 받는 가장 큰 크기.
pub const PACK_LIMIT: u64 = 1024 * 1024;

/// 프로그램에 들어 있는 번역. 언어 폴더에 같은 이름의 파일이 있으면 그 파일이 앞선다.
pub const BUNDLED: [(&str, &str); 2] = [("ja", include_str!("../assets/lang/ja.txt")), ("zh", include_str!("../assets/lang/zh.txt"))];

impl Pack {
    #[cfg(test)]
    pub fn has(&self, en: &str) -> bool {
        self.texts.contains_key(en)
    }

    /// 형식: 영어 문구 한 줄, 다음 줄에 `=번역`. `#`는 설명, `@name=`은 언어 이름.
    /// 줄바꿈은 `\n`, 역슬래시는 `\\`로 적는다.
    pub fn parse(text: &str) -> Pack {
        let mut name = String::new();
        let mut texts = HashMap::new();
        let mut source: Option<String> = None;
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some(value) = line.strip_prefix('=') {
                if let Some(en) = source.take() {
                    let value = unescape(value);
                    if !value.is_empty() && value.len() <= 2000 && placeholders(&value) == placeholders(&en) {
                        // 화면 문구는 끝까지 쓰므로 한 번 만들어 두고 돌려준다.
                        texts.insert(en, &*Box::leak(value.into_boxed_str()));
                    }
                }
            } else if let Some(value) = line.strip_prefix("@name=") {
                name = unescape(value).chars().take(40).collect();
            } else if !line.is_empty() && !line.starts_with(['#', '@']) {
                source = Some(unescape(line));
            }
        }
        Pack { name, texts }
    }
}

/// 실행 파일 옆의 언어 파일 폴더.
pub fn app_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("lang"))).unwrap_or_else(|| PathBuf::from("lang"))
}

/// 언어 파일 이름(확장자 앞)으로 쓸 수 있는지. 내장 언어와 틀 파일은 뺀다.
fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 20
        && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && !["ko", "en", "template"].iter().any(|x| code.eq_ignore_ascii_case(x))
}

fn load(dir: &Path, code: &str) -> Option<Pack> {
    if !valid_code(code) {
        return None;
    }
    let file = dir.join(format!("{code}.txt"));
    if let Ok(meta) = std::fs::metadata(&file) {
        if meta.is_file() && meta.len() <= PACK_LIMIT {
            if let Ok(text) = std::fs::read_to_string(&file) {
                return Some(Pack::parse(&text));
            }
        }
    }
    BUNDLED.iter().find(|b| b.0 == code).map(|b| Pack::parse(b.1))
}

/// 고를 수 있는 언어(내장 번역과 폴더의 파일)의 (코드, 이름).
pub fn available(dir: &Path) -> Vec<(String, String)> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let path = e.path();
        let txt = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt"));
        txt.then(|| path.file_stem()?.to_str().map(str::to_string)).flatten()
    });
    let codes: std::collections::BTreeSet<String> = BUNDLED.iter().map(|b| b.0.to_string()).chain(files).collect();
    codes
        .into_iter()
        .filter_map(|code| {
            let pack = load(dir, &code)?;
            let name = if pack.name.is_empty() { code.clone() } else { pack.name };
            Some((code, name))
        })
        .collect()
}

/// 저장한 선택(`ko`, `en`, 언어 파일 코드, 없으면 빈 글)을 적용하고 실제로 쓰게 된 코드를 돌려준다.
pub fn apply(dir: &Path, saved: &str) -> String {
    match saved {
        "ko" => set_english(false),
        "en" => set_english(true),
        // 고른 적이 없으면 Windows 표시 언어를 따른다.
        "" => match system_pack().and_then(|code| load(dir, code).map(|pack| (code, pack))) {
            Some((code, pack)) => {
                set_pack(Some(pack));
                return code.to_string();
            }
            None => set_english(system_is_english()),
        },
        code => match load(dir, code) {
            Some(pack) => {
                set_pack(Some(pack));
                return code.to_string();
            }
            None => set_english(true),
        },
    }
    if english() { "en" } else { "ko" }.to_string()
}

fn unescape(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            },
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// 글 안의 자리 표시 (`{}`, `{name}`, `{:.0}`). `{}`는 순서까지, 이름 있는 것은 종류만 본다.
fn placeholders(text: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut plain, mut named) = (Vec::new(), Vec::new());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        rest = &rest[start + 1..];
        if let Some(after) = rest.strip_prefix('{') {
            rest = after;
            continue;
        }
        let Some(end) = rest.find('}') else {
            plain.push("{");
            break;
        };
        let token = &rest[..end];
        if token.is_empty() || token.starts_with(':') {
            plain.push(token);
        } else {
            named.push(token);
        }
        rest = &rest[end + 1..];
    }
    named.sort_unstable();
    (plain, named)
}

/// 실행 중에 정해진 번역 틀을 채운다 (`format!`은 고정된 글만 받는다).
pub fn fill(template: &str, args: &[&dyn Display], named: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..at + 1];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        let (Some(end), "{") = (rest.find('}'), brace) else {
            out.push_str(brace);
            continue;
        };
        let (key, spec) = rest[..end].split_once(':').unwrap_or((&rest[..end], ""));
        let value = if key.is_empty() { args.next().copied() } else { named.iter().find(|n| n.0 == key).map(|n| n.1) };
        match (value, spec.strip_prefix('.').and_then(|p| p.parse::<usize>().ok())) {
            (Some(v), Some(precision)) => out.push_str(&format!("{v:.precision$}")),
            (Some(v), None) => out.push_str(&v.to_string()),
            (None, _) => {}
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// 지금 화면 언어가 한국어가 아닌지 (언어 파일을 쓸 때도 참).
pub fn english() -> bool {
    store::get().0
}

pub fn set_english(on: bool) {
    store::set((on, None));
}

/// 언어 파일을 쓴다. `None`이면 영어로 남는다.
pub fn set_pack(pack: Option<Pack>) {
    store::set((true, pack.map(|p| &*Box::leak(Box::new(p)))));
}

/// 언어 파일에 있는 번역.
pub fn translated(en: &str) -> Option<&'static str> {
    store::get().1.and_then(|p| p.texts.get(en).copied())
}

/// 지금 언어의 문구.
pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    if english() {
        translated(en).unwrap_or(en)
    } else {
        ko
    }
}

/// `format!`의 두 언어판: `tf!("{}개", "{} items", n)`. 글 안에 이름으로 넣는 값은
/// `;` 뒤에 적는다: `tf!("{n}개", "{n} items"; n)`.
macro_rules! tf {
    ($ko:literal, $en:literal $(, $arg:expr)* $(; $($name:ident),+)? $(,)?) => {
        if let Some(template) = $crate::lang::translated($en) {
            $crate::lang::fill(
                template,
                &[$(&$arg as &dyn ::std::fmt::Display),*],
                &[$($((stringify!($name), &$name as &dyn ::std::fmt::Display)),+)?],
            )
        } else if $crate::lang::english() {
            format!($en $(, $arg)* $($(, $name = $name)+)?)
        } else {
            format!($ko $(, $arg)* $($(, $name = $name)+)?)
        }
    };
}

/// Windows 표시 언어 식별자. 시험에서는 한국어.
fn system_language() -> u16 {
    #[cfg(all(windows, not(test)))]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        unsafe { GetUserDefaultUILanguage() }
    }
    #[cfg(not(all(windows, not(test))))]
    {
        0x0412
    }
}

/// 저장한 선택이 없을 때: Windows 표시 언어가 한국어가 아니면 영어.
pub fn system_is_english() -> bool {
    (system_language() & 0x3ff) != 0x12
}

/// Windows 표시 언어에 맞는 내장 번역.
fn system_pack() -> Option<&'static str> {
    pack_for(system_language())
}

/// 일본어, 그리고 간체를 쓰는 중국어(중국, 싱가포르). 번체 지역은 영어.
fn pack_for(language: u16) -> Option<&'static str> {
    match (language & 0x3ff, language) {
        (0x11, _) => Some("ja"),
        (_, 0x0804 | 0x1004) => Some("zh"),
        _ => None,
    }
}

#[cfg(not(test))]
mod store {
    use super::Pack;
    use std::sync::RwLock;

    static CURRENT: RwLock<(bool, Option<&'static Pack>)> = RwLock::new((false, None));

    pub fn get() -> (bool, Option<&'static Pack>) {
        *CURRENT.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn set(now: (bool, Option<&'static Pack>)) {
        *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = now;
    }
}

/// 테스트는 동시에 돌기 때문에 스레드마다 따로 둔다.
#[cfg(test)]
mod store {
    use super::Pack;
    use std::cell::Cell;

    thread_local!(static CURRENT: Cell<(bool, Option<&'static Pack>)> = const { Cell::new((false, None)) });

    pub fn get() -> (bool, Option<&'static Pack>) {
        CURRENT.with(Cell::get)
    }
    pub fn set(now: (bool, Option<&'static Pack>)) {
        CURRENT.with(|c| c.set(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_follows_the_chosen_language() {
        let n = 3;
        assert_eq!(tr("열기", "Open"), "열기");
        assert_eq!(tf!("{n}개", "{n} items"; n), "3개");
        set_english(true);
        assert_eq!(tr("열기", "Open"), "Open");
        assert_eq!(tf!("{n}개 / {}", "{n} items / {}", 7; n), "3 items / 7");
        set_english(false);
    }

    #[test]
    fn a_language_file_translates_and_falls_back_to_english() {
        let pack = Pack::parse("\u{feff}# 설명\r\n@name=日本語\r\nOpen\r\n=開く\r\n{n} items / {}\r\n={n} 件 / {}\r\nCopy\r\n=\r\nSize: {}\r\n=サイズ\r\nTwo\\nlines\r\n=二\\n行\r\n");
        assert_eq!(pack.name, "日本語");
        set_pack(Some(pack));
        assert!(english(), "번역에 없는 것은 영어");
        assert_eq!(tr("열기", "Open"), "開く");
        assert_eq!(tr("복사", "Copy"), "Copy", "빈 번역");
        assert_eq!(tr("닫기", "Close"), "Close", "없는 문구");
        assert_eq!(tr("두 줄", "Two\nlines"), "二\n行");
        let n = 3;
        assert_eq!(tf!("{n}개 / {}", "{n} items / {}", 7; n), "3 件 / 7");
        assert_eq!(tf!("크기: {}", "Size: {}", 5), "Size: 5", "자리 표시가 빠진 줄은 버린다");
        set_pack(None);
        set_english(false);
        assert_eq!(tr("열기", "Open"), "열기");
    }

    #[test]
    fn japanese_and_simplified_chinese_windows_get_their_translation() {
        assert_eq!(pack_for(0x0411), Some("ja"));
        assert_eq!(pack_for(0x0804), Some("zh"));
        for other in [0x0404, 0x0c04, 0x0409, 0x0412] {
            assert_eq!(pack_for(other), None, "{other:#x}");
        }
    }

    #[test]
    fn filling_keeps_precision_and_order() {
        assert_eq!(fill("{a} {} {:.0}% {{x}} {}", &[&1, &99.6, &"z"], &[("a", &"A")]), "A 1 100% {x} z");
    }
}
