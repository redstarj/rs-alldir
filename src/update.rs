//! 새 버전이 나왔는지 확인하고 설치한다. 확인은 하루 한 번 자동으로(끌 수 있음) 또는 사용자가 누를 때.
//! 설치는 사용자가 누를 때만 한다.

use std::path::Path;

/// 배포 페이지. 여기로 요청하면 최신 릴리스의 주소(태그 포함)로 넘겨 준다.
pub const LATEST_URL: &str = "https://github.com/redstarj/rs-alldir/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// 새 버전이 있다.
    Newer(String),
    /// 지금이 최신이다.
    /// 새 버전이 없다. 담긴 값은 GitHub에 올라가 있는 버전.
    Latest(String),
    /// 확인하지 못했다 (네트워크 등).
    Failed,
}

/// 자동 확인: 켜짐 여부, 마지막으로 확인한 날, 그때 GitHub에 있던 버전.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoCheck {
    pub enabled: bool,
    pub day: String,
    pub seen: String,
}

impl AutoCheck {
    /// 저장한 글에서 읽는다. 처음에는 켜져 있다.
    pub fn parse(text: &str) -> Self {
        let mut lines = text.lines().map(str::trim);
        let enabled = lines.next() != Some("off");
        let day = lines.next().unwrap_or_default().to_string();
        let seen = lines.next().unwrap_or_default().to_string();
        Self { enabled, day, seen }
    }

    pub fn serialize(&self) -> String {
        format!("{}\n{}\n{}\n", if self.enabled { "on" } else { "off" }, self.day, self.seen)
    }

    /// 켤 때마다 한 번 확인한다. 켜 둔 채 날이 바뀌면 다시 확인한다.
    pub fn due(&self, today: &str, checked_this_run: bool) -> bool {
        self.enabled && (!checked_this_run || self.day != today)
    }

    /// 알릴 새 버전.
    pub fn notice(&self, current: &str) -> Option<&str> {
        (self.enabled && is_newer(&self.seen, current)).then_some(self.seen.as_str())
    }
}

/// 응답 머리말의 `location`에서 버전을 꺼낸다. 숫자와 점이 아니면 믿지 않는다.
pub fn version_from_headers(headers: &str) -> Option<String> {
    let location = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then(|| value.trim())
    })?;
    let (_, tag) = location.split_once("/releases/tag/")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let numbers = version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    numbers.then(|| version.to_string())
}

/// `latest`가 `current`보다 새 버전인지 (`1.10.0` > `1.9.0`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let numbers = |v: &str| {
        let mut parts: Vec<u64> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        parts.resize(parts.len().max(4), 0);
        parts
    };
    numbers(latest) > numbers(current)
}

/// Windows에 들어 있는 `curl`. 콘솔 창은 띄우지 않고, https만 따라간다.
fn curl() -> std::process::Command {
    let mut command = match std::env::var_os("SystemRoot") {
        // 검색 경로에 있는 다른 curl이 실행되지 않게 전체 경로를 쓴다.
        Some(root) => std::process::Command::new(Path::new(&root).join("System32").join("curl.exe")),
        None => std::process::Command::new("curl"),
    };
    command.args(["--silent", "--proto", "=https", "--proto-redir", "=https"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// GitHub에 최신 버전을 묻는다. 네트워크를 기다리므로 화면 스레드에서 부르지 않는다.
/// 주소 하나의 머리말만 받고, 내려받지는 않는다.
pub fn check(current: &str) -> Status {
    let output = curl().args(["--head", "--max-time", "10", LATEST_URL]).output();
    let latest = output.ok().filter(|o| o.status.success()).and_then(|o| version_from_headers(&String::from_utf8_lossy(&o.stdout)));
    match latest {
        Some(v) if is_newer(&v, current) => Status::Newer(v),
        Some(v) => Status::Latest(v),
        None => Status::Failed,
    }
}

/// 내려받을 압축 파일의 주소.
pub fn asset_url(version: &str, portable: bool) -> String {
    format!("https://github.com/redstarj/rs-alldir/releases/download/v{version}/{}", asset_name(version, portable))
}

/// 릴리스 정보를 묻는 주소. 릴리스 본문 끝에 CI가 붙인 SHA-256 줄이 있다.
pub fn release_api_url(version: &str) -> String {
    format!("https://api.github.com/repos/redstarj/rs-alldir/releases/tags/v{version}")
}

/// 내려받을 압축 파일의 이름.
fn asset_name(version: &str, portable: bool) -> String {
    let kind = if portable { "-portable" } else { "" };
    format!("rs-alldir-{version}-win-x64{kind}.zip")
}

/// 릴리스 본문(또는 그 본문을 담은 JSON)에서 `file`의 SHA-256 값을 찾는다.
/// CI는 `<64자리 16진수>  <파일 이름>` 줄을 붙인다. 값은 소문자로 돌려준다.
pub fn expected_sha256(text: &str, file: &str) -> Option<String> {
    let needle = format!("  {file}");
    let mut from = 0;
    while let Some(found) = text[from..].find(&needle) {
        let at = from + found;
        from = at + needle.len();
        // 이름 뒤에 다른 글자가 이어지면(예: 다른 파일 이름의 앞부분) 다른 줄이다.
        if text[from..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
            continue;
        }
        let Some(start) = at.checked_sub(64) else { continue };
        let Some(hash) = text.get(start..at) else { continue };
        let before_ok = text[..start].chars().next_back().is_none_or(|c| !c.is_ascii_hexdigit());
        if before_ok && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 내려받은 파일이 릴리스에 적힌 SHA-256과 같은지 본다.
fn verify(zip: &Path, version: &str, portable: bool) -> Result<(), String> {
    let output = curl()
        .args(["--location", "--fail", "--max-time", "30", "--header", "Accept: application/vnd.github+json"])
        .arg(release_api_url(version))
        .output()
        .ok()
        .filter(|o| o.status.success());
    let Some(output) = output else {
        return Err(crate::lang::tx("릴리스의 SHA-256 값을 받지 못해 설치하지 않았습니다").into());
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let Some(expected) = expected_sha256(&text, &asset_name(version, portable)) else {
        return Err(crate::lang::tx("릴리스에 이 파일의 SHA-256 값이 없어 설치하지 않았습니다").into());
    };
    let actual = crate::tools::hash_file(zip).map(|h| to_hex(&h));
    if actual.as_deref() != Some(expected.as_str()) {
        return Err(crate::lang::tx("내려받은 파일의 SHA-256이 릴리스에 적힌 값과 달라 설치하지 않았습니다").into());
    }
    Ok(())
}

/// 새 버전을 내려받아 `exe`가 있는 폴더에 설치한다. 화면 스레드에서 부르지 않는다.
/// 고정된 저장소 주소에서 https로만 받고, 릴리스에 적힌 SHA-256과 압축의 검사값(CRC)이 맞아야 설치한다.
pub fn install(version: &str, exe: &Path, portable: bool) -> Result<(), String> {
    let zip = std::env::temp_dir().join(format!("rs-alldir-update-{version}-{}.zip", std::process::id()));
    let output = curl()
        .args(["--location", "--fail", "--show-error", "--max-time", "600", "--output"])
        .arg(&zip)
        .arg(asset_url(version, portable))
        .output()
        .map_err(|e| e.to_string());
    let result = output.and_then(|o| {
        if o.status.success() {
            verify(&zip, version, portable)?;
            apply(&zip, exe)
        } else {
            Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
        }
    });
    let _ = std::fs::remove_file(&zip);
    result
}

const PROGRAM: &str = "rs-alldir.exe";
/// 업데이트가 바꾸는 파일. 설정(`data`, `portable.txt`)은 건드리지 않는다.
const FILES: [&str; 7] = [PROGRAM, "README.md", "README.en.md", "CHANGELOG.md", "CHANGELOG.en.md", "LICENSE", "THIRD-PARTY-NOTICES.md"];

fn with_old(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".old");
    name.into()
}

/// 압축 파일의 새 파일들을 설치 폴더에 덮어쓴다. `exe`는 지금 실행 파일.
/// 실행 중인 파일은 지울 수 없어도 이름은 바꿀 수 있으므로, 이전 파일을 `.old`로 옮기고 쓴다.
/// 하나라도 실패하면 모두 되돌린다.
pub fn apply(zip: &Path, exe: &Path) -> Result<(), String> {
    use std::io::Read;
    let dir = exe.parent().ok_or_else(|| "no install folder".to_string())?;
    let file = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
    const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
    let mut files = Vec::new();
    let mut seen_targets: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total_bytes = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        // 배포 zip은 `rs-alldir/` 폴더로 감싸지만, 루트에 파일이 든 zip도 받는다.
        let name = entry.name().strip_prefix("rs-alldir/").unwrap_or(entry.name()).to_string();
        // Windows는 이름 끝의 점·공백을 떼어 내므로 ".. " 같은 조각이 ".."가 될 수 있다.
        // ':'는 ADS, 예약 이름(CON 등)은 장치가 된다. 그런 조각이 하나라도 있으면 받지 않는다.
        let plain = !name.is_empty()
            && name.split('/').all(|c| {
                !c.is_empty()
                    && !c.ends_with(['.', ' '])
                    && !c.chars().any(|ch| matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (ch as u32) < 0x20)
                    && !matches!(c.split('.').next().unwrap_or("").to_ascii_uppercase().as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9")
            });
        let target = if name == PROGRAM {
            exe.to_path_buf()
        } else if plain && FILES.contains(&name.as_str()) {
            dir.join(&name)
        } else {
            continue;
        };
        // 같은 파일을 두 번 담은 zip은 받지 않는다 (뒤엣것이 앞엣것을 덮는 꼴 방지).
        if !seen_targets.insert(target.to_string_lossy().to_lowercase()) {
            return Err(format!("duplicate entry in the archive: {name}"));
        }
        if entry.size() > MAX_FILE_BYTES {
            return Err(format!("entry too large in the archive: {name}"));
        }
        total_bytes += entry.size();
        if total_bytes > MAX_TOTAL_BYTES {
            return Err("archive is too large".to_string());
        }
        let mut data = Vec::new();
        // 끝까지 읽어야 CRC까지 확인된다. 모두 읽은 뒤에야 파일을 바꾼다.
        // 선언 크기와 실제가 달라도 상한을 넘겨 읽지 않는다.
        entry.by_ref().take(MAX_FILE_BYTES + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_FILE_BYTES {
            return Err(format!("entry too large in the archive: {name}"));
        }
        files.push((target, data));
    }
    if !files.iter().any(|(target, _)| target == exe) {
        return Err(format!("{PROGRAM} not found in the archive"));
    }

    let mut done: Vec<(std::path::PathBuf, bool)> = Vec::new();
    for (target, data) in &files {
        if std::fs::read(target).is_ok_and(|old| old == *data) {
            continue;
        }
        let existed = target.exists();
        let written = (|| {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if existed {
                let old = with_old(target);
                let _ = std::fs::remove_file(&old);
                std::fs::rename(target, &old)?;
            }
            done.push((target.clone(), existed));
            std::fs::write(target, data)
        })();
        if let Err(e) = written {
            for (target, existed) in done.into_iter().rev() {
                let _ = std::fs::remove_file(&target);
                if existed {
                    let _ = std::fs::rename(with_old(&target), &target);
                }
            }
            return Err(format!("{}: {e}", target.display()));
        }
    }
    Ok(())
}

/// 지난 업데이트 때 남긴 이전 파일을 지운다.
/// 0.21.16부터 PDF는 Windows 내장 기능만 쓰므로, 예전 배포본이 남긴
/// pdfium.dll과 그 라이선스 폴더도 함께 치운다.
pub fn remove_old_files(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("pdfium.dll"));
    let _ = std::fs::remove_file(dir.join("pdfium.dll.old"));
    let _ = std::fs::remove_dir_all(dir.join("pdfium-licenses"));
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(original) = name.strip_suffix(".old") else { continue };
        if FILES.contains(&original) || original.ends_with(".exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// 다시 시작할 때: 이전 프로그램(`pid`)이 끝날 때까지 기다린다 (최대 15초).
#[cfg(windows)]
pub fn wait_for_exit(pid: u32) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    // SAFETY: 기다리기만 하는 권한으로 열고, 얻은 핸들은 바로 닫는다.
    unsafe {
        let process = OpenProcess(SYNCHRONIZE, 0, pid);
        if process != 0 {
            WaitForSingleObject(process, 15_000);
            CloseHandle(process);
        }
    }
}

#[cfg(not(windows))]
pub fn wait_for_exit(_: u32) {}

/// 설치가 도는 중인지. 도는 동안은 앱을 끝내지 않는다.
pub static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 화면에서 진행 상태를 나타낸다.
pub enum Flow {
    Idle,
    Checking(std::sync::mpsc::Receiver<Status>),
    Done(Status),
    Installing(std::sync::mpsc::Receiver<Result<(), String>>),
    Installed(Result<(), String>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_where_github_redirects_to() {
        let headers = "HTTP/1.1 302 Found\r\nServer: GitHub.com\r\nLocation: https://github.com/redstarj/rs-alldir/releases/tag/v0.12.3\r\n\r\n";
        assert_eq!(version_from_headers(headers).as_deref(), Some("0.12.3"));
        assert_eq!(version_from_headers("location: https://github.com/o/r/releases/tag/1.0.0\r\n").as_deref(), Some("1.0.0"));
        for bad in ["", "HTTP/1.1 404 Not Found\r\n", "Location: https://github.com/login\r\n", "Location: https://x/releases/tag/v<script>\r\n"] {
            assert_eq!(version_from_headers(bad), None, "{bad}");
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.8.0", "0.7.1"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.7.1", "0.8.0"));
        assert!(!is_newer("0.8", "0.8.0"));
    }

    #[test]
    fn the_checksum_is_read_for_the_right_file_only() {
        let a = "863FB429C0CC05D626D28C8ED9DC5D14C99DD8C1B4302EE3E1565574D15014A0";
        let b = "82D35BFE0965938DB869641FE9301875B9E6105A388FAF3938015740A4549B5C";
        // 릴리스 API는 본문을 JSON 문자열로 주므로 줄바꿈이 \n으로 온다.
        let body = format!(r###"{{"body":"## English\n- ...\n\nSHA-256\n{a}  rs-alldir-0.21.33-win-x64-portable.zip\r\n{b}  rs-alldir-0.21.33-win-x64.zip\r\n"}}"###);
        assert_eq!(expected_sha256(&body, "rs-alldir-0.21.33-win-x64.zip").as_deref(), Some(b.to_ascii_lowercase().as_str()));
        assert_eq!(expected_sha256(&body, "rs-alldir-0.21.33-win-x64-portable.zip").as_deref(), Some(a.to_ascii_lowercase().as_str()));
        assert_eq!(expected_sha256(&body, "rs-alldir-0.21.34-win-x64.zip"), None);
        assert_eq!(expected_sha256("ABC  rs-alldir-1-win-x64.zip", "rs-alldir-1-win-x64.zip"), None, "64자리가 아니면 값이 아니다");
        assert_eq!(asset_name("1.2.3", true), "rs-alldir-1.2.3-win-x64-portable.zip");
    }

    #[test]
    #[ignore = "네트워크를 쓴다: 직접 실행"]
    fn github_answers_with_a_version() {
        assert_eq!(check("0.0.1"), Status::Newer(env!("CARGO_PKG_VERSION").to_string()));
        assert!(matches!(check("999.0.0"), Status::Latest(_)));
    }

    fn package(dir: &std::path::Path, entries: &[(&str, &str)]) -> std::path::PathBuf {
        let file = dir.join("new.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        file
    }

    fn installed(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rsalldir_update_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        for (file, text) in [("my.exe", "old exe"), ("README.md", "old readme"), ("portable.txt", "mine"), ("data/settings.txt", "keep")] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        dir
    }

    fn read(dir: &std::path::Path, file: &str) -> String {
        std::fs::read_to_string(dir.join(file)).unwrap_or_default()
    }

    const NEW: [(&str, &str); 4] = [
        ("rs-alldir/README.md", "new readme"),
        ("rs-alldir/portable.txt", ""),
        ("rs-alldir/data/settings.txt", "overwritten"),
        ("rs-alldir/rs-alldir.exe", "new exe"),
    ];

    #[test]
    fn an_update_replaces_program_files_and_keeps_the_users_own() {
        let dir = installed("ok");
        let zip = package(&dir, &NEW);
        // 실행 파일 이름을 바꿔 쓰고 있어도 그 파일이 새 버전이 된다.
        apply(&zip, &dir.join("my.exe")).unwrap();
        assert_eq!(read(&dir, "my.exe"), "new exe");
        assert_eq!(read(&dir, "README.md"), "new readme");
        assert_eq!(read(&dir, "portable.txt"), "mine");
        assert_eq!(read(&dir, "data/settings.txt"), "keep");
        assert_eq!(read(&dir, "my.exe.old"), "old exe");
        std::fs::write(dir.join("pdfium.dll"), "old dll").unwrap();
        std::fs::create_dir_all(dir.join("pdfium-licenses")).unwrap();
        std::fs::write(dir.join("pdfium-licenses/a.txt"), "license").unwrap();
        remove_old_files(&dir);
        assert!(!dir.join("pdfium.dll").exists() && !dir.join("pdfium-licenses").exists());
        assert!(!dir.join("my.exe.old").exists() && !dir.join("README.md.old").exists());
        assert!(dir.join("my.exe").exists());
    }

    #[test]
    fn an_archive_with_files_at_the_root_also_installs() {
        let dir = installed("root");
        let zip = package(&dir, &[("README.md", "new readme"), ("portable.txt", ""), ("data/settings.txt", "overwritten"), ("rs-alldir.exe", "new exe")]);
        apply(&zip, &dir.join("my.exe")).unwrap();
        assert_eq!(read(&dir, "my.exe"), "new exe");
        assert_eq!(read(&dir, "README.md"), "new readme");
        assert_eq!(read(&dir, "portable.txt"), "mine");
        assert_eq!(read(&dir, "data/settings.txt"), "keep");
    }

    #[test]
    fn an_archive_without_the_program_or_with_outside_paths_changes_nothing_outside() {
        let dir = installed("bad");
        let zip = package(&dir, &[("rs-alldir/README.md", "new readme")]);
        assert!(apply(&zip, &dir.join("my.exe")).is_err());
        assert_eq!(read(&dir, "README.md"), "old readme");
        let zip = package(&dir, &[("rs-alldir/../escape.txt", "x"), ("rs-alldir/README.md/../../escape.txt", "x"), ("rs-alldir/.. /.. /escape.txt", "x"), ("rs-alldir/README.md:evil", "x"), ("rs-alldir/rs-alldir.exe", "new exe")]);
        apply(&zip, &dir.join("my.exe")).unwrap();
        assert!(!dir.parent().unwrap().join("escape.txt").exists() && !dir.join("escape.txt").exists());
        std::fs::write(&zip, "not a zip").unwrap();
        assert!(apply(&zip, &dir.join("my.exe")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_replaced_puts_everything_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = installed("locked");
        let zip = package(&dir, &NEW);
        let _lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("my.exe")).unwrap();
        assert!(apply(&zip, &dir.join("my.exe")).is_err());
        assert_eq!(read(&dir, "my.exe"), "old exe");
        assert_eq!(read(&dir, "README.md"), "old readme");
    }

    #[test]
    fn duplicate_entries_are_rejected() {
        let dir = installed("dup");
        let zip = package(&dir, &[("rs-alldir/rs-alldir.exe", "new exe"), ("rs-alldir.exe", "other exe")]);
        assert!(apply(&zip, &dir.join("my.exe")).is_err(), "같은 대상이 두 번이면 거부");
        assert_eq!(read(&dir, "my.exe"), "old exe");
    }

    #[test]
    fn the_archive_matches_how_the_program_was_installed() {
        assert_eq!(asset_url("1.2.3", false), "https://github.com/redstarj/rs-alldir/releases/download/v1.2.3/rs-alldir-1.2.3-win-x64.zip");
        assert!(asset_url("1.2.3", true).ends_with("/rs-alldir-1.2.3-win-x64-portable.zip"));
    }

    #[test]
    #[ignore = "네트워크를 쓴다: 직접 실행"]
    fn the_published_release_installs_over_an_older_copy() {
        for portable in [false, true] {
            let dir = installed(if portable { "live_p" } else { "live" });
            install(env!("CARGO_PKG_VERSION"), &dir.join("my.exe"), portable).unwrap();
            assert!(std::fs::metadata(dir.join("my.exe")).unwrap().len() > 1_000_000);
            assert!(!dir.join("pdfium.dll").exists(), "pdfium.dll은 더 이상 동봉하지 않는다");
            assert_eq!(read(&dir, "portable.txt"), "mine");
        }
    }
}
