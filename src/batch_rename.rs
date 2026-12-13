//! 여러 파일의 이름을 한 번에 바꾸기: 새 이름 계산과 적용. 덮어쓰지 않는다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::fileops::validate_new_name;
use crate::lang::tr;

/// 새 이름을 만드는 규칙. 확장자는 그대로 둔다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// `{이름}`/`{name}`, `{번호}`/`{n}`, `{날짜}`/`{date}`를 쓸 수 있다.
    pub pattern: String,
    /// `{이름}`에서 먼저 바꿀 글자.
    pub find: String,
    pub replace: String,
    pub start: u64,
    pub digits: usize,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { pattern: tr("{이름}", "{name}").to_string(), find: String::new(), replace: String::new(), start: 1, digits: 1 }
    }
}

#[derive(Debug)]
pub struct Planned {
    pub from: PathBuf,
    pub to: PathBuf,
    /// 이대로는 바꿀 수 없는 까닭.
    pub problem: Option<String>,
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

fn new_name(path: &Path, number: u64, rules: &Rules) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // 폴더 이름의 점은 확장자가 아니다. ".gitignore"처럼 점으로 시작하는 것도 통째로 이름이다.
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 && !path.is_dir() => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let base = if rules.find.is_empty() { stem.to_string() } else { stem.replace(&rules.find, &rules.replace) };
    let number = format!("{number:0width$}", width = rules.digits);
    let date = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    // 원래 이름 안의 "{n}" 같은 글자가 다시 바뀌지 않도록 이름은 마지막에 넣는다.
    let pattern = rules.pattern.replace("{번호}", &number).replace("{n}", &number).replace("{날짜}", &date).replace("{date}", &date);
    format!("{}{ext}", pattern.replace("{이름}", "{name}").replace("{name}", &base))
}

/// `items`의 순서대로 번호를 매겨 새 이름을 계산한다.
pub fn plan(items: &[PathBuf], rules: &Rules) -> Vec<Planned> {
    let sources: HashSet<String> = items.iter().map(|p| key(p)).collect();
    let mut planned: Vec<Planned> = items
        .iter()
        .enumerate()
        .map(|(i, from)| {
            let name = new_name(from, rules.start.saturating_add(i as u64), rules);
            let to = from.with_file_name(&name);
            let problem = match validate_new_name(&name) {
                Err(e) => Some(e),
                Ok(()) if name.trim() != name => Some(tr("이름 앞뒤에 빈칸을 둘 수 없습니다.", "Names cannot start or end with a space.").to_string()),
                Ok(()) => None,
            };
            Planned { from: from.clone(), to, problem }
        })
        .collect();
    let mut seen = HashSet::new();
    let doubled: HashSet<String> = planned.iter().map(|p| key(&p.to)).filter(|k| !seen.insert(k.clone())).collect();
    for p in planned.iter_mut().filter(|p| p.problem.is_none()) {
        let target = key(&p.to);
        if doubled.contains(&target) {
            p.problem = Some(tr("새 이름이 서로 겹칩니다.", "Two files would get the same name.").to_string());
        } else if !sources.contains(&target) && p.to.exists() {
            p.problem = Some(tr("같은 이름이 이미 있습니다.", "That name already exists.").to_string());
        }
    }
    planned
}

/// (원래, 새) 짝대로 바꾼다. 서로 자리를 맞바꿔도 되도록 임시 이름을 거친다.
/// 하나라도 실패하면 모두 되돌린다. 반환값은 실제로 바뀐 짝.
pub fn apply(pairs: &[(PathBuf, PathBuf)]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let changed: Vec<(PathBuf, PathBuf)> = pairs.iter().filter(|(a, b)| a != b).cloned().collect();
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let step = |from: &Path, to: &Path, done: &mut Vec<(PathBuf, PathBuf)>| -> Result<(), String> {
        let fail = |e: String| tf!("이름 변경 실패: {} — {e}", "Rename failed: {} — {e}", from.display(); e);
        // rename은 있는 파일을 덮어쓰므로 먼저 확인한다.
        if to.exists() {
            return Err(fail(tr("같은 이름이 이미 있습니다.", "That name already exists.").to_string()));
        }
        std::fs::rename(from, to).map_err(|e| fail(e.to_string()))?;
        done.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    };
    let temps: Vec<PathBuf> = changed.iter().enumerate().map(|(i, (from, _))| from.with_file_name(format!(".rsalldir-rename-{}-{i}.tmp", std::process::id()))).collect();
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
        let dir = std::env::temp_dir().join(format!("rsalldir_batch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let paths = names.iter().map(|n| dir.join(n)).collect::<Vec<_>>();
        for (path, name) in paths.iter().zip(names) {
            std::fs::write(path, name).unwrap();
        }
        (dir, paths)
    }

    fn names(planned: &[Planned]) -> Vec<String> {
        planned.iter().map(|p| p.to.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    fn rules(pattern: &str) -> Rules {
        Rules { pattern: pattern.to_string(), ..Rules::default() }
    }

    fn pairs(planned: &[Planned]) -> Vec<(PathBuf, PathBuf)> {
        planned.iter().map(|p| (p.from.clone(), p.to.clone())).collect()
    }

    #[test]
    fn numbers_find_and_replace_keep_the_extension() {
        let (dir, items) = folder("plan", &["IMG_1.JPG", "IMG_2.JPG"]);
        let r = Rules { find: "IMG_".into(), replace: "".into(), start: 9, digits: 3, ..rules("여행 {번호} ({이름})") };
        assert_eq!(names(&plan(&items, &r)), ["여행 009 (1).JPG", "여행 010 (2).JPG"]);
        std::fs::create_dir(dir.join("v1.2")).unwrap();
        assert_eq!(names(&plan(&[dir.join("v1.2")], &rules("{name}-{n}"))), ["v1.2-1"], "폴더의 점은 확장자가 아니다");
        let dated = names(&plan(&items[..1], &rules("{date}")));
        assert_eq!(dated[0].len(), "2000-01-01.JPG".len(), "{dated:?}");
    }

    #[test]
    fn clashing_or_invalid_names_are_reported() {
        let (_, items) = folder("clash", &["a.txt", "b.txt", "taken.txt"]);
        assert!(plan(&items[..2], &rules("same")).iter().all(|p| p.problem.is_some()), "서로 겹침");
        assert!(plan(&items[..1], &rules("taken"))[0].problem.is_some(), "이미 있음");
        assert!(plan(&items[..1], &rules("x/y"))[0].problem.is_some());
        assert!(plan(&items[..1], &rules(""))[0].problem.is_none(), "확장자만 남는 이름은 된다");
        assert!(plan(&items, &rules("{name}")).iter().all(|p| p.problem.is_none()), "그대로 두는 것은 문제가 아니다");
    }

    #[test]
    fn names_can_shift_onto_each_other_and_be_undone() {
        let (dir, items) = folder("shift", &["1.txt", "2.txt"]);
        let planned = plan(&items, &Rules { start: 2, ..rules("{n}") });
        assert!(planned.iter().all(|p| p.problem.is_none()));
        let done = apply(&pairs(&planned)).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("2.txt")).unwrap(), "1.txt");
        assert_eq!(std::fs::read_to_string(dir.join("3.txt")).unwrap(), "2.txt");
        let back: Vec<_> = done.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        apply(&back).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("1.txt")).unwrap(), "1.txt");
        assert_eq!(std::fs::read_to_string(dir.join("2.txt")).unwrap(), "2.txt");
        assert!(!dir.join("3.txt").exists());
    }

    #[test]
    fn a_failure_leaves_every_name_as_it_was() {
        let (dir, items) = folder("rollback", &["a.txt", "b.txt", "keep.txt"]);
        let wanted = vec![(items[0].clone(), dir.join("x.txt")), (items[1].clone(), items[2].clone())];
        assert!(apply(&wanted).is_err());
        for (path, name) in items.iter().zip(["a.txt", "b.txt", "keep.txt"]) {
            assert_eq!(std::fs::read_to_string(path).unwrap(), name);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "임시 파일이 남지 않는다");
    }
}
