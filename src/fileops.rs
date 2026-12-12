//! 파일 작업 (3단계): 복사 / 이동 / 이름 변경 / 삭제(휴지통 우선).
//!
//! - 삭제는 `trash` 크레이트로 휴지통(Windows: 휴지통, Linux: freedesktop Trash,
//!   macOS: 휴지통)으로 보내는 것을 우선 시도하고, 실패하면 호출자가
//!   확인 후 영구 삭제 여부를 결정할 수 있게 에러를 반환한다.
//! - 이동은 같은 볼륨에서는 `rename`, 다른 볼륨에서는 복사 후 삭제로 처리한다.
//! - 이름 충돌 시 `이름 (1).확장자` 식으로 자동 변경한다.

use crate::lang::tr;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    Copy,
    Cut,
}

/// 4단계: 여러 개를 한 번에 복사/잘라내기할 수 있다.
#[derive(Debug, Clone)]
pub struct ClipboardItem {
    pub kind: ClipboardKind,
    pub srcs: Vec<PathBuf>,
}

/// 압축 파일 안의 항목은 읽기 전용이다 (복사해서 꺼내는 것만 된다).
fn deny_archive(path: &Path) -> Result<(), String> {
    if crate::archive::split(path).is_some() {
        return Err(tr("압축 파일 안의 항목은 읽기 전용입니다. 복사해서 꺼내 쓰세요.", "Items inside an archive are read-only. Copy them out first.").to_string());
    }
    Ok(())
}

/// 압축 파일 안에는 파일을 둘 수 없다.
fn deny_archive_dest(dest_dir: &Path) -> Result<(), String> {
    if crate::archive::split(dest_dir).is_some() {
        return Err(tr("압축 파일 안에는 파일을 둘 수 없습니다 (읽기 전용).", "Archives are read-only. You cannot put files inside.").to_string());
    }
    Ok(())
}

/// 새 이름이 유효한지 검사한다. 비어 있거나 경로 구분자(`/`, `\`),
/// NUL, `.`/`..`만으로 이루어진 이름은 거부한다.
pub fn validate_new_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("이름이 비어 있습니다.", "The name is empty.").to_string());
    }
    if name == "." || name == ".." {
        return Err(tr("'.'이나 '..'는 이름으로 쓸 수 없습니다.", "'.' and '..' cannot be used as names.").to_string());
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(tr("이름에 / \\ 문자를 쓸 수 없습니다.", "Names cannot contain / or \\.").to_string());
    }
    // Windows에서는 ':'가 들어가면 다른 드라이브 경로나 숨은 스트림이 된다.
    if cfg!(windows) && (name.contains(['<', '>', ':', '"', '|', '?', '*']) || name.ends_with('.')) {
        return Err(tr("이름에 < > : \" | ? * 를 쓰거나 점으로 끝낼 수 없습니다.", "Names cannot contain < > : \" | ? * or end with a dot.").to_string());
    }
    Ok(())
}

/// `dest_dir` 안에 `file_name`과 같은 이름이 이미 있으면
/// `이름 (1).확장자`, `이름 (2).확장자` 식으로 충돌하지 않는 이름을 만든다.
/// 디렉터리도 같은 규칙을 쓴다 (확장자가 없으면 뒤에 붙인다).
pub fn resolve_conflict(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path.extension().and_then(|e| e.to_str());
    let mut n = 1u32;
    loop {
        let new_name = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = dest_dir.join(new_name);
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// `dest_dir`이 폴더 `src` 자신이거나 그 안이면 에러. 그대로 복사하면 끝없이 중첩된다.
fn check_not_inside(src: &Path, dest_dir: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    if let (Ok(s), Ok(d)) = (src.canonicalize(), dest_dir.canonicalize()) {
        if d.starts_with(&s) {
            return Err(tr("폴더를 자기 자신 안으로 복사하거나 이동할 수 없습니다.", "A folder cannot be copied or moved into itself.").to_string());
        }
    }
    Ok(())
}

/// 다른 볼륨 사이의 rename 실패인지 (Windows 17, Unix EXDEV).
fn is_cross_device(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::CrossesDevices
}

/// 디렉터리를 재귀적으로 복사한다.
fn copy_dir_recursive(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| tf!("폴더 만들기 실패: {e}", "Could not create folder: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| tf!("폴더 읽기 실패: {e}", "Could not read folder: {e}"))? {
        let entry = entry.map_err(|e| tf!("항목 읽기 실패: {e}", "Could not read item: {e}"))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        // 링크/정션은 따라가지 않는다. 따라가면 순환하거나 바깥 파일까지 옮기게 된다.
        let kind = entry.file_type().map_err(|e| tf!("항목 읽기 실패: {e}", "Could not read item: {e}"))?;
        if kind.is_symlink() {
            return Err(tf!("링크/정션이 있어 중단했습니다: {}", "Stopped at a link or junction: {}", from.display()));
        }
        if kind.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| tf!("파일 복사 실패: {e}", "Copy failed: {e}"))?;
        }
    }
    Ok(())
}

/// 파일 또는 폴더를 `dest_dir` 안에 복사한다. 이름이 충돌하면 자동 변경한다.
/// 복사된 최종 경로를 반환한다.
pub fn copy_to(src: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    deny_archive_dest(dest_dir)?;
    if let Some((zip, inner)) = crate::archive::split(src) {
        if !dest_dir.is_dir() {
            return Err(tf!("대상 폴더가 없습니다: {}", "Destination folder not found: {}", dest_dir.display()));
        }
        return crate::archive::extract_to(&zip, &inner, dest_dir);
    }
    if !src.exists() {
        return Err(tf!("원본이 없습니다: {}", "Source not found: {}", src.display()));
    }
    if !dest_dir.is_dir() {
        return Err(tf!("대상 폴더가 없습니다: {}", "Destination folder not found: {}", dest_dir.display()));
    }
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| tr("파일 이름을 알 수 없습니다.", "Unknown file name.").to_string())?;
    check_not_inside(src, dest_dir)?;
    let dest = resolve_conflict(dest_dir, name);
    if src.is_dir() {
        copy_dir_recursive(src, &dest)?;
    } else {
        fs::copy(src, &dest).map_err(|e| tf!("파일 복사 실패: {e}", "Copy failed: {e}"))?;
    }
    Ok(dest)
}

/// 파일 또는 폴더를 `dest_dir` 안으로 이동한다. 이름이 충돌하면 자동 변경한다.
/// 같은 볼륨이면 rename, 다른 볼륨이면 복사 후 원본 삭제로 처리한다.
/// 이동된 최종 경로를 반환한다.
pub fn move_to(src: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    deny_archive(src)?;
    deny_archive_dest(dest_dir)?;
    if !src.exists() {
        return Err(tf!("원본이 없습니다: {}", "Source not found: {}", src.display()));
    }
    if !dest_dir.is_dir() {
        return Err(tf!("대상 폴더가 없습니다: {}", "Destination folder not found: {}", dest_dir.display()));
    }
    check_not_inside(src, dest_dir)?;
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| tr("파일 이름을 알 수 없습니다.", "Unknown file name.").to_string())?;
    let dest = resolve_conflict(dest_dir, name);
    match fs::rename(src, &dest) {
        Ok(()) => Ok(dest),
        Err(e) if is_cross_device(&e) => {
            // 다른 볼륨 — 복사가 전부 끝난 뒤에만 원본을 지운다.
            let copied = copy_to(src, dest_dir)?;
            delete_permanent(src)?;
            Ok(copied)
        }
        Err(e) => Err(tf!("이동 실패: {e}", "Move failed: {e}")),
    }
}

/// 파일 또는 폴더의 이름을 바꾼다. 같은 폴더 안에서만 동작한다.
/// 이름이 충돌하면 자동 변경하고, 최종 경로를 반환한다.
pub fn rename_path(src: &Path, new_name: &str) -> Result<PathBuf, String> {
    deny_archive(src)?;
    validate_new_name(new_name)?;
    let new_name = new_name.trim();
    if !src.exists() {
        return Err(tf!("원본이 없습니다: {}", "Source not found: {}", src.display()));
    }
    let parent = src
        .parent()
        .ok_or_else(|| tr("상위 폴더를 알 수 없습니다.", "Unknown parent folder.").to_string())?;
    let current = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if current == new_name {
        return Ok(src.to_path_buf());
    }
    // 대소문자만 바꾸는 경우: 새 이름이 가리키는 것이 원본 자신이면 충돌이 아니다.
    let wanted = parent.join(new_name);
    let same_file = current.to_lowercase() == new_name.to_lowercase()
        && matches!((src.canonicalize(), wanted.canonicalize()), (Ok(a), Ok(b)) if a == b);
    let dest = if same_file { wanted } else { resolve_conflict(parent, new_name) };
    fs::rename(src, &dest).map_err(|e| tf!("이름 변경 실패: {e}", "Rename failed: {e}"))?;
    Ok(dest)
}

/// 휴지통으로 보낸다. 성공하면 Ok, 실패하면 에러(호출자는 확인 후 영구 삭제 가능).
pub fn delete_to_trash(path: &Path) -> Result<(), String> {
    deny_archive(path)?;
    trash::delete(path).map_err(|e| tf!("휴지통으로 보내기 실패: {e}", "Could not move to the Recycle Bin: {e}"))
}

/// 영구 삭제한다. 파일은 remove_file, 폴더는 remove_dir_all.
pub fn delete_permanent(path: &Path) -> Result<(), String> {
    deny_archive(path)?;
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| tf!("폴더 삭제 실패: {e}", "Could not delete folder: {e}"))
    } else {
        fs::remove_file(path).map_err(|e| tf!("파일 삭제 실패: {e}", "Could not delete file: {e}"))
    }
}

/// `dir` 안에 겹치지 않는 이름의 새 폴더를 만든다.
pub fn create_folder(dir: &Path) -> Result<PathBuf, String> {
    for n in 1..1000 {
        let name = if n == 1 { tr("새 폴더", "New folder").to_string() } else { tf!("새 폴더 ({n})", "New folder ({n})") };
        let path = dir.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(tf!("폴더를 만들 수 없습니다: {e}", "Cannot create the folder: {e}")),
        }
    }
    Err(tr("폴더를 만들 수 없습니다: 같은 이름이 너무 많습니다", "Cannot create the folder: too many with the same name").to_string())
}

/// `dir` 안에서 비어 있는 이름을 고른다: "이름.확장자", "이름 (2).확장자", …
fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    path
}

/// 빈 텍스트 파일을 만든다.
pub fn create_text_file(dir: &Path) -> Result<PathBuf, String> {
    let path = free_name(dir, tr("새 텍스트 문서", "New text document"), "txt");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| tf!("파일을 만들 수 없습니다: {e}", "Cannot create the file: {e}"))?;
    Ok(path)
}

/// 고른 파일·폴더를 첫 항목 옆의 zip 하나로 묶는다. 링크(정션 포함)는 따라가지 않는다.
/// 이미 있는 파일은 덮어쓰지 않고, 실패하면 만들다 만 zip을 지운다.
pub fn compress(sources: &[PathBuf]) -> Result<PathBuf, String> {
    let fail = |e: String| tf!("압축하지 못했습니다: {e}", "Could not compress: {e}");
    let first = sources.first().ok_or_else(|| fail("-".to_string()))?;
    let dir = first.parent().ok_or_else(|| fail(first.display().to_string()))?;
    let stem = if first.is_dir() { first.file_name() } else { first.file_stem() };
    let stem = stem.map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "archive".to_string());
    let target = free_name(dir, &stem, "zip");
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(|e| fail(e.to_string()))?;
    let written = (|| -> Result<(), String> {
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        for source in sources {
            let base = source.parent().unwrap_or(dir);
            for entry in walkdir::WalkDir::new(source) {
                let entry = entry.map_err(|e| e.to_string())?;
                if entry.file_type().is_symlink() || entry.path() == target {
                    continue;
                }
                let name = entry.path().strip_prefix(base).map_err(|e| e.to_string())?;
                let name = name.to_string_lossy().replace('\\', "/");
                if entry.file_type().is_dir() {
                    zip.add_directory(name, options).map_err(|e| e.to_string())?;
                } else {
                    zip.start_file(name, options).map_err(|e| e.to_string())?;
                    let mut input = std::fs::File::open(entry.path()).map_err(|e| e.to_string())?;
                    std::io::copy(&mut input, &mut zip).map_err(|e| e.to_string())?;
                }
            }
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    match written {
        Ok(()) => Ok(target),
        Err(e) => {
            let _ = std::fs::remove_file(&target);
            Err(fail(e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("qh_fileops_{tag}_{n}"));
        // 이전 실행에서 남은 임시 폴더가 있으면 지우고 새로 만든다.
        // (안 그러면 충돌 번호 테스트가 이전 파일 때문에 밀린다.)
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn copy_file_and_conflict_renames() {
        let dir = temp_dir("copy");
        let src = dir.join("a.txt");
        fs::write(&src, "hello").unwrap();
        let dest_dir = dir.join("dest");
        fs::create_dir_all(&dest_dir).unwrap();

        let copied = copy_to(&src, &dest_dir).unwrap();
        assert_eq!(copied, dest_dir.join("a.txt"));
        assert_eq!(fs::read_to_string(&copied).unwrap(), "hello");
        assert!(src.exists(), "복사 후 원본이 남아 있어야 한다");

        // 같은 이름으로 다시 복사하면 (1)이 붙는다.
        let copied2 = copy_to(&src, &dest_dir).unwrap();
        assert_eq!(copied2, dest_dir.join("a (1).txt"));
        assert!(copied2.exists());
    }

    #[test]
    fn move_file_and_dir() {
        let dir = temp_dir("move");
        let src = dir.join("b.txt");
        fs::write(&src, "move me").unwrap();
        let dest_dir = dir.join("dest");
        fs::create_dir_all(&dest_dir).unwrap();

        let moved = move_to(&src, &dest_dir).unwrap();
        assert_eq!(moved, dest_dir.join("b.txt"));
        assert!(!src.exists(), "이동 후 원본이 없어야 한다");
        assert_eq!(fs::read_to_string(&moved).unwrap(), "move me");

        // 폴더 이동 (재귀 복사 경로가 아니라 rename 경로).
        let sub = dir.join("sub");
        fs::create_dir_all(sub.join("inner")).unwrap();
        fs::write(sub.join("inner").join("c.txt"), "c").unwrap();
        let moved_dir = move_to(&sub, &dest_dir).unwrap();
        assert!(moved_dir.join("inner").join("c.txt").exists());
        assert!(!sub.exists());
    }

    #[test]
    fn rename_validates_and_resolves_conflict() {
        let dir = temp_dir("rename");
        let src = dir.join("old.txt");
        fs::write(&src, "x").unwrap();
        fs::write(dir.join("taken.txt"), "y").unwrap();

        assert!(rename_path(&src, "").is_err());
        assert!(rename_path(&src, "a/b.txt").is_err());
        assert!(rename_path(&src, "..").is_err());

        // 이미 있는 이름이면 (1)이 붙는다.
        let renamed = rename_path(&src, "taken.txt").unwrap();
        assert_eq!(renamed, dir.join("taken (1).txt"));
        assert!(renamed.exists());
        assert!(!src.exists());
    }

    #[test]
    fn resolve_conflict_numbering() {
        let dir = temp_dir("conflict");
        fs::write(dir.join("f.txt"), "1").unwrap();
        fs::write(dir.join("f (1).txt"), "2").unwrap();
        assert_eq!(resolve_conflict(&dir, "f.txt"), dir.join("f (2).txt"));
        assert_eq!(resolve_conflict(&dir, "new.txt"), dir.join("new.txt"));
        // 확장자 없는 이름도 처리한다.
        fs::create_dir_all(dir.join("nodot")).unwrap();
        assert_eq!(resolve_conflict(&dir, "nodot"), dir.join("nodot (1)"));
    }

    #[test]
    fn copy_dir_recursive_copies_contents() {
        let dir = temp_dir("copydir");
        let src = dir.join("tree");
        fs::create_dir_all(src.join("a").join("b")).unwrap();
        fs::write(src.join("a").join("b").join("deep.txt"), "deep").unwrap();
        fs::write(src.join("top.txt"), "top").unwrap();
        let dest_dir = dir.join("dest");
        fs::create_dir_all(&dest_dir).unwrap();

        let copied = copy_to(&src, &dest_dir).unwrap();
        assert_eq!(
            fs::read_to_string(copied.join("a").join("b").join("deep.txt")).unwrap(),
            "deep"
        );
        assert!(src.exists(), "폴더 복사 후 원본이 남아 있어야 한다");
    }

    #[test]
    fn trash_delete_moves_to_trash() {
        // 임시 폴더의 파일만 휴지통으로 보낸다. trash 크레이트가
        // 이 환경에서 실패하면(휴지통 없음 등) 테스트를 건너뛰지 않고
        // 실패로 기록한다 — 실제 삭제 동작이 필요하기 때문이다.
        let dir = temp_dir("trash");
        let src = dir.join("t.txt");
        fs::write(&src, "trash me").unwrap();
        delete_to_trash(&src).expect("휴지통으로 보내기");
        assert!(!src.exists());
    }

    #[test]
    fn copy_folder_into_itself_is_rejected() {
        let dir = temp_dir("selfcopy");
        let src = dir.join("A");
        fs::create_dir_all(src.join("sub")).unwrap();
        // 실패해야 하는 경우만 호출한다 (검사가 없으면 스택이 넘친다).
        assert!(check_not_inside(&src, &src.join("sub")).is_err());
        assert!(check_not_inside(&src, &src).is_err());
        assert!(check_not_inside(&src, &dir).is_ok());
    }

    #[test]
    fn copy_to_uses_the_self_check() {
        let dir = temp_dir("selfcopy2");
        let src = dir.join("A");
        fs::create_dir_all(&src).unwrap();
        assert!(copy_to(&src, &src).is_err());
    }

    #[test]
    fn cross_device_error_is_recognised() {
        // Windows ERROR_NOT_SAME_DEVICE = 17, Unix EXDEV = 18
        let code = if cfg!(windows) { 17 } else { 18 };
        assert!(is_cross_device(&std::io::Error::from_raw_os_error(code)));
        assert!(!is_cross_device(&std::io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn case_only_rename_keeps_the_name() {
        let dir = temp_dir("case");
        fs::write(dir.join("photo.txt"), "x").unwrap();
        let out = rename_path(&dir.join("photo.txt"), "Photo.txt").unwrap();
        assert_eq!(out.file_name().unwrap(), "Photo.txt");
    }

    #[cfg(windows)]
    #[test]
    fn windows_forbidden_characters_are_rejected() {
        for bad in ["D:abc", "a<b", "a>b", "a\"b", "a|b", "a?b", "a*b", "end."] {
            assert!(validate_new_name(bad).is_err(), "{bad}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn copy_stops_at_a_junction_instead_of_following_it() {
        let dir = temp_dir("junction");
        let src = dir.join("A");
        let outside = dir.join("outside");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("o.txt"), "o").unwrap();
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(src.join("link"))
            .arg(&outside)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "junction 만들기");
        let dest = dir.join("dest");
        fs::create_dir_all(&dest).unwrap();

        assert!(copy_to(&src, &dest).is_err());
        assert!(!dest.join("A").join("link").join("o.txt").exists());
    }

    fn zip_with_files(tag: &str) -> (PathBuf, PathBuf) {
        let d = temp_dir(tag);
        let z = d.join("pack.zip");
        crate::archive::make_test_zip(&z, &[("a.txt", b"hello"), ("dir/b.txt", b"bee")]);
        (d, z)
    }

    #[test]
    fn copying_from_inside_a_zip_extracts_it() {
        let (d, z) = zip_with_files("zip_copy");
        let out = d.join("out");
        fs::create_dir_all(&out).unwrap();
        let a = copy_to(&crate::archive::join(&z, "a.txt"), &out).unwrap();
        assert_eq!(fs::read(a).unwrap(), b"hello");
        let dir = copy_to(&crate::archive::join(&z, "dir"), &out).unwrap();
        assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"bee");
    }

    #[test]
    fn a_zip_is_read_only_for_move_rename_and_delete() {
        let (d, z) = zip_with_files("zip_ro");
        let inside = crate::archive::join(&z, "a.txt");
        assert!(move_to(&inside, &d).unwrap_err().contains("압축"));
        assert!(rename_path(&inside, "x.txt").unwrap_err().contains("압축"));
        assert!(delete_permanent(&inside).unwrap_err().contains("압축"));
        assert!(delete_to_trash(&inside).unwrap_err().contains("압축"));
        assert!(z.is_file(), "압축 파일은 그대로");
    }

    #[test]
    fn nothing_can_be_copied_or_moved_into_a_zip() {
        let (d, z) = zip_with_files("zip_dest");
        let src = d.join("new.txt");
        fs::write(&src, b"n").unwrap();
        let dest = crate::archive::join(&z, "");
        assert!(copy_to(&src, &dest).unwrap_err().contains("압축"));
        assert!(move_to(&src, &dest).unwrap_err().contains("압축"));
        assert!(src.is_file());
    }

    #[test]
    fn a_new_folder_never_overwrites_an_existing_one() {
        let dir = std::env::temp_dir().join(format!("qh_newdir_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(create_folder(&dir).unwrap(), dir.join("새 폴더"));
        assert_eq!(create_folder(&dir).unwrap(), dir.join("새 폴더 (2)"));
        assert!(dir.join("새 폴더").is_dir() && dir.join("새 폴더 (2)").is_dir());
    }

    #[test]
    fn compressing_keeps_folder_contents_and_never_overwrites() {
        let dir = temp_dir("zip_make");
        std::fs::create_dir_all(dir.join("pics/inner")).unwrap();
        std::fs::write(dir.join("pics/a.txt"), "a").unwrap();
        std::fs::write(dir.join("pics/inner/b.txt"), "b").unwrap();
        std::fs::write(dir.join("note.txt"), "n").unwrap();
        let first = compress(&[dir.join("pics")]).unwrap();
        assert_eq!(first, dir.join("pics.zip"));
        assert_eq!(compress(&[dir.join("pics")]).unwrap(), dir.join("pics (2).zip"));
        let names = |p: &Path| {
            let mut z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
            (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect::<std::collections::BTreeSet<_>>()
        };
        let expected = ["pics/", "pics/a.txt", "pics/inner/", "pics/inner/b.txt"].map(String::from);
        assert_eq!(names(&first), expected.into_iter().collect());
        let two = compress(&[dir.join("note.txt"), dir.join("pics")]).unwrap();
        assert_eq!(two, dir.join("note.zip"));
        assert!(names(&two).contains("note.txt") && names(&two).contains("pics/a.txt"));
        assert!(compress(&[dir.join("missing")]).is_err());
        assert!(!dir.join("missing.zip").exists(), "실패하면 반쪽짜리를 남기지 않는다");
    }

    #[test]
    fn a_new_text_file_gets_a_free_name() {
        let dir = temp_dir("new_text");
        let a = create_text_file(&dir).unwrap();
        let b = create_text_file(&dir).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.extension().unwrap(), "txt");
        assert!(a.is_file() && b.is_file());
    }
}
