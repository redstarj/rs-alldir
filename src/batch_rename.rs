//! 여러 파일의 이름을 한 번에 바꾸기: 찾기/바꾸기, 접두/접미, 번호 붙이기,
//! 미리보기 계획([`plan`])과 실행([`apply`]). 덮어쓰지 않는다.
//!
//! 0.17 `batch_rename.rs`의 패턴 방식(`{name}`, `{n}`)을 유지하면서
//! 접두/접미·번호 위치를 따로 뒀다. 적용 순서:
//! 원래 이름(확장자 제외) → 찾기/바꾸기 → 접두+이름+접미 → 패턴 → 번호.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// 번호를 어디에 붙일지.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberAt {
    #[default]
    Suffix,
    /// 번호를 앞에 붙인다. 규칙 엔진은 지원하지만 화면에서 아직 고를 수 없다.
    #[allow(dead_code)]
    Prefix,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// `{name}`/`{이름}`, `{n}`/`{번호}`를 쓸 수 있다. 기본은 `{name}`(그대로).
    pub pattern: String,
    /// 이름에서 먼저 바꿀 글자. 비어 있으면 바꾸지 않는다.
    pub find: String,
    pub replace: String,
    /// 대소문자를 가려서 찾을지.
    pub case_sensitive: bool,
    pub prefix: String,
    pub suffix: String,
    /// 번호 붙이기. 패턴에 `{n}`이 있으면 그 자리에 들어가고, 없으면 `number_at` 쪽에 붙는다.
    pub numbering: bool,
    pub number_at: NumberAt,
    /// 번호와 이름 사이 글자.
    pub number_sep: String,
    pub start: u64,
    pub digits: usize,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            pattern: "{name}".into(),
            find: String::new(),
            replace: String::new(),
            case_sensitive: true,
            prefix: String::new(),
            suffix: String::new(),
            numbering: false,
            number_at: NumberAt::Suffix,
            number_sep: "_".into(),
            start: 1,
            digits: 1,
        }
    }
}

/// 미리보기 한 줄.
#[derive(Clone, Debug)]
pub struct Planned {
    pub from: PathBuf,
    pub to: PathBuf,
    /// 새 이름만 따로. 미리보기 화면이 생기면 쓴다(지금은 `to`의 끝부분과 같다).
    #[allow(dead_code)]
    pub new_name: String,
    /// 이대로는 바꿀 수 없는 까닭. 없으면 실행할 수 있다.
    pub problem: Option<String>,
}

impl Planned {
    #[cfg(test)]
    pub fn changed(&self) -> bool {
        self.from != self.to
    }
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Windows에서 쓸 수 없는 이름인지. 어느 OS에서든 같은 규칙으로 본다.
pub fn validate_new_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(crate::lang::tx("이름이 비어 있습니다.").into());
    }
    if trimmed != name {
        return Err(crate::lang::tx("이름 앞뒤에 빈칸을 둘 수 없습니다.").into());
    }
    if name == "." || name == ".." {
        return Err(crate::lang::tx("'.'이나 '..'는 이름으로 쓸 수 없습니다.").into());
    }
    if name.contains(['/', '\\', '<', '>', ':', '"', '|', '?', '*', '\0']) || name.ends_with('.') {
        return Err(crate::lang::tx("이름에 / \\ < > : \" | ? * 를 쓰거나 점으로 끝낼 수 없습니다.").into());
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem[3..].chars().all(|c| c.is_ascii_digit()))
    {
        return Err(crate::lang::tx("Windows 예약 이름은 쓸 수 없습니다.").into());
    }
    Ok(())
}

fn find_replace(stem: &str, rules: &Rules) -> String {
    if rules.find.is_empty() {
        return stem.to_string();
    }
    if rules.case_sensitive {
        return stem.replace(&rules.find, &rules.replace);
    }
    // 대소문자를 접어 찾되, 원래 글자 경계에서만 자른다.
    let (hay, needle) = (stem.to_lowercase(), rules.find.to_lowercase());
    let mut out = String::new();
    let (mut rest, mut rest_lower) = (stem, hay.as_str());
    while let Some(at) = rest_lower.find(&needle) {
        let end = at + needle.len();
        if !rest.is_char_boundary(at) || !rest.is_char_boundary(end) {
            break;
        }
        out.push_str(&rest[..at]);
        out.push_str(&rules.replace);
        rest = &rest[end..];
        rest_lower = &rest_lower[end..];
    }
    out.push_str(rest);
    out
}

fn new_name(path: &Path, number: u64, rules: &Rules) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // 폴더 이름의 점은 확장자가 아니다. ".gitignore"처럼 점으로 시작하는 것도 통째로 이름이다.
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 && !path.is_dir() => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let base = format!("{}{}{}", rules.prefix, find_replace(stem, rules), rules.suffix);
    let number_text = format!("{number:0width$}", width = rules.digits);
    let has_number_slot = rules.pattern.contains("{n}") || rules.pattern.contains("{번호}");
    // 원래 이름 안의 "{n}" 같은 글자가 다시 바뀌지 않도록 이름은 마지막에 넣는다.
    let pattern = rules.pattern.replace("{번호}", &number_text).replace("{n}", &number_text);
    let mut stem = pattern.replace("{이름}", "{name}").replace("{name}", &base);
    if rules.numbering && !has_number_slot {
        stem = match rules.number_at {
            NumberAt::Suffix => format!("{stem}{}{number_text}", rules.number_sep),
            NumberAt::Prefix => format!("{number_text}{}{stem}", rules.number_sep),
        };
    }
    format!("{stem}{ext}")
}

/// `items`의 순서대로 번호를 매겨 새 이름을 계산한다(미리보기).
/// 서로 겹치거나 이미 있는 이름, 쓸 수 없는 이름은 `problem`에 적는다.
pub fn plan(items: &[PathBuf], rules: &Rules) -> Vec<Planned> {
    let sources: HashSet<String> = items.iter().map(|p| key(p)).collect();
    let mut planned: Vec<Planned> = items
        .iter()
        .enumerate()
        .map(|(i, from)| {
            let new_name = new_name(from, rules.start.saturating_add(i as u64), rules);
            let to = from.with_file_name(&new_name);
            // 확장자만 남는 이름(".txt")은 0.17처럼 허용한다.
            let problem = if new_name.starts_with('.') && !new_name[1..].contains('.') && new_name.len() > 1 {
                None
            } else {
                validate_new_name(&new_name).err()
            };
            Planned { from: from.clone(), to, new_name, problem }
        })
        .collect();
    let mut seen = HashSet::new();
    let doubled: HashSet<String> = planned.iter().map(|p| key(&p.to)).filter(|k| !seen.insert(k.clone())).collect();
    for p in planned.iter_mut().filter(|p| p.problem.is_none()) {
        let target = key(&p.to);
        if doubled.contains(&target) {
            p.problem = Some(crate::lang::tx("새 이름이 서로 겹칩니다.").into());
        } else if !sources.contains(&target) && p.to.symlink_metadata().is_ok() {
            p.problem = Some(crate::lang::tx("같은 이름이 이미 있습니다.").into());
        }
    }
    planned
}

/// 계획을 실행한다. 문제가 있는 줄이 하나라도 있으면 아무것도 바꾸지 않는다.
/// 반환값은 실제로 바뀐 (원래, 새) 짝 — 실행취소 스택에 그대로 넣으면 된다.
pub fn apply(planned: &[Planned]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if let Some(bad) = planned.iter().find(|p| p.problem.is_some()) {
        return Err(format!("{}: {}", bad.from.display(), bad.problem.as_deref().unwrap_or_default()));
    }
    let pairs: Vec<(PathBuf, PathBuf)> = planned.iter().map(|p| (p.from.clone(), p.to.clone())).collect();
    apply_pairs(&pairs)
}

/// (원래, 새) 짝대로 바꾼다. 서로 자리를 맞바꿔도 되도록 임시 이름을 거친다.
/// 하나라도 실패하면 모두 되돌린다.
pub fn apply_pairs(pairs: &[(PathBuf, PathBuf)]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let changed: Vec<(PathBuf, PathBuf)> = pairs.iter().filter(|(a, b)| a != b).cloned().collect();
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let step = |from: &Path, to: &Path, done: &mut Vec<(PathBuf, PathBuf)>| -> Result<(), String> {
        // rename은 있는 파일을 덮어쓰므로 먼저 확인한다.
        if to.symlink_metadata().is_ok() {
            return Err(tf!("이름 변경 실패: {} — 같은 이름이 이미 있습니다.", from.display()));
        }
        std::fs::rename(from, to).map_err(|e| tf!("이름 변경 실패: {} — {e}", from.display(); e))?;
        done.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    };
    let temps: Vec<PathBuf> = changed
        .iter()
        .enumerate()
        .map(|(i, (from, _))| from.with_file_name(format!(".rsalldir-rename-{}-{i}.tmp", std::process::id())))
        .collect();
    let result = changed
        .iter()
        .zip(&temps)
        .try_for_each(|((from, _), temp)| step(from, temp, &mut done))
        .and_then(|()| changed.iter().zip(&temps).try_for_each(|((_, to), temp)| step(temp, to, &mut done)));
    match result {
        Ok(()) => Ok(changed),
        Err(e) => {
            for (from, to) in done.iter().rev() {
                let _ = std::fs::rename(to, from);
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str, names: &[&str]) -> (PathBuf, Vec<PathBuf>) {
        let dir = std::env::temp_dir().join(format!("rsalldir_gpui_batch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let paths = names.iter().map(|n| dir.join(n)).collect::<Vec<_>>();
        for (path, name) in paths.iter().zip(names) {
            std::fs::write(path, name).unwrap();
        }
        (dir, paths)
    }

    fn names(planned: &[Planned]) -> Vec<&str> {
        planned.iter().map(|p| p.new_name.as_str()).collect()
    }

    #[test]
    fn find_replace_prefix_suffix_numbering() {
        let (_dir, items) = folder("rules", &["IMG_1.JPG", "img_2.JPG"]);
        let rules = Rules { find: "IMG_".into(), prefix: "여행-".into(), suffix: "-원본".into(), ..Rules::default() };
        assert_eq!(names(&plan(&items, &rules)), ["여행-1-원본.JPG", "여행-img_2-원본.JPG"]);
        let insensitive = Rules { case_sensitive: false, ..rules.clone() };
        assert_eq!(names(&plan(&items, &insensitive)), ["여행-1-원본.JPG", "여행-2-원본.JPG"]);

        let numbered = Rules { numbering: true, start: 9, digits: 3, ..Rules::default() };
        assert_eq!(names(&plan(&items, &numbered)), ["IMG_1_009.JPG", "img_2_010.JPG"]);
        let front = Rules { number_at: NumberAt::Prefix, ..numbered.clone() };
        assert_eq!(names(&plan(&items, &front)), ["009_IMG_1.JPG", "010_img_2.JPG"]);
        let pattern = Rules { pattern: "여행 {번호} ({이름})".into(), find: "IMG_".into(), start: 9, digits: 3, numbering: true, ..Rules::default() };
        assert_eq!(names(&plan(&items[..1], &pattern)), ["여행 009 (1).JPG"], "패턴에 {{n}}이 있으면 따로 붙이지 않는다");
    }

    #[test]
    fn clashing_or_invalid_names_are_reported() {
        let (_dir, items) = folder("clash", &["a.txt", "b.txt", "taken.txt"]);
        let same = Rules { pattern: "same".into(), ..Rules::default() };
        assert!(plan(&items[..2], &same).iter().all(|p| p.problem.is_some()));
        let taken = Rules { pattern: "taken".into(), ..Rules::default() };
        assert!(plan(&items[..1], &taken)[0].problem.is_some());
        let bad = Rules { pattern: "x/y".into(), ..Rules::default() };
        assert!(plan(&items[..1], &bad)[0].problem.is_some());
        assert!(plan(&items, &Rules::default()).iter().all(|p| p.problem.is_none() && !p.changed()));
        assert!(apply(&plan(&items[..2], &same)).is_err(), "문제가 있으면 실행하지 않는다");
    }

    #[test]
    fn apply_shifts_names_and_rolls_back_on_failure() {
        let (dir, items) = folder("apply", &["1.txt", "2.txt"]);
        let rules = Rules { pattern: "{n}".into(), start: 2, ..Rules::default() };
        let done = apply(&plan(&items, &rules)).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("2.txt")).unwrap(), "1.txt");
        assert_eq!(std::fs::read_to_string(dir.join("3.txt")).unwrap(), "2.txt");
        let back: Vec<_> = done.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        apply_pairs(&back).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("1.txt")).unwrap(), "1.txt");

        std::fs::write(dir.join("keep.txt"), "keep").unwrap();
        let wanted = vec![(items[0].clone(), dir.join("x.txt")), (items[1].clone(), dir.join("keep.txt"))];
        assert!(apply_pairs(&wanted).is_err());
        assert_eq!(std::fs::read_to_string(&items[0]).unwrap(), "1.txt", "실패하면 되돌린다");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "임시 파일이 남지 않는다");
    }
}
