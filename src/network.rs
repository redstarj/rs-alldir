//! 네트워크(UNC) 접속: `\\서버`, `\\서버\공유[\폴더]` 주소 해석, 공유 폴더 목록(NetShareEnum),
//! 자격증명 창(WNetAddConnection2), 네트워크 드라이브 연결·해제.
//!
//! 이 모듈의 함수는 묻다가 오래 멈출 수 있으므로 화면 스레드에서 부르지 않는다.
//! [`run`]을 백그라운드 스레드에서 돌리고 결과를 채널로 받는다 (`netjobs.rs`).
//! Windows API는 `mypc.rs`처럼 직접 선언해서 부른다. Windows가 아니면 같은 이름의 대체품이 오류를 돌려준다.

use crate::lang::tx;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 설정에 남기는 최근 접속 주소의 최대 개수.
pub const RECENT_MAX: usize = 10;

/// 응답을 기다리는 최대 시간(초). 넘으면 화면은 기다림을 그만둔다.
pub const TIMEOUT_SECS: u64 = 25;

// Windows 오류 번호.
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_BAD_NETPATH: u32 = 53;
const ERROR_BAD_NET_NAME: u32 = 67;
const ERROR_INVALID_PASSWORD: u32 = 86;
const ERROR_SEM_TIMEOUT: u32 = 121;
const ERROR_NO_NET_OR_BAD_PATH: u32 = 1203;
const ERROR_NETWORK_UNREACHABLE: u32 = 1231;
const ERROR_HOST_UNREACHABLE: u32 = 1232;
const ERROR_CANCELLED: u32 = 1223;
const ERROR_SESSION_CREDENTIAL_CONFLICT: u32 = 1219;
const ERROR_NOT_AUTHENTICATED: u32 = 1244;
const ERROR_LOGON_FAILURE: u32 = 1326;
const ERROR_TIMEOUT: u32 = 1460;
const ERROR_OPEN_FILES: u32 = 2401;
const ERROR_UNKNOWN: u32 = 0xFFFF;

/// 해석한 `\\서버[\공유[\폴더…]]` 주소.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unc {
    pub server: String,
    pub share: Option<String>,
    /// 공유 아래 폴더 이름들.
    pub rest: Vec<String>,
}

/// `\\서버`나 `\\서버\공유\폴더` 꼴이면 해석한다. `\\?\`·`\\.\` 같은 장치 경로와 잘못된 이름은 아니다.
pub fn parse(text: &str) -> Option<Unc> {
    let text = text.trim();
    let body = text.strip_prefix(r"\\").or_else(|| text.strip_prefix("//"))?;
    let mut parts = body.split(['\\', '/']).filter(|p| !p.is_empty());
    let server = parts.next()?;
    // `\\?\`·`\\.\`는 장치 경로라 서버가 아니다. 콜론이 든 이름(IPv6 글자 주소 등)은 지원하지 않는다.
    // `.. `·`...`·` ..`처럼 Windows가 `..`/`.`로 접는 변형도 압축 경로와 같은 기준으로 거절한다.
    if server.chars().all(|c| c == '.' || c == '?') || !crate::archive::safe_component(server) {
        return None;
    }
    let mut names = Vec::new();
    for part in parts {
        if !crate::archive::safe_component(part) {
            return None;
        }
        names.push(part.to_string());
    }
    let share = (!names.is_empty()).then(|| names.remove(0));
    Some(Unc { server: server.to_string(), share, rest: names })
}

impl Unc {
    /// `\\서버`
    pub fn server_path(&self) -> PathBuf {
        PathBuf::from(format!(r"\\{}", self.server))
    }

    /// `\\서버\공유`
    pub fn share_path(&self) -> Option<PathBuf> {
        self.share.as_ref().map(|s| PathBuf::from(format!(r"\\{}\{s}", self.server)))
    }

    /// 다듬은 전체 주소. 끝의 `\`와 겹친 `\`는 없다.
    pub fn canonical(&self) -> PathBuf {
        let mut text = format!(r"\\{}", self.server);
        if let Some(share) = &self.share {
            text.push('\\');
            text.push_str(share);
        }
        for name in &self.rest {
            text.push('\\');
            text.push_str(name);
        }
        PathBuf::from(text)
    }

    /// 주소창 조각: (이름, 누르면 갈 곳). "내 PC"는 부르는 쪽이 앞에 붙인다.
    pub fn crumbs(&self) -> Vec<(String, PathBuf)> {
        let mut out = vec![(format!(r"\\{}", self.server), self.server_path())];
        let Some(share) = &self.share else { return out };
        let mut text = format!(r"\\{}\{share}", self.server);
        out.push((share.clone(), PathBuf::from(&text)));
        for name in &self.rest {
            text.push('\\');
            text.push_str(name);
            out.push((name.clone(), PathBuf::from(&text)));
        }
        out
    }
}

pub fn is_unc(path: &Path) -> bool {
    parse(&path.to_string_lossy()).is_some()
}

/// `\\서버` 자체(공유 폴더 목록 화면)인지.
pub fn is_server_path(path: &Path) -> bool {
    server_of(path).is_some()
}

pub fn server_of(path: &Path) -> Option<String> {
    parse(&path.to_string_lossy()).filter(|u| u.share.is_none()).map(|u| u.server)
}

/// 위로 가기: `\\서버`는 내 PC로, `\\서버\공유`는 (목록을 이미 받았으면) `\\서버`로. 그 밖에는 None(일반 규칙).
pub fn up(path: &Path) -> Option<PathBuf> {
    let unc = parse(&path.to_string_lossy())?;
    if unc.share.is_none() {
        return Some(crate::mypc::path());
    }
    if unc.rest.is_empty() {
        return Some(if cached(&unc.server).is_some() { unc.server_path() } else { crate::mypc::path() });
    }
    None
}

/// 공유 폴더 한 개.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub comment: String,
}

fn cache() -> &'static Mutex<HashMap<String, Vec<Share>>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<String, Vec<Share>>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// 마지막으로 받은 서버의 공유 폴더 목록. 목록 화면은 네트워크를 다시 묻지 않고 이것을 그린다.
pub fn cached(server: &str) -> Option<Vec<Share>> {
    cache().lock().ok()?.get(&server.to_lowercase()).cloned()
}

pub fn store(server: &str, shares: Vec<Share>) {
    if let Ok(mut map) = cache().lock() {
        map.insert(server.to_lowercase(), shares);
    }
}

/// 최근 접속 기록에 넣는다: 맨 앞으로, 같은 주소(대소문자 무시)는 하나로, 최대 [`RECENT_MAX`]개.
pub fn push_recent(list: &mut Vec<String>, text: &str) {
    let Some(unc) = parse(text) else { return };
    let text = unc.canonical().to_string_lossy().into_owned();
    list.retain(|old| !old.eq_ignore_ascii_case(&text));
    list.insert(0, text);
    list.truncate(RECENT_MAX);
}

/// 새 연결에 쓸 드라이브 문자: Z부터 거꾸로 D까지 중 비어 있는 첫 번째. `used`는 `C:\` 꼴 목록.
pub fn free_letter(used: &[String]) -> Option<char> {
    ('D'..='Z').rev().find(|c| !used.iter().any(|u| u.chars().next().is_some_and(|f| f.eq_ignore_ascii_case(c))))
}

/// 암호나 계정이 필요해서 실패한 것인지. 이때는 Windows 자격증명 창을 띄운다.
pub fn needs_credentials(code: u32) -> bool {
    matches!(code, ERROR_ACCESS_DENIED | ERROR_INVALID_PASSWORD | ERROR_SESSION_CREDENTIAL_CONFLICT | ERROR_NOT_AUTHENTICATED | ERROR_LOGON_FAILURE)
}

/// 오류 번호를 사용자에게 보일 안내 글로.
pub fn describe(code: u32) -> String {
    match code {
        ERROR_BAD_NETPATH | ERROR_BAD_NET_NAME | ERROR_NO_NET_OR_BAD_PATH => tx("서버나 공유 폴더를 찾을 수 없습니다. 주소와 서버 전원을 확인하세요").into(),
        c if needs_credentials(c) => tx("접근할 수 없습니다. 사용자 이름·암호가 맞지 않거나 권한이 없습니다").into(),
        ERROR_CANCELLED => tx("자격 증명 입력을 취소했습니다").into(),
        ERROR_NETWORK_UNREACHABLE | ERROR_HOST_UNREACHABLE | ERROR_SEM_TIMEOUT | ERROR_TIMEOUT => tx("네트워크에 닿지 않거나 서버가 응답하지 않습니다").into(),
        ERROR_OPEN_FILES => tx("열려 있는 파일이 있어 연결을 끊지 못했습니다").into(),
        ERROR_NOT_SUPPORTED => tx("네트워크 접속은 Windows에서만 쓸 수 있습니다").into(),
        _ => tf!("네트워크 오류 (코드 {code})"; code),
    }
}

/// 백그라운드에서 할 일.
#[derive(Clone, Debug)]
pub enum Job {
    /// 서버의 공유 폴더 목록을 받는다.
    Browse(String),
    /// 그 주소를 열 수 있는지 본다 (필요하면 자격증명 창을 띄운다).
    Open(PathBuf),
    /// `\\서버\공유`를 드라이브 문자에 연결. `keep`이면 다음 로그온에도 다시 연결한다.
    Map { share: String, letter: char, keep: bool },
    /// 드라이브 연결 해제.
    Unmap { letter: char },
}

/// [`Job`]의 결과. 오류는 Windows 오류 번호다.
#[derive(Clone, Debug)]
pub enum Done {
    Shares(String, Result<Vec<Share>, u32>),
    Opened(PathBuf, Result<(), u32>),
    Mapped { share: String, letter: char, result: Result<(), u32> },
    Unmapped { letter: char, result: Result<(), u32> },
}

/// 일을 끝까지 돌린다(오래 걸릴 수 있다). 백그라운드 스레드에서 부른다.
pub fn run(job: Job) -> Done {
    match job {
        Job::Browse(server) => {
            let result = match enum_shares(&server) {
                Err(code) if needs_credentials(code) => connect_prompt(&format!(r"\\{server}\IPC$"), false).and_then(|_| enum_shares(&server)),
                other => other,
            };
            Done::Shares(server, result)
        }
        Job::Open(path) => {
            let result = match probe(&path) {
                Err(code) if needs_credentials(code) => match parse(&path.to_string_lossy()).and_then(|u| u.share_path()) {
                    Some(root) => connect_prompt(&root.to_string_lossy(), true).and_then(|_| probe(&path)),
                    None => Err(code),
                },
                other => other,
            };
            Done::Opened(path, result)
        }
        Job::Map { share, letter, keep } => {
            let result = match add_connection(&share, Some(letter), keep, false) {
                Err(code) if needs_credentials(code) => add_connection(&share, Some(letter), keep, true),
                other => other,
            };
            Done::Mapped { share, letter, result }
        }
        Job::Unmap { letter } => Done::Unmapped { letter, result: cancel_connection(letter) },
    }
}

/// 폴더(또는 주소로 가리킨 파일)를 열어 본다. 이름은 읽지 않고 열리는지만 본다.
fn probe(path: &Path) -> Result<(), u32> {
    match std::fs::read_dir(path) {
        Ok(_) => Ok(()),
        Err(e) => match std::fs::metadata(path) {
            Ok(md) if md.is_file() => Ok(()),
            _ => Err(e.raw_os_error().map_or(ERROR_UNKNOWN, |c| c as u32)),
        },
    }
}

/// 자격증명 창을 띄워 연결한다 (드라이브 문자 없이). 연결이 남아 있는 동안 그 서버는 같은 계정으로 열린다.
fn connect_prompt(remote: &str, disk: bool) -> Result<(), u32> {
    add_connection_raw(remote, None, 0, disk, true)
}

fn add_connection(share: &str, letter: Option<char>, keep: bool, prompt: bool) -> Result<(), u32> {
    add_connection_raw(share, letter, if keep { CONNECT_UPDATE_PROFILE } else { 0 }, true, prompt)
}

const CONNECT_UPDATE_PROFILE: u32 = 0x1;
const CONNECT_INTERACTIVE: u32 = 0x8;
const CONNECT_PROMPT: u32 = 0x10;

#[cfg(windows)]
mod ffi {
    #[repr(C)]
    pub struct ShareInfo1 {
        pub name: *const u16,
        pub kind: u32,
        pub remark: *const u16,
    }

    #[repr(C)]
    pub struct NetResourceW {
        pub scope: u32,
        pub kind: u32,
        pub display_type: u32,
        pub usage: u32,
        pub local_name: *mut u16,
        pub remote_name: *mut u16,
        pub comment: *mut u16,
        pub provider: *mut u16,
    }

    #[link(name = "netapi32")]
    extern "system" {
        pub fn NetShareEnum(server: *const u16, level: u32, buf: *mut *mut u8, prefmax: u32, read: *mut u32, total: *mut u32, resume: *mut u32) -> u32;
        pub fn NetApiBufferFree(buf: *mut core::ffi::c_void) -> u32;
    }

    #[link(name = "mpr")]
    extern "system" {
        pub fn WNetAddConnection2W(resource: *const NetResourceW, password: *const u16, user: *const u16, flags: u32) -> u32;
        pub fn WNetCancelConnection2W(name: *const u16, flags: u32, force: i32) -> u32;
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// 0으로 끝나는 UTF-16 문자열 포인터를 읽는다. null이면 빈 글.
///
/// # Safety
/// `ptr`은 null이거나 0으로 끝나는 유효한 UTF-16 문자열이어야 한다.
#[cfg(windows)]
unsafe fn read_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: 호출자가 0으로 끝남을 보장하므로 끝을 넘어 읽지 않는다.
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: 위에서 센 len만큼은 읽을 수 있다.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

#[cfg(windows)]
fn enum_shares(server: &str) -> Result<Vec<Share>, u32> {
    const MAX_PREFERRED_LENGTH: u32 = 0xFFFF_FFFF;
    const STYPE_MASK: u32 = 0x0000_00FF;
    const STYPE_DISKTREE: u32 = 0;
    const STYPE_SPECIAL: u32 = 0x8000_0000;
    let name = wide(&format!(r"\\{server}"));
    let mut buf: *mut u8 = std::ptr::null_mut();
    let (mut read, mut total) = (0u32, 0u32);
    // SAFETY: name은 0으로 끝나는 UTF-16이고 출력 자리는 모두 이 함수의 지역 변수다. 수준 1이면 buf에 SHARE_INFO_1 배열이 담긴다.
    let status = unsafe { ffi::NetShareEnum(name.as_ptr(), 1, &mut buf, MAX_PREFERRED_LENGTH, &mut read, &mut total, std::ptr::null_mut()) };
    let mut out = Vec::new();
    if !buf.is_null() {
        let rows = buf as *const ffi::ShareInfo1;
        for i in 0..read as usize {
            // SAFETY: NetShareEnum이 read개의 항목을 buf에 채웠다. 문자열은 같은 버퍼 안을 가리키며 해제 전까지 유효하다.
            let (name, comment, kind) = unsafe {
                let row = &*rows.add(i);
                (read_wide(row.name), read_wide(row.remark), row.kind)
            };
            // 관리용(C$, ADMIN$, IPC$)과 프린터 공유는 보이지 않는다.
            if kind & STYPE_MASK == STYPE_DISKTREE && kind & STYPE_SPECIAL == 0 {
                out.push(Share { name, comment });
            }
        }
        // SAFETY: NetShareEnum이 할당한 버퍼를 한 번만 돌려준다.
        unsafe { ffi::NetApiBufferFree(buf as *mut core::ffi::c_void) };
    }
    if status != 0 {
        return Err(status);
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    Ok(out)
}

#[cfg(windows)]
fn add_connection_raw(remote: &str, letter: Option<char>, flags: u32, disk: bool, prompt: bool) -> Result<(), u32> {
    const RESOURCETYPE_ANY: u32 = 0;
    const RESOURCETYPE_DISK: u32 = 1;
    let mut remote_w = wide(remote);
    let mut local_w = letter.map(|c| wide(&format!("{}:", c.to_ascii_uppercase())));
    let resource = ffi::NetResourceW {
        scope: 0,
        kind: if disk { RESOURCETYPE_DISK } else { RESOURCETYPE_ANY },
        display_type: 0,
        usage: 0,
        local_name: local_w.as_mut().map_or(std::ptr::null_mut(), |v| v.as_mut_ptr()),
        remote_name: remote_w.as_mut_ptr(),
        comment: std::ptr::null_mut(),
        provider: std::ptr::null_mut(),
    };
    let mut flags = flags;
    if prompt {
        flags |= CONNECT_INTERACTIVE | CONNECT_PROMPT;
    } else if letter.is_some() {
        // 저장된 계정으로 되면 묻지 않고, 안 되면 Windows가 묻는다.
        flags |= CONNECT_INTERACTIVE;
    }
    // SAFETY: resource가 가리키는 두 문자열(remote_w, local_w)은 호출이 끝날 때까지 살아 있고 0으로 끝난다.
    // 암호와 사용자 이름이 null이면 현재 계정이나 저장된 계정을 쓰고, 창이 필요하면 Windows가 띄운다.
    let status = unsafe { ffi::WNetAddConnection2W(&resource, std::ptr::null(), std::ptr::null(), flags) };
    if status == 0 { Ok(()) } else { Err(status) }
}

#[cfg(windows)]
fn cancel_connection(letter: char) -> Result<(), u32> {
    let name = wide(&format!("{}:", letter.to_ascii_uppercase()));
    // SAFETY: name은 0으로 끝난다. 열린 파일이 있으면 강제로 끊지 않고(force 0) 오류를 받는다.
    let status = unsafe { ffi::WNetCancelConnection2W(name.as_ptr(), CONNECT_UPDATE_PROFILE, 0) };
    if status == 0 { Ok(()) } else { Err(status) }
}

#[cfg(not(windows))]
fn enum_shares(_server: &str) -> Result<Vec<Share>, u32> {
    Err(ERROR_NOT_SUPPORTED)
}

#[cfg(not(windows))]
fn add_connection_raw(_remote: &str, _letter: Option<char>, _flags: u32, _disk: bool, _prompt: bool) -> Result<(), u32> {
    let _ = (CONNECT_INTERACTIVE, CONNECT_PROMPT);
    Err(ERROR_NOT_SUPPORTED)
}

#[cfg(not(windows))]
fn cancel_connection(_letter: char) -> Result<(), u32> {
    Err(ERROR_NOT_SUPPORTED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_server_share_and_folders() {
        let u = parse(r"\\192.168.0.2").unwrap();
        assert_eq!((u.server.as_str(), u.share, u.rest), ("192.168.0.2", None, vec![]));
        let u = parse(r"  \\nas\docs\a\b\ ").unwrap();
        assert_eq!(u.share.as_deref(), Some("docs"));
        assert_eq!(u.rest, vec!["a", "b"]);
        assert_eq!(u.canonical(), PathBuf::from(r"\\nas\docs\a\b"));
        assert_eq!(parse("//nas/docs").unwrap().canonical(), PathBuf::from(r"\\nas\docs"));
    }

    #[test]
    fn rejects_non_unc_and_device_paths() {
        for text in ["", r"\\", r"C:\a", "/home/a", r"\\?\C:\a", r"\\.\pipe\x", r"\\nas\a|b", r"\\nas\..\x", "내 PC"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn server_and_share_paths_are_told_apart() {
        assert!(is_server_path(Path::new(r"\\nas")));
        assert!(is_server_path(Path::new(r"\\nas\")));
        assert!(!is_server_path(Path::new(r"\\nas\docs")));
        assert!(is_unc(Path::new(r"\\nas\docs\x")));
        assert!(!is_unc(Path::new(r"C:\x")));
        assert_eq!(server_of(Path::new(r"\\NAS")).as_deref(), Some("NAS"));
    }

    #[test]
    fn dot_variants_and_reserved_names_are_rejected() {
        for bad in [r"\\nas\docs\..", r"\\nas\docs\.. ", r"\\nas\docs\...", r"\\nas\docs\ ..", r"\\nas\docs\.. .", r"\\nas\CON", r"\\.. \docs", r"\\nas\docs\file.", r"\\nas\docs\a:b"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        assert!(parse(r"\\nas\docs\..hidden").is_some());
        assert!(parse(r"\\nas\C$").is_some(), "관리자 공유는 그대로");
    }

    #[test]
    fn crumbs_step_down_from_the_server() {
        let names: Vec<_> = parse(r"\\nas\docs\a").unwrap().crumbs().into_iter().map(|(n, p)| (n, p.to_string_lossy().into_owned())).collect();
        assert_eq!(
            names,
            vec![
                (r"\\nas".to_string(), r"\\nas".to_string()),
                ("docs".to_string(), r"\\nas\docs".to_string()),
                ("a".to_string(), r"\\nas\docs\a".to_string()),
            ]
        );
    }

    #[test]
    fn up_from_server_and_share_root() {
        assert_eq!(up(Path::new(r"\\up-nas")), Some(crate::mypc::path()));
        // 목록을 받은 서버의 공유 뿌리에서는 서버로, 아니면 내 PC로.
        assert_eq!(up(Path::new(r"\\up-none\docs")), Some(crate::mypc::path()));
        store("up-listed", vec![]);
        assert_eq!(up(Path::new(r"\\up-listed\docs")), Some(PathBuf::from(r"\\up-listed")));
        assert_eq!(up(Path::new(r"\\up-listed\docs\a")), None);
        assert_eq!(up(Path::new(r"C:\a")), None);
    }

    #[test]
    fn share_cache_ignores_case() {
        store("CacheHost", vec![Share { name: "a".into(), comment: String::new() }]);
        assert_eq!(cached("cachehost").map(|l| l.len()), Some(1));
        assert!(cached("nobody-here").is_none());
    }

    #[test]
    fn recent_list_is_most_recent_first_unique_and_capped() {
        let mut list = Vec::new();
        push_recent(&mut list, r"\\a\x");
        push_recent(&mut list, r"\\b");
        push_recent(&mut list, r"\\A\X\");
        push_recent(&mut list, "C:\\not-unc");
        assert_eq!(list, vec![r"\\A\X".to_string(), r"\\b".to_string()]);
        for n in 0..20 {
            push_recent(&mut list, &format!(r"\\host{n}"));
        }
        assert_eq!(list.len(), RECENT_MAX);
        assert_eq!(list[0], r"\\host19");
    }

    #[test]
    fn free_letter_counts_down_from_z() {
        assert_eq!(free_letter(&["C:\\".into(), "D:\\".into()]), Some('Z'));
        assert_eq!(free_letter(&["Z:\\".into(), "y:\\".into()]), Some('X'));
        let all: Vec<String> = ('D'..='Z').map(|c| format!("{c}:\\")).collect();
        assert_eq!(free_letter(&all), None);
    }

    #[test]
    fn credential_errors_are_recognised() {
        for code in [5, 86, 1219, 1244, 1326] {
            assert!(needs_credentials(code), "{code}");
        }
        for code in [2, 3, 53, 67, 1223, 1231] {
            assert!(!needs_credentials(code), "{code}");
        }
        assert!(!describe(53).is_empty());
        assert!(describe(99999).contains("99999"));
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_stubs_report_unsupported() {
        assert!(matches!(run(Job::Browse("nas".into())), Done::Shares(_, Err(ERROR_NOT_SUPPORTED))));
        assert!(matches!(run(Job::Unmap { letter: 'Z' }), Done::Unmapped { result: Err(ERROR_NOT_SUPPORTED), .. }));
    }
}
