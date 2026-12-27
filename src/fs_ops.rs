//! 파일 작업 준비와 셸 열기. 실제 복사·이동·삭제는 ops.rs(Windows 탐색기와 같은 작업)가 한다.
use crate::ops::Item;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conflict {
    KeepBoth, // 이름 (1)
    Replace,  // 덮어쓰기: 앱 설정·자체 확인 창에서 이미 정한 결정이다.
    Skip,     // 건너뛰기
    Newer,    // 원본이 더 새 파일일 때만 덮어쓴다. 폴더 안쪽 파일까지 하나씩 가른다.
    Ask,      // 겹치면 사용자에게 묻는다 (탐색기 기본).
}

impl Conflict {
    pub fn parse(s: &str) -> Self {
        match s {
            "replace" => Conflict::Replace,
            "skip" => Conflict::Skip,
            "newer" => Conflict::Newer,
            "ask" => Conflict::Ask,
            _ => Conflict::KeepBoth,
        }
    }
}

/// 이름이 겹칠 때 둘 다 남기는 새 이름의 모양.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameStyle {
    Number, // 보고서 (1).txt
    Copy,   // 보고서 - 복사본.txt
}

impl NameStyle {
    pub fn parse(s: &str) -> Self {
        if s == "number" { NameStyle::Number } else { NameStyle::Copy }
    }
}

/// Windows 셸은 `/`가 섞인 경로를 받지 않는다.
pub fn native(path: &Path) -> PathBuf {
    path.components().collect()
}

pub fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    unique_dest_styled(dir, name, NameStyle::Number)
}

pub fn unique_dest_styled(dir: &Path, name: &str, style: NameStyle) -> PathBuf {
    let first = dir.join(name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !dir.join(name).is_dir() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    for n in 1..10000 {
        let mark = match style {
            NameStyle::Number => format!(" ({n})"),
            NameStyle::Copy => {
                let word = crate::lang::tx("복사본");
                if n == 1 { format!(" - {word}") } else { format!(" - {word} ({n})") }
            }
        };
        let cand = dir.join(format!("{stem}{mark}{ext}"));
        if cand.symlink_metadata().is_err() {
            return cand;
        }
    }
    first
}

/// `inner`가 `outer` 자신이거나 그 안인가. 링크를 풀어서 본다.
fn is_within(inner: &Path, outer: &Path) -> bool {
    match (inner.canonicalize(), outer.canonicalize()) {
        (Ok(i), Ok(o)) => i.starts_with(o),
        _ => false,
    }
}

/// `a`가 `b`보다 나중에 고쳐졌는지. 시각을 알 수 없으면 덮어쓰지 않는다.
fn is_newer(a: &Path, b: &Path) -> bool {
    let modified = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    matches!((modified(a), modified(b)), (Some(a), Some(b)) if a > b)
}

/// 대상에 이미 있어 이름이 겹치는 항목 이름들. 같은 폴더 복사(복사본 만들기)는 겹침으로 보지 않는다.
pub fn conflict_names(srcs: &[PathBuf], dest: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for src in srcs {
        let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let same_folder = src.parent().is_some_and(|p| is_within(p, dest) && is_within(dest, p));
        if !same_folder && dest.join(&name).symlink_metadata().is_ok() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}


fn is_real_dir(path: &Path) -> bool {
    path.symlink_metadata().map(|m| m.file_type().is_dir()).unwrap_or(false)
}

fn target_key(path: &Path) -> String {
    native(path).to_string_lossy().to_lowercase()
}

fn item_target(item: &Item) -> PathBuf {
    match &item.name {
        Some(name) => item.to_dir.join(name),
        None => item.to_dir.join(item.from.file_name().unwrap_or_default()),
    }
}

/// "더 새 파일이면 바꾸기"를 항목 하나로 계획한다. 폴더끼리 겹치면 안쪽까지 내려가
/// 파일마다 시각을 비교하므로, 오래된 안쪽 파일이 폴더째 덮어쓰기로 사라지지 않는다.
fn plan_newer_one(src: &Path, dest: &Path, items: &mut Vec<Item>, planned_paths: &mut std::collections::HashSet<String>) -> Result<(), String> {
    let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Err(tf!("드라이브 전체는 복사하거나 옮길 수 없습니다: {}", src.display()));
    };
    let target = dest.join(&name);
    if is_real_dir(src) && is_real_dir(&target) {
        let mut children: Vec<PathBuf> = std::fs::read_dir(src)
            .map_err(|e| format!("{}: {e}", src.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        children.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
        for child in &children {
            plan_newer_one(child, &target, items, planned_paths)?;
        }
        return Ok(());
    }
    if planned_paths.contains(&target_key(&target)) {
        let Some(idx) = items.iter().position(|item| target_key(&item_target(item)) == target_key(&target)) else {
            return Ok(());
        };
        if is_real_dir(src) || is_real_dir(&items[idx].from) {
            // 대상 폴더가 아직 없어 폴더째로 잡힌 항목과 안쪽 파일을 안전하게 비교할 수 없다.
            // 조용히 덮지 말고 따로 하라고 알린다.
            return Err(crate::lang::tx("같은 이름 폴더가 한꺼번에 겹쳐 더 새 파일만 가릴 수 없습니다. 폴더를 따로 복사하거나 이동하세요.").into());
        }
        if is_newer(src, &items[idx].from) {
            items[idx].from = native(src);
        }
        return Ok(());
    }
    if target.symlink_metadata().is_ok() {
        // 파일과 폴더처럼 종류가 다르면 "더 새 것"으로 안전하게 바꿀 수 없어 건너뛴다.
        if is_real_dir(src) != is_real_dir(&target) {
            return Ok(());
        }
        if !is_real_dir(src) && !is_newer(src, &target) {
            return Ok(());
        }
    }
    planned_paths.insert(target_key(&target));
    items.push(Item { from: native(src), to_dir: native(dest), name: None });
    Ok(())
}

/// 복사·이동 요청을 Windows 작업 목록으로 만든다. 원본을 잃을 수 있는 요청은 여기서 거른다.
pub fn plan_transfer(srcs: &[PathBuf], dest: &Path, conflict: Conflict, moving: bool, style: NameStyle) -> Result<Vec<Item>, String> {
    if !dest.is_dir() {
        return Err(tf!("대상 폴더가 없습니다: {}", dest.display()));
    }
    let mut items = Vec::new();
    // 같은 배치에서 이미 잡힌 대상 이름(소문자). 서로 다른 폴더의 같은 이름 파일을
    // 한꺼번에 복사하면 디스크에는 아직 없어서, 이걸 보지 않으면 정책(둘 다 두기·건너뛰기)이 깨진다.
    let mut planned: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut planned_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    for src in srcs {
        let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return Err(tf!("드라이브 전체는 복사하거나 옮길 수 없습니다: {}", src.display()));
        };
        if src.is_dir() && is_within(dest, src) {
            return Err(crate::lang::tx("폴더를 자기 자신 안으로 복사하거나 이동할 수 없습니다.").into());
        }
        let same_folder = src.parent().is_some_and(|p| is_within(p, dest) && is_within(dest, p));
        if same_folder && moving {
            continue;
        }
        let target = dest.join(&name);
        if conflict == Conflict::Newer && !same_folder {
            if target.symlink_metadata().is_ok() && is_within(src, &target) {
                return Err(tf!("원본이 들어 있는 항목은 덮어쓸 수 없습니다: {}", target.display()));
            }
            plan_newer_one(src, dest, &mut items, &mut planned_paths)?;
            planned.insert(name.to_lowercase());
            continue;
        }
        let mut new_name = None;
        if planned.contains(&name.to_lowercase()) && !same_folder && matches!(conflict, Conflict::Skip) {
            continue;
        }
        if target.symlink_metadata().is_ok() || planned.contains(&name.to_lowercase()) {
            let keep_both = || {
                let first = unique_dest_styled(dest, &name, style);
                let first_name = first.file_name().map(|n| n.to_string_lossy().into_owned());
                if !planned.contains(&first_name.as_deref().unwrap_or_default().to_lowercase()) {
                    return first_name;
                }
                // 디스크에는 없지만 이 배치에서 잡힌 이름이면 번호를 올려 피한다.
                let (stem, ext) = match name.rsplit_once('.') {
                    Some((s, e)) if !s.is_empty() && !src.is_dir() => (s.to_string(), format!(".{e}")),
                    _ => (name.clone(), String::new()),
                };
                for n in 1..10000 {
                    let mark = match style {
                        NameStyle::Number => format!(" ({n})"),
                        NameStyle::Copy => {
                            let word = crate::lang::tx("복사본");
                            if n == 1 { format!(" - {word}") } else { format!(" - {word} ({n})") }
                        }
                    };
                    let cand = format!("{stem}{mark}{ext}");
                    if !planned.contains(&cand.to_lowercase()) && dest.join(&cand).symlink_metadata().is_err() {
                        return Some(cand);
                    }
                }
                first_name
            };
            if same_folder {
                new_name = keep_both();
            } else {
                match conflict {
                    Conflict::KeepBoth | Conflict::Ask => new_name = keep_both(),
                    Conflict::Skip => continue,
                    // 같은 폴더 복사는 위에서 복사본 이름으로 갈라진다. 여기 오는 Newer는 그 경우뿐이다.
                    Conflict::Newer => new_name = keep_both(),
                    Conflict::Replace => {
                        if is_within(src, &target) {
                            return Err(tf!("원본이 들어 있는 항목은 덮어쓸 수 없습니다: {}", target.display()));
                        }
                    }
                }
            }
        }
        planned.insert(new_name.as_deref().unwrap_or(&name).to_lowercase());
        planned_paths.insert(target_key(&dest.join(new_name.as_deref().unwrap_or(&name))));
        items.push(Item { from: native(src), to_dir: native(dest), name: new_name });
    }
    Ok(items)
}

/// 새 이름으로 쓸 수 있는지. 경로 구분자를 받으면 다른 폴더로 옮겨지므로 막는다.
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name == "." || name == ".." {
        return Err(crate::lang::tx("이름이 비어 있거나 쓸 수 없는 이름입니다.").into());
    }
    if name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c)) {
        return Err(crate::lang::tx("이름에 \\ / : * ? \" < > | 는 쓸 수 없습니다.").into());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(crate::lang::tx("이름은 점이나 빈칸으로 끝날 수 없습니다.").into());
    }
    // Windows 예약 이름은 확장명이 붙어도 장치가 된다 (CON, CON.txt, COM1 ...).
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM0" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT0" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9") {
        return Err(crate::lang::tx("Windows 예약 이름은 쓸 수 없습니다.").into());
    }
    Ok(())
}

/// 이름 하나를 바꾼다. 있는 파일은 덮어쓰지 않는다. (원래, 새) 짝을 돌려준다.
pub fn rename_one(from: &Path, new_name: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    validate_name(new_name)?;
    let only_case = from.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == new_name.to_lowercase());
    if !only_case && from.with_file_name(new_name).symlink_metadata().is_ok() {
        return Err(tf!("같은 이름이 이미 있습니다: {new_name}"; new_name));
    }
    crate::batch_rename::apply_pairs(&[(from.to_path_buf(), from.with_file_name(new_name))])
}

/// 파일·폴더를 연결된 프로그램으로 연다. 명령 해석기를 거치지 않는다.
///
/// 셸 호출은 도는 동안 창 메시지를 처리한다. 화면 코드 안에서 바로 부르면 그 메시지가
/// 앱 상태를 다시 빌려 프로그램이 꺼지므로 별도 스레드에서 부른다. 열지 못하면 Windows가 알린다.
pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let target = path.to_path_buf();
        std::thread::Builder::new()
            .name("rs-alldir-open".into())
            .spawn(move || shell_open(&target))
            .map(|_| ())
            .map_err(|_| tf!("열 수 없습니다: {}", path.display()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "windows")]
fn shell_open(path: &Path) {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(path.as_os_str());
    let dir = HSTRING::from(path.parent().unwrap_or(path).as_os_str());
    // SAFETY: 이 스레드에서만 쓰고, 성공했을 때만 짝을 맞춰 끝낸다.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // 스레드가 바로 끝나므로 열기가 끝날 때까지 기다린다.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: 문자열은 호출 동안 살아 있다.
    if unsafe { ShellExecuteExW(&mut info) }.is_err() {
        // "open" 동작이 없는 형식은 기본 동작(연결 프로그램 고르기 포함)으로 다시 연다.
        info.lpVerb = PCWSTR::null();
        info.fMask = SEE_MASK_NOASYNC;
        // SAFETY: 위와 같다.
        let _ = unsafe { ShellExecuteExW(&mut info) };
    }
    if com.is_ok() {
        // SAFETY: 위의 CoInitializeEx와 짝이다.
        unsafe { CoUninitialize() };
    }
}

/// 탐색기에서 위치 열기 (Windows: explorer /select).
pub fn reveal(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // 경로에는 큰따옴표가 들어갈 수 없다. 쉼표·빈칸이 있어도 한 경로로 읽히게 감싼다.
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = open_path(parent);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::ops::{run, Kind};
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rsg-fsops-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a/sub")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        fs::write(d.join("a/f.txt"), "keep me").unwrap();
        d
    }

    #[test]
    fn moving_into_the_same_folder_with_replace_keeps_the_file() {
        let d = temp("same");
        let plan = plan_transfer(&[d.join("a/f.txt")], &d.join("a"), Conflict::Replace, true, NameStyle::Number).unwrap();
        assert!(plan.is_empty());
        assert_eq!(fs::read_to_string(d.join("a/f.txt")).unwrap(), "keep me");
    }

    #[test]
    fn copying_into_the_same_folder_makes_a_numbered_copy() {
        let d = temp("samecopy");
        let plan = plan_transfer(&[d.join("a/f.txt")], &d.join("a"), Conflict::Replace, false, NameStyle::Number).unwrap();
        assert_eq!(plan[0].name.as_deref(), Some("f (1).txt"));
        assert_eq!(run(Kind::Copy, &plan, false).done.len(), 1);
        assert_eq!(fs::read_to_string(d.join("a/f.txt")).unwrap(), "keep me");
        assert_eq!(fs::read_to_string(d.join("a/f (1).txt")).unwrap(), "keep me");
    }

    #[test]
    fn a_folder_cannot_go_inside_itself() {
        let d = temp("inside");
        for moving in [false, true] {
            assert!(plan_transfer(&[d.join("a")], &d.join("a/sub"), Conflict::KeepBoth, moving, NameStyle::Number).is_err());
        }
    }

    #[test]
    fn replacing_the_folder_that_holds_the_source_is_refused() {
        let d = temp("holds");
        fs::create_dir_all(d.join("a/x/x")).unwrap();
        assert!(plan_transfer(&[d.join("a/x/x")], &d.join("a"), Conflict::Replace, true, NameStyle::Number).is_err());
    }

    #[test]
    fn skip_and_keep_both_never_touch_the_existing_file() {
        let d = temp("conflict");
        fs::write(d.join("b/f.txt"), "old").unwrap();
        assert!(plan_transfer(&[d.join("a/f.txt")], &d.join("b"), Conflict::Skip, true, NameStyle::Number).unwrap().is_empty());
        let plan = plan_transfer(&[d.join("a/f.txt")], &d.join("b"), Conflict::KeepBoth, true, NameStyle::Number).unwrap();
        assert_eq!(run(Kind::Move, &plan, false).done.len(), 1);
        assert_eq!(fs::read_to_string(d.join("b/f.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(d.join("b/f (1).txt")).unwrap(), "keep me");
    }

    #[test]
    fn renaming_never_overwrites_or_leaves_the_folder() {
        let d = temp("rename");
        fs::write(d.join("a/g.txt"), "other").unwrap();
        assert!(rename_one(&d.join("a/f.txt"), "g.txt").is_err());
        assert!(rename_one(&d.join("a/f.txt"), "..\\b\\f.txt").is_err());
        assert!(rename_one(&d.join("a/f.txt"), "bad.").is_err());
        assert_eq!(fs::read_to_string(d.join("a/g.txt")).unwrap(), "other");
        assert_eq!(fs::read_to_string(d.join("a/f.txt")).unwrap(), "keep me");
    }

    #[test]
    fn renaming_only_the_case_works() {
        let d = temp("case");
        rename_one(&d.join("a/f.txt"), "F.txt").unwrap();
        let names: Vec<String> = fs::read_dir(d.join("a")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"F.txt".to_string()), "{names:?}");
    }

    #[test]
    fn copy_style_names_read_as_copies() {
        let d = temp("copystyle");
        let next = || unique_dest_styled(&d.join("a"), "f.txt", NameStyle::Copy);
        let word = crate::lang::tx("복사본");
        let in_a = |name: String| d.join("a").join(name);
        assert_eq!(next(), in_a(format!("f - {word}.txt")));
        fs::write(next(), "x").unwrap();
        assert_eq!(next(), in_a(format!("f - {word} (2).txt")));
        assert_eq!(unique_dest_styled(&d.join("a"), "sub", NameStyle::Copy), in_a(format!("sub - {word}")));
        assert_eq!(unique_dest_styled(&d.join("a"), "new.txt", NameStyle::Copy), d.join("a/new.txt"));
    }

    #[test]
    fn newer_only_takes_the_source_only_when_it_is_newer() {
        let d = temp("newer");
        let set = |path: &str, secs: u64| {
            let file = fs::File::options().write(true).open(d.join(path)).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        };
        fs::write(d.join("b/f.txt"), "there").unwrap();
        set("a/f.txt", 1_000_000);
        set("b/f.txt", 2_000_000);
        let plan = || plan_transfer(&[d.join("a/f.txt")], &d.join("b"), Conflict::Newer, false, NameStyle::Number).unwrap();
        assert!(plan().is_empty());
        set("a/f.txt", 2_000_000);
        assert!(plan().is_empty());
        set("a/f.txt", 3_000_000);
        assert_eq!(plan().len(), 1);
        assert_eq!(plan()[0].name, None);
        assert_eq!(Conflict::parse("newer"), Conflict::Newer);
    }
}

#[cfg(test)]
mod audit_tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rsalldir_fsops_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["a", "b", "dest"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        dir
    }

    #[test]
    fn reserved_windows_names_are_refused() {
        for bad in ["CON", "con.txt", "COM0", "COM1", "LPT0", "lpt9.log", "NUL"] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
        for good in ["console.txt", "com10.txt", "a.txt"] {
            assert!(validate_name(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn conflict_names_skips_same_folder_copy() {
        let d = temp("ask");
        std::fs::write(d.join("a/f.txt"), "a").unwrap();
        std::fs::write(d.join("dest/f.txt"), "old").unwrap();
        assert_eq!(conflict_names(&[d.join("a/f.txt")], &d.join("dest")), vec!["f.txt"]);
        assert!(conflict_names(&[d.join("dest/f.txt")], &d.join("dest")).is_empty());
        assert_eq!(Conflict::parse("ask"), Conflict::Ask);
    }

    fn set_modified(path: &Path, secs: u64) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    }

    #[test]
    fn newer_folder_merge_checks_each_inner_file() {
        let d = temp("newer-folder");
        std::fs::create_dir_all(d.join("a/folder/sub")).unwrap();
        std::fs::create_dir_all(d.join("dest/folder/sub")).unwrap();
        for (path, secs) in [
            ("a/folder/new.txt", 3_000_000),
            ("dest/folder/new.txt", 2_000_000),
            ("a/folder/old.txt", 1_000_000),
            ("dest/folder/old.txt", 2_000_000),
            ("a/folder/sub/deep.txt", 1_000_000),
            ("dest/folder/sub/deep.txt", 2_000_000),
        ] {
            std::fs::write(d.join(path), path).unwrap();
            set_modified(&d.join(path), secs);
        }
        std::fs::write(d.join("a/folder/only-src.txt"), "src").unwrap();
        let plan = plan_transfer(&[d.join("a/folder")], &d.join("dest"), Conflict::Newer, false, NameStyle::Number).unwrap();
        let targets: Vec<PathBuf> = plan.iter().map(item_target).collect();
        assert_eq!(targets, vec![d.join("dest/folder/new.txt"), d.join("dest/folder/only-src.txt")]);
    }

    #[test]
    fn newer_same_name_files_in_one_batch_keep_only_the_newest() {
        let d = temp("newer-dup");
        std::fs::write(d.join("a/f.txt"), "a").unwrap();
        std::fs::write(d.join("b/f.txt"), "b").unwrap();
        set_modified(&d.join("a/f.txt"), 2_000_000);
        set_modified(&d.join("b/f.txt"), 1_000_000);
        let plan = plan_transfer(&[d.join("a/f.txt"), d.join("b/f.txt")], &d.join("dest"), Conflict::Newer, false, NameStyle::Number).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].from, d.join("a/f.txt"));
        set_modified(&d.join("b/f.txt"), 3_000_000);
        let plan = plan_transfer(&[d.join("a/f.txt"), d.join("b/f.txt")], &d.join("dest"), Conflict::Newer, false, NameStyle::Number).unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].from, d.join("b/f.txt"));
    }

    #[test]
    fn newer_type_mismatch_is_skipped_not_replaced() {
        let d = temp("newer-mismatch");
        std::fs::create_dir_all(d.join("a/thing")).unwrap();
        std::fs::write(d.join("dest/thing"), "file").unwrap();
        std::fs::write(d.join("a/other"), "file").unwrap();
        std::fs::create_dir_all(d.join("dest/other")).unwrap();
        let plan = plan_transfer(&[d.join("a/thing"), d.join("a/other")], &d.join("dest"), Conflict::Newer, false, NameStyle::Number).unwrap();
        assert!(plan.is_empty());
    }

    #[test]
    fn same_name_twice_in_one_batch_follows_the_conflict_policy() {
        let d = temp("dup");
        std::fs::write(d.join("a/f.txt"), "a").unwrap();
        std::fs::write(d.join("b/f.txt"), "b").unwrap();
        let srcs = [d.join("a/f.txt"), d.join("b/f.txt")];
        let keep = plan_transfer(&srcs, &d.join("dest"), Conflict::KeepBoth, false, NameStyle::Number).unwrap();
        assert_eq!(keep.len(), 2);
        assert_eq!(keep[0].name, None);
        assert_eq!(keep[1].name.as_deref(), Some("f (1).txt"));
        let skip = plan_transfer(&srcs, &d.join("dest"), Conflict::Skip, false, NameStyle::Number).unwrap();
        assert_eq!(skip.len(), 1);
    }
}
