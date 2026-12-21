//! NTFS 빠른 색인: 관리자 권한 도우미와 주고받기.
//!
//! 본 프로그램은 일반 권한으로 남는다. 색인할 때만 같은 실행 파일을 관리자 권한으로
//! 한 번 더 켜고(`--mft-scan <파이프>`), 도우미는 $MFT를 읽어 파이프로 목록을 보낸 뒤 끝난다.
//! 도우미는 볼륨을 읽기만 하고 파일을 만들지 않는다.
//!
//! 주고받는 형식은 줄 단위다.
//! - 요청: `home\t경로`, `extra\t경로`, `rule\t규칙`, `limit\t수`, `go`
//! - 응답: `f\t크기\t초\t나노초\t경로`, `skip\t드라이브`(NTFS가 아님), `done`
// Windows에서만 쓰는 모듈이라 그 밖에서는 안 쓰는 항목이 많다.
#![cfg_attr(not(windows), allow(dead_code))]

use std::io::{self, BufRead, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use crate::indexer::{self, IndexMsg};
use crate::ntfs;

pub const HELPER_ARG: &str = "--mft-scan";
const PIPE_PREFIX: &str = r"\\.\pipe\rs-alldir-mft-";

#[derive(Debug, Default, PartialEq)]
pub struct Request {
    pub home: PathBuf,
    pub extras: Vec<PathBuf>,
    pub rules: Vec<String>,
    pub limit: usize,
}

impl Request {
    fn write(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "home\t{}", self.home.display())?;
        for extra in &self.extras {
            writeln!(out, "extra\t{}", extra.display())?;
        }
        for rule in &self.rules {
            writeln!(out, "rule\t{rule}")?;
        }
        writeln!(out, "limit\t{}\ngo", self.limit)?;
        out.flush()
    }

    fn read(input: &mut impl BufRead) -> io::Result<Self> {
        let mut request = Request::default();
        for line in input.lines() {
            let line = line?;
            let (key, value) = line.split_once('\t').unwrap_or((&line, ""));
            match key {
                "home" => request.home = value.into(),
                "extra" => request.extras.push(value.into()),
                "rule" => request.rules.push(value.into()),
                "limit" => request.limit = value.parse().unwrap_or(0),
                "go" => return Ok(request),
                _ => {}
            }
        }
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

/// `C:\Users\me` → (`C:`, [`Users`, `me`]). 드라이브 글자로 시작하지 않으면 `None`.
fn split_root(root: &Path) -> Option<(String, Vec<String>)> {
    let mut parts = root.components();
    let Component::Prefix(prefix) = parts.next()? else { return None };
    let drive = prefix.as_os_str().to_str()?;
    let letter = drive.strip_prefix(r"\\?\").unwrap_or(drive);
    if letter.len() != 2 || !letter.ends_with(':') {
        return None;
    }
    let below = parts.filter(|c| !matches!(c, Component::RootDir)).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    Some((letter.to_string(), below))
}

/// 도우미가 하는 일. `open`은 드라이브(`C:`)의 볼륨을 연다.
/// 색인에 넣는 범위는 일반 색인(`indexer::start_indexing`)과 같다.
fn serve<R: Read + Seek>(request: &Request, open: impl Fn(&str) -> io::Result<R>, out: &mut impl Write) -> io::Result<()> {
    let mut volumes: Vec<(String, Option<ntfs::Volume>)> = Vec::new();
    let mut total = 0usize;
    let roots = std::iter::once((&request.home, 8, false)).chain(request.extras.iter().map(|r| (r, 12, true)));
    for (root, depth, is_drive) in roots {
        if total >= request.limit {
            break;
        }
        let found = split_root(root).and_then(|(drive, below)| {
            if !volumes.iter().any(|(d, _)| *d == drive) {
                let volume = open(&drive).and_then(|mut v| ntfs::read_volume(&mut v)).ok();
                volumes.push((drive.clone(), volume));
            }
            let volume = volumes.iter().find(|(d, _)| *d == drive)?.1.as_ref()?;
            Some((volume, volume.find(&below)?))
        });
        let Some((volume, dir)) = found else {
            writeln!(out, "skip\t{}", root.display())?;
            continue;
        };
        let mut failed = None;
        let mut emit = |path: &Path, size: u64, mtime: (u64, u32)| -> io::Result<()> {
            let text = path.to_string_lossy();
            // 줄과 칸을 깨는 이름은 Windows에서 만들 수 없는 이름이다.
            if text.contains(['\t', '\n', '\r']) {
                return Ok(());
            }
            writeln!(out, "f\t{size}\t{}\t{}\t{text}", mtime.0, mtime.1)
        };
        // 일반 색인처럼 시작 폴더 자신도 넣는다.
        emit(root, 0, (0, 0))?;
        total += 1;
        volume.walk(dir, &mut |names, node| {
            if total >= request.limit {
                return None;
            }
            let name = names.last().copied().unwrap_or("");
            let mut path = root.clone();
            path.extend(names);
            if indexer::excluded(&request.rules, root, &path) {
                return Some(false);
            }
            if node.is_dir {
                let system = is_drive && names.len() == 1 && name.eq_ignore_ascii_case("Windows");
                if indexer::should_skip(name) || system || (is_drive && path.as_os_str().eq_ignore_ascii_case(request.home.as_os_str())) {
                    return Some(false);
                }
            }
            if let Err(e) = emit(&path, if node.is_dir { 0 } else { node.size }, node.mtime) {
                failed = Some(e);
                return None;
            }
            total += 1;
            Some(names.len() < depth)
        });
        if let Some(e) = failed {
            return Err(e);
        }
    }
    writeln!(out, "done")?;
    out.flush()
}

/// 도우미의 응답을 색인 메시지로 보낸다. (보낸 수, 일반 방식으로 읽어야 하는 곳)을 돌려준다.
/// `done`을 못 받으면 오류다.
fn receive(input: &mut impl BufRead, tx: &Sender<IndexMsg>) -> io::Result<(usize, Vec<PathBuf>)> {
    let (mut total, mut skipped) = (0, Vec::new());
    let mut batch = Vec::with_capacity(512);
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let text = line.trim_end_matches('\n');
        if text == "done" {
            break;
        }
        if let Some(root) = text.strip_prefix("skip\t") {
            skipped.push(PathBuf::from(root));
            continue;
        }
        let mut fields = text.splitn(5, '\t');
        let parsed = (|| {
            (fields.next()? == "f").then_some(())?;
            let size = fields.next()?.parse().ok()?;
            let secs = fields.next()?.parse().ok()?;
            let nanos = fields.next()?.parse().ok()?;
            Some((Arc::<Path>::from(Path::new(fields.next()?)), (size, secs, nanos)))
        })();
        let Some(item) = parsed else { continue };
        batch.push(item);
        total += 1;
        if batch.len() >= 512 && tx.send(IndexMsg::Batch(std::mem::take(&mut batch))).is_err() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
    }
    if !batch.is_empty() {
        let _ = tx.send(IndexMsg::Batch(batch));
    }
    Ok((total, skipped))
}

/// `--mft-scan`으로 켜졌을 때의 전체 동작. 도우미가 아니면 `false`.
pub fn run_helper_if_asked() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(HELPER_ARG) {
        return false;
    }
    // 우리 파이프 말고는 열지 않는다: 관리자 권한으로 아무 파일에나 쓰게 만들 수 없도록.
    if let Some(name) = args.next().filter(|n| n.starts_with(PIPE_PREFIX)) {
        let _ = helper(&name);
    }
    true
}

#[cfg(windows)]
fn helper(pipe: &str) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    // 파이프를 만든 쪽이 이 관리자 권한을 흉내 내지 못하게 한다.
    const SECURITY_SQOS_PRESENT: u32 = 0x0010_0000;
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    let pipe = std::fs::OpenOptions::new().read(true).write(true).custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION).open(pipe)?;
    let request = Request::read(&mut io::BufReader::new(&pipe))?;
    let mut out = io::BufWriter::with_capacity(64 * 1024, &pipe);
    serve(&request, |drive| std::fs::File::open(format!(r"\\.\{drive}")), &mut out)
}

#[cfg(not(windows))]
fn helper(_: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// 도우미를 관리자 권한으로 켜고 목록을 받는다. 사용자가 권한 확인을 거절하면 오류.
#[cfg(windows)]
pub fn scan(request: &Request, tx: &Sender<IndexMsg>) -> io::Result<(usize, Vec<PathBuf>)> {
    scan_with(&std::env::current_exe()?, windows::core::w!("runas"), request, tx)
}

#[cfg(windows)]
fn scan_with(exe: &Path, verb: windows::core::PCWSTR, request: &Request, tx: &Sender<IndexMsg>) -> io::Result<(usize, Vec<PathBuf>)> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE, WAIT_TIMEOUT};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, SetNamedPipeHandleState, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
    use windows::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let name = format!("{PIPE_PREFIX}{}-{nanos:x}", std::process::id());
    let wide = HSTRING::from(&name);
    // SAFETY: 이름은 살아 있는 문자열이고, 받은 핸들은 바로 OwnedHandle이 닫는다.
    unsafe {
        let raw = CreateNamedPipeW(&wide, PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 64 * 1024, 64 * 1024, 0, None);
        if raw.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        let pipe = OwnedHandle::from_raw_handle(raw.0);

        let exe = HSTRING::from(exe.as_os_str());
        let parameters = HSTRING::from(format!("{HELPER_ARG} {name}"));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: verb,
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(parameters.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut info).map_err(io::Error::other)?;
        if info.hProcess.is_invalid() {
            return Err(io::Error::other("helper did not start"));
        }
        let process = OwnedHandle::from_raw_handle(info.hProcess.0);
        let process = HANDLE(process.as_raw_handle());

        // 도우미가 접속하기 전에 죽으면 영원히 기다리지 않게 돌아가며 확인한다.
        let started = std::time::Instant::now();
        loop {
            match ConnectNamedPipe(raw, None) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => break,
                Err(_) => {}
            }
            if WaitForSingleObject(process, 20) != WAIT_TIMEOUT || started.elapsed().as_secs() > 60 {
                return Err(io::Error::other("helper did not connect"));
            }
        }
        // 다른 프로세스가 끼어들어 가짜 목록을 보내지 못하게 한다.
        let mut client = 0;
        GetNamedPipeClientProcessId(raw, &mut client).map_err(io::Error::other)?;
        if client != GetProcessId(process) {
            return Err(io::Error::other("unexpected pipe client"));
        }
        SetNamedPipeHandleState(raw, Some(&PIPE_WAIT), None, None).map_err(io::Error::other)?;

        let _ = tx.send(IndexMsg::ScanStarted);
        let file = std::fs::File::from(pipe);
        request.write(&mut &file)?;
        receive(&mut io::BufReader::with_capacity(64 * 1024, &file), tx)
    }
}

#[cfg(not(windows))]
pub fn scan(_: &Request, _: &Sender<IndexMsg>) -> io::Result<(usize, Vec<PathBuf>)> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntfs::tests::{image, Spec};

    fn answer(request: &Request, files: &'static [Spec]) -> (usize, Vec<PathBuf>, Vec<(String, u64)>) {
        let mut out = Vec::new();
        let open = |drive: &str| {
            if drive == "C:" {
                Ok(image(files, vec![]))
            } else {
                Err(io::Error::from(io::ErrorKind::PermissionDenied))
            }
        };
        serve(request, open, &mut out).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (total, skipped) = receive(&mut out.as_slice(), &tx).unwrap();
        drop(tx);
        let mut got = Vec::new();
        for msg in rx {
            if let IndexMsg::Batch(items) = msg {
                got.extend(items.into_iter().map(|(p, meta)| (p.display().to_string(), meta.0)));
            }
        }
        got.sort();
        (total, skipped, got)
    }

    const FILES: &[Spec] = &[
        (30, 5, "Users", true, 0),
        (31, 30, "me", true, 0),
        (32, 31, "a.txt", false, 7),
        (33, 31, "node_modules", true, 0),
        (34, 33, "x.js", false, 1),
        (35, 31, "secret", true, 0),
        (36, 35, "y.txt", false, 1),
        (37, 5, "Windows", true, 0),
        (38, 37, "z.dll", false, 1),
        (39, 5, "data", true, 0),
    ];

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn home_and_drives_are_listed_with_the_same_rules_as_the_ordinary_index() {
        let request = Request { home: r"C:\users\ME".into(), extras: vec![r"C:\".into(), r"E:\".into()], rules: vec!["secret".into()], limit: 100 };
        let (total, skipped, got) = answer(&request, FILES);
        let want = [(r"C:\", 0), (r"C:\Users", 0), (r"C:\data", 0), (r"C:\users\ME", 0), (r"C:\users\ME\a.txt", 7)];
        assert_eq!(got, want.map(|(p, s)| (p.to_string(), s)));
        assert_eq!(total, got.len());
        assert_eq!(skipped, vec![PathBuf::from(r"E:\")], "읽지 못한 드라이브는 일반 방식으로");
    }

    #[test]
    #[cfg(windows)] // 윈도우 경로·API를 쓴다
    fn the_limit_stops_the_list_and_a_cut_answer_is_an_error() {
        let request = Request { home: r"C:\Users".into(), limit: 2, ..Default::default() };
        assert_eq!(answer(&request, FILES).0, 2);
        let (tx, _rx) = std::sync::mpsc::channel();
        assert!(receive(&mut "f\t1\t2\t3\tC:\\a\n".as_bytes(), &tx).is_err());
    }

    /// 권한 확인 창 없이 실제 실행 파일과 파이프로 주고받는지 본다. 일반 권한이라 볼륨은
    /// 못 열고 모두 `skip`이 온다. `RS_ALLDIR_EXE=빌드한 exe`로 따로 돌린다.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_real_helper_answers_over_the_pipe() {
        let exe = PathBuf::from(std::env::var_os("RS_ALLDIR_EXE").expect("RS_ALLDIR_EXE"));
        let request = Request { home: r"C:\Users".into(), extras: vec![r"C:\".into()], rules: vec![], limit: 10 };
        let (tx, _rx) = std::sync::mpsc::channel();
        let (total, skipped) = scan_with(&exe, windows::core::w!("open"), &request, &tx).unwrap();
        assert_eq!((total, skipped), (0, vec![PathBuf::from(r"C:\Users"), PathBuf::from(r"C:\")]));
    }

    #[test]
    fn a_request_arrives_as_it_was_written() {
        let request = Request { home: r"C:\Users\me".into(), extras: vec![r"D:\".into()], rules: vec!["backup".into()], limit: 60 };
        let mut wire = Vec::new();
        request.write(&mut wire).unwrap();
        assert_eq!(Request::read(&mut wire.as_slice()).unwrap(), request);
    }
}
