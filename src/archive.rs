//! 압축 파일(zip, cbz, 7z, cb7) 열기/목록/읽기/풀기/만들기.
//!
//! 0.17 `archive.rs`를 참고해 7z와 암호(zip AES·전통 방식, 7z AES-256)를 지원한다.
//! `inner`는 압축 파일 안의 경로로, 구분자는 '/'이고 맨 위는 빈 문자열이다.
//!
//! 암호가 걸린 파일은 `*_pw` 함수에 암호를 넘긴다. 암호가 없거나 틀리면
//! 오류 문자열이 [`PW_REQUIRED`] / [`PW_WRONG`] 중 하나이므로,
//! 화면 쪽은 [`is_password_error`]로 보고 암호 입력창을 띄우면 된다.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 암호가 필요할 때의 오류 문구 (화면에 그대로 보인다).
pub const PW_REQUIRED: &str = "암호가 필요합니다";
/// 암호가 틀렸을 때의 오류 문구.
pub const PW_WRONG: &str = "암호가 틀렸습니다";

/// 오류가 암호 문제인지 (암호 입력창을 띄워야 하는지).
pub fn is_password_error(e: &str) -> bool {
    e == crate::lang::tx(PW_REQUIRED) || e == crate::lang::tx(PW_WRONG)
}

/// 압축 파일 안의 항목 하나 (`list`가 돌려주는 바로 아래 자식).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub is_dir: bool,
    /// 파일 크기 (폴더면 0).
    pub size: u64,
    /// 암호가 걸린 항목인지 (폴더면 그 아래에 암호 항목이 있을 때 true).
    pub encrypted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Zip,
    SevenZ,
}

fn kind_of(path: &Path) -> Option<Kind> {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("zip") | Some("cbz") => Some(Kind::Zip),
        Some("7z") | Some("cb7") => Some(Kind::SevenZ),
        _ => None,
    }
}

/// 읽을 수 있는 압축 파일 형식인지 (확장자 zip/cbz/7z/cb7만 본다).
pub fn is_archive(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// 7z 계열(7z/cb7)인지.
pub fn is_sevenz(path: &Path) -> bool {
    kind_of(path) == Some(Kind::SevenZ)
}

/// zip 계열(zip/cbz)인지.
pub fn is_zip(path: &Path) -> bool {
    kind_of(path) == Some(Kind::Zip)
}

/// 압축 파일 안의 이름(바이트)을 글자로 바꾼다. UTF-8이 아니면 한글 윈도우의 CP949로 읽는다.
/// (encoding_rs의 EUC-KR 디코더는 WHATWG 규격상 CP949 확장까지 포함한다.)
pub fn decode_name(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(raw).0.into_owned(),
    }
}

/// 사용자가 준 `inner`를 정리한다 ('\\'→'/', 빈 조각·'.' 제거). '..'가 있으면 거절.
fn clean_inner(inner: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    for part in inner.replace('\\', "/").split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(tf!("잘못된 압축 내부 경로: {inner}"; inner)),
            _ => parts.push(part.to_string()),
        }
    }
    Ok(parts.join("/"))
}

/// 압축 항목 이름이 안전한 상대 경로인지 검사하고 정리한다.
/// 상위 폴더로 나가거나(`..`) 절대 경로·드라이브(`C:`)·ADS(`:`)인 이름은 None으로 걸러낸다.
fn safe_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.contains('\0') {
        return None;
    }
    let comps: Vec<&str> = name.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    if comps.is_empty() || comps.iter().any(|c| *c == ".." || c.contains(':')) {
        return None;
    }
    Some(comps.join("/"))
}

struct Raw {
    idx: usize,
    /// 정리된 경로 ('/' 구분, 앞뒤 슬래시 없음).
    path: String,
    is_dir: bool,
    size: u64,
    encrypted: bool,
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>, String> {
    let f = File::open(path).map_err(|e| tf!("압축 파일을 열 수 없습니다: {e}"; e))?;
    zip::ZipArchive::new(f).map_err(|e| tf!("올바른 zip 파일이 아닙니다: {e}"; e))
}

/// 7z 오류를 화면 문구로 바꾼다. 암호 항목을 읽다 난 오류는 암호 문제로 본다.
fn sz_err(e: sevenz_rust2::Error, pw: Option<&str>, encrypted: bool) -> String {
    use sevenz_rust2::Error;
    match e {
        Error::PasswordRequired => crate::lang::tx(PW_REQUIRED).to_string(),
        Error::MaybeBadPassword(_) => {
            crate::lang::tx(if pw.is_some() { PW_WRONG } else { PW_REQUIRED }).to_string()
        }
        // 암호가 맞으면 체크섬이 깨질 일이 거의 없어, 암호 항목이면 틀린 암호로 본다.
        Error::ChecksumVerificationFailed if encrypted => {
            crate::lang::tx(if pw.is_some() { PW_WRONG } else { PW_REQUIRED }).to_string()
        }
        other => tf!("7z 파일을 읽을 수 없습니다: {other}"; other),
    }
}

fn open_7z(path: &Path, pw: Option<&str>) -> Result<sevenz_rust2::ArchiveReader<File>, String> {
    let password = sevenz_rust2::Password::from(pw.unwrap_or(""));
    // 헤더까지 암호화된 7z는 여는 단계에서 암호가 확인된다.
    sevenz_rust2::ArchiveReader::open(path, password).map_err(|e| sz_err(e, pw, true))
}

/// 안전 검사를 통과한 항목 목록. 위험한 이름의 항목은 조용히 빠진다.
/// 헤더가 암호화된 7z는 암호가 맞아야 목록을 읽을 수 있다.
fn scan(path: &Path, pw: Option<&str>) -> Result<Vec<Raw>, String> {
    match kind_of(path) {
        Some(Kind::SevenZ) => {
            let reader = open_7z(path, pw)?;
            let ar = reader.archive();
            let mut out = Vec::new();
            for (idx, f) in ar.files.iter().enumerate() {
                let Some(p) = safe_path(f.name()) else { continue };
                out.push(Raw {
                    idx,
                    path: p,
                    is_dir: f.is_directory(),
                    size: f.size(),
                    encrypted: ar.is_file_encrypted(idx),
                });
            }
            Ok(out)
        }
        _ => {
            let mut ar = open_zip(path)?;
            let mut out = Vec::new();
            for idx in 0..ar.len() {
                let Ok(f) = ar.by_index_raw(idx) else { continue };
                let name = decode_name(f.name_raw());
                let Some(p) = safe_path(&name) else { continue };
                let is_dir = f.is_dir() || name.ends_with('/') || name.ends_with('\\');
                out.push(Raw { idx, path: p, is_dir, size: f.size(), encrypted: f.encrypted() });
            }
            Ok(out)
        }
    }
}

/// 이 압축 파일을 열려면 암호가 필요한지 (암호 없이 헤더만 보고 판단한다).
/// 파일이 없거나 깨졌으면 false다. 암호 항목이 하나라도 있으면 true다.
pub fn needs_password(path: &Path) -> bool {
    match kind_of(path) {
        Some(Kind::SevenZ) => {
            let password = sevenz_rust2::Password::from("");
            match sevenz_rust2::ArchiveReader::open(path, password) {
                Ok(reader) => {
                    let ar = reader.archive();
                    ar.files.iter().enumerate().any(|(idx, f)| !f.is_directory() && ar.is_file_encrypted(idx))
                }
                // 헤더까지 암호화돼 암호 없이는 목록조차 못 읽는 경우.
                Err(sevenz_rust2::Error::PasswordRequired)
                | Err(sevenz_rust2::Error::MaybeBadPassword(_)) => true,
                Err(_) => false,
            }
        }
        Some(Kind::Zip) => match open_zip(path) {
            Ok(mut ar) => (0..ar.len()).any(|idx| {
                ar.by_index_raw(idx).map(|f| f.encrypted() && !f.is_dir()).unwrap_or(false)
            }),
            Err(_) => false,
        },
        None => false,
    }
}

/// 고른 항목들의 내용을 차례로 `sink`에 넘긴다.
/// 암호 항목이 있는데 암호가 없으면 아무것도 읽지 않고 [`PW_REQUIRED`]를 돌려준다.
/// `sink`가 압축 해제 중 오류를 만나면, 암호 항목인 경우 [`PW_WRONG`]으로 바꿔 돌려줘야 한다
/// (아래 `read_pw`/`extract_to_pw`가 그렇게 한다).
fn visit(
    path: &Path,
    raws: &[Raw],
    pw: Option<&str>,
    pick: &dyn Fn(&Raw) -> bool,
    sink: &mut dyn FnMut(&Raw, &mut dyn Read) -> Result<(), String>,
) -> Result<(), String> {
    let wanted: Vec<&Raw> = raws.iter().filter(|r| !r.is_dir && pick(r)).collect();
    if wanted.is_empty() {
        return Ok(());
    }
    if pw.is_none() && wanted.iter().any(|r| r.encrypted) {
        return Err(crate::lang::tx(PW_REQUIRED).to_string());
    }
    match kind_of(path) {
        Some(Kind::SevenZ) => {
            let mut reader = open_7z(path, pw)?;
            // 7z는 항목을 순서대로만 풀 수 있어 이름으로 짝을 찾는다 (같은 이름은 순서대로).
            let mut queues: HashMap<&str, VecDeque<&Raw>> = HashMap::new();
            for r in &wanted {
                queues.entry(r.path.as_str()).or_default().push_back(r);
            }
            let encrypted_any = wanted.iter().any(|r| r.encrypted);
            let mut remaining = wanted.len();
            let mut failure: Option<String> = None;
            let res = reader.for_each_entries_with_decision(|entry, rd| {
                use sevenz_rust2::EntryDecision;
                if failure.is_some() || remaining == 0 {
                    return Ok(EntryDecision::Stop);
                }
                let Some(p) = safe_path(entry.name()) else {
                    return Ok(EntryDecision::Continue);
                };
                let Some(raw) = queues.get_mut(p.as_str()).and_then(|q| q.pop_front()) else {
                    // 고르지 않은 항목도 솔리드 블록에서는 지나가며 풀어야 한다.
                    return Ok(EntryDecision::Continue);
                };
                match sink(raw, rd) {
                    Ok(()) => {
                        remaining -= 1;
                        Ok(if remaining == 0 { EntryDecision::Stop } else { EntryDecision::Continue })
                    }
                    Err(e) => {
                        failure = Some(e);
                        Ok(EntryDecision::Stop)
                    }
                }
            });
            if let Some(e) = failure {
                return Err(e);
            }
            res.map_err(|e| sz_err(e, pw, encrypted_any))?;
            if remaining > 0 {
                return Err(crate::lang::tx("압축 파일 안에서 항목을 찾지 못했습니다").to_string());
            }
            Ok(())
        }
        _ => {
            let mut ar = open_zip(path)?;
            for r in wanted {
                // AES와 전통 방식(ZipCrypto) 모두 by_index_decrypt가 푼다.
                let opened = if r.encrypted {
                    ar.by_index_decrypt(r.idx, pw.unwrap_or("").as_bytes())
                } else {
                    ar.by_index(r.idx)
                };
                let mut f = match opened {
                    Ok(f) => f,
                    Err(zip::result::ZipError::InvalidPassword) => {
                        return Err(crate::lang::tx(PW_WRONG).to_string());
                    }
                    Err(e) => return Err(tf!("읽기 실패: {e}"; e)),
                };
                sink(r, &mut f)?;
            }
            Ok(())
        }
    }
}

/// 암호 확인 때 첫 암호 항목에서 풀어 보는 최대 바이트 수.
/// 항목이 이보다 작으면 끝까지 읽어 체크섬·인증 코드까지 확인된다.
const GATE_LIMIT: u64 = 1_000_000;

/// 한 번 맞은 암호는 다시 확인하지 않는다 (폴더를 옮길 때마다 풀어 보지 않게).
/// 암호 자체가 아니라 지문만 메모리에 둔다.
fn verified() -> &'static Mutex<HashSet<(PathBuf, u64, std::time::SystemTime, u64)>> {
    static V: OnceLock<Mutex<HashSet<(PathBuf, u64, std::time::SystemTime, u64)>>> = OnceLock::new();
    V.get_or_init(|| Mutex::new(HashSet::new()))
}

fn pw_fingerprint(pw: &str) -> u64 {
    // FNV-1a. 캐시 키용이라 암호학적으로 강할 필요는 없다.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in pw.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// 암호 항목이 있으면 암호가 맞는지 확인한다 (목록을 보여 주기 전에 묻기 위해서).
fn gate(path: &Path, raws: &[Raw], pw: Option<&str>) -> Result<(), String> {
    let Some(first) = raws.iter().find(|r| r.encrypted && !r.is_dir) else {
        return Ok(());
    };
    let Some(pw) = pw else {
        return Err(crate::lang::tx(PW_REQUIRED).to_string());
    };
    let key = std::fs::metadata(path)
        .ok()
        .and_then(|m| Some((path.to_path_buf(), m.len(), m.modified().ok()?, pw_fingerprint(pw))));
    if let Some(key) = &key {
        if verified().lock().unwrap().contains(key) {
            return Ok(());
        }
    }
    let result = match kind_of(path) {
        Some(Kind::SevenZ) => {
            let enc_paths: HashSet<&str> =
                raws.iter().filter(|r| r.encrypted && !r.is_dir).map(|r| r.path.as_str()).collect();
            let mut reader = open_7z(path, Some(pw))?;
            let mut checked = false;
            let mut failure: Option<String> = None;
            let res = reader.for_each_entries_with_decision(|entry, rd| {
                use sevenz_rust2::EntryDecision;
                if checked || failure.is_some() {
                    return Ok(EntryDecision::Stop);
                }
                let Some(p) = safe_path(entry.name()) else {
                    return Ok(EntryDecision::Continue);
                };
                if !enc_paths.contains(p.as_str()) {
                    // 암호 없는 블록은 통째로 건너뛴다 (암호는 블록 단위로 걸린다).
                    return Ok(EntryDecision::SkipBlock);
                }
                match std::io::copy(&mut rd.take(GATE_LIMIT), &mut std::io::sink()) {
                    Ok(n) => {
                        checked = true;
                        // 끝까지 읽었으면 Continue로 체크섬까지 확인받고 다음 항목에서 멈춘다.
                        Ok(if n < GATE_LIMIT { EntryDecision::Continue } else { EntryDecision::Stop })
                    }
                    Err(_) => {
                        failure = Some(crate::lang::tx(PW_WRONG).to_string());
                        Ok(EntryDecision::Stop)
                    }
                }
            });
            if let Some(e) = failure {
                Err(e)
            } else {
                res.map_err(|e| sz_err(e, Some(pw), true))
            }
        }
        _ => {
            let mut ar = open_zip(path)?;
            let mut f = match ar.by_index_decrypt(first.idx, pw.as_bytes()) {
                Ok(f) => f,
                Err(zip::result::ZipError::InvalidPassword) => return Err(crate::lang::tx(PW_WRONG).to_string()),
                Err(e) => return Err(tf!("읽기 실패: {e}"; e)),
            };
            let copied = std::io::copy(&mut f.by_ref().take(GATE_LIMIT), &mut std::io::sink());
            copied.map(|_| ()).map_err(|_| crate::lang::tx(PW_WRONG).to_string())
        }
    };
    if result.is_ok() {
        if let Some(key) = key {
            let mut v = verified().lock().unwrap();
            if v.len() >= 64 {
                v.clear();
            }
            v.insert(key);
        }
    }
    result
}

/// `inner` 폴더 바로 아래의 항목들 (폴더 먼저, 이름순).
/// 폴더 항목이 따로 없어도 파일 경로에서 폴더를 알아낸다.
/// 암호 항목이 있으면 암호까지 확인하므로, 암호가 없거나 틀리면
/// [`PW_REQUIRED`] / [`PW_WRONG`] 오류가 난다.
pub fn list_pw(path: &Path, inner: &str, pw: Option<&str>) -> Result<Vec<Item>, String> {
    let inner = clean_inner(inner)?;
    let raws = scan(path, pw)?;
    gate(path, &raws, pw)?;
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    // 윈도우처럼 대소문자만 다른 이름은 하나로 합친다.
    let mut map: BTreeMap<String, Item> = BTreeMap::new();
    for e in &raws {
        let Some(rest) = e.path.strip_prefix(prefix.as_str()) else { continue };
        if rest.is_empty() {
            continue;
        }
        let (child, more) = match rest.split_once('/') {
            Some((c, _)) => (c, true),
            None => (rest, false),
        };
        let is_dir = more || e.is_dir;
        let item = Item {
            name: child.to_string(),
            is_dir,
            size: if is_dir { 0 } else { e.size },
            encrypted: e.encrypted,
        };
        map.entry(child.to_lowercase())
            .and_modify(|old| {
                if is_dir {
                    old.is_dir = true;
                    old.size = 0;
                }
                old.encrypted = old.encrypted || e.encrypted;
            })
            .or_insert(item);
    }
    let mut items: Vec<Item> = map.into_values().collect();
    items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(items)
}

/// 암호 없는 압축 파일의 목록. 암호가 걸려 있으면 [`PW_REQUIRED`] 오류가 난다.
pub fn list(path: &Path, inner: &str) -> Result<Vec<Item>, String> {
    list_pw(path, inner, None)
}

/// 파일 하나의 내용을 읽는다. `max` 바이트보다 크면 거절한다 (메모리 보호).
pub fn read_pw(path: &Path, inner: &str, max: u64, pw: Option<&str>) -> Result<Vec<u8>, String> {
    let inner = clean_inner(inner)?;
    let raws = scan(path, pw)?;
    let Some(e) = raws.iter().find(|e| e.path == inner && !e.is_dir) else {
        return Err(tf!("압축 파일 안에 없습니다: {inner}"; inner));
    };
    if e.size > max {
        return Err(tf!("파일이 너무 큽니다 ({} MB 넘음)", max / 1_000_000));
    }
    let mut buf = Vec::new();
    let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
        rd.take(max + 1).read_to_end(&mut buf).map(|_| ()).map_err(|err| {
            if r.encrypted {
                crate::lang::tx(PW_WRONG).to_string()
            } else {
                tf!("압축 해제 실패: {err}"; err)
            }
        })
    };
    visit(path, &raws, pw, &|r| r.path == inner, &mut sink)?;
    if buf.len() as u64 > max {
        return Err(crate::lang::tx("파일이 너무 큽니다").to_string());
    }
    Ok(buf)
}

/// 암호 없는 압축 파일에서 파일 하나를 읽는다.
pub fn read(path: &Path, inner: &str, max: u64) -> Result<Vec<u8>, String> {
    read_pw(path, inner, max, None)
}

/// 이름이 겹치면 "이름 (1).확장자" 식으로 빈 이름을 찾는다.
fn resolve_conflict(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(file_name);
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

/// 압축 파일 안의 파일/폴더를 `dest_dir`에 푼다 (이름이 겹치면 자동으로 새 이름).
/// `inner`가 비면 전체를 압축 파일 이름의 폴더로 푼다. 풀린 최종 경로를 돌려준다.
/// 실패하면 만들다 만 파일·폴더는 지운다. 위험한 이름의 항목은 건너뛴다.
pub fn extract_to_pw(path: &Path, inner: &str, dest_dir: &Path, pw: Option<&str>) -> Result<PathBuf, String> {
    let inner = clean_inner(inner)?;
    let raws = scan(path, pw)?;
    let is_file = raws.iter().any(|e| e.path == inner && !e.is_dir);
    let name = match inner.rsplit('/').next() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| crate::lang::tx("압축풀기").into()),
    };
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    if !is_file && !inner.is_empty() && !raws.iter().any(|e| e.path == inner || e.path.starts_with(prefix.as_str())) {
        return Err(tf!("압축 파일 안에 없습니다: {inner}"; inner));
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
    let dest = resolve_conflict(dest_dir, &name);

    let result = (|| -> Result<(), String> {
        if !is_file {
            std::fs::create_dir_all(&dest).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
            // 빈 폴더도 살린다.
            for e in raws.iter().filter(|e| e.is_dir && e.path.starts_with(prefix.as_str())) {
                let rel = &e.path[prefix.len()..];
                if !rel.is_empty() {
                    let t = rel.split('/').fold(dest.clone(), |p, c| p.join(c));
                    std::fs::create_dir_all(t).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
                }
            }
        }
        let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
            let target = if is_file {
                dest.clone()
            } else {
                let rel = &r.path[prefix.len()..];
                let t = rel.split('/').fold(dest.clone(), |p, c| p.join(c));
                if let Some(parent) = t.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
                }
                t
            };
            let mut out = File::create(&target).map_err(|e| tf!("파일 만들기 실패: {e}"; e))?;
            // 읽는 쪽 오류(암호 틀림·깨진 압축)와 쓰는 쪽 오류(디스크)를 나눠 본다.
            let mut buf = [0u8; 65_536];
            loop {
                let n = rd.read(&mut buf).map_err(|e| {
                    if r.encrypted {
                        crate::lang::tx(PW_WRONG).to_string()
                    } else {
                        tf!("압축 해제 실패: {e}"; e)
                    }
                })?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).map_err(|e| tf!("파일 쓰기 실패: {e}"; e))?;
            }
            Ok(())
        };
        visit(
            path,
            &raws,
            pw,
            &|r| if is_file { r.path == inner } else { r.path.starts_with(prefix.as_str()) },
            &mut sink,
        )
    })();
    match result {
        Ok(()) => Ok(dest),
        Err(e) => {
            if is_file {
                let _ = std::fs::remove_file(&dest);
            } else {
                let _ = std::fs::remove_dir_all(&dest);
            }
            Err(e)
        }
    }
}

/// 암호 없는 압축 파일을 푼다.
pub fn extract_to(path: &Path, inner: &str, dest_dir: &Path) -> Result<PathBuf, String> {
    extract_to_pw(path, inner, dest_dir, None)
}

/// 고른 파일·폴더를 `dest` zip 하나로 묶는다. 폴더는 재귀로 넣고,
/// 항목 이름은 각 원본의 부모 폴더 기준 상대 경로다. 링크는 따라가지 않는다.
/// 이미 있는 `dest`는 덮어쓰지 않고, 실패하면 만들다 만 zip을 지운다.
/// zip에 파일을 더한다. 사본에 쓴 다음 바꿔치기해서, 중간에 실패해도 원본은 그대로다.
/// 같은 이름이 있으면 번호를 붙여 둘 다 둔다. 암호가 걸린 압축 파일은 받지 않는다. 폴더는 건너뛴다.
pub fn add_to_zip(zip_path: &Path, files: &[PathBuf]) -> Result<usize, String> {
    let fail = |e: String| tf!("압축 파일에 넣지 못했습니다: {e}"; e);
    let mut names = HashSet::new();
    {
        let file = File::open(zip_path).map_err(|e| fail(e.to_string()))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| fail(e.to_string()))?;
        for i in 0..archive.len() {
            let entry = archive.by_index_raw(i).map_err(|e| fail(e.to_string()))?;
            if entry.encrypted() {
                return Err(crate::lang::tx("암호가 걸린 압축 파일에는 넣을 수 없습니다.").into());
            }
            names.insert(decode_name(entry.name_raw()).to_lowercase());
        }
    }
    let mut temp = zip_path.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    if temp.exists() {
        return Err(fail(tf!("임시 파일이 남아 있습니다: {}", temp.display())));
    }
    let written = (|| -> Result<usize, String> {
        std::fs::copy(zip_path, &temp).map_err(|e| e.to_string())?;
        let file = std::fs::OpenOptions::new().read(true).write(true).open(&temp).map_err(|e| e.to_string())?;
        let mut writer = zip::ZipWriter::new_append(file).map_err(|e| e.to_string())?;
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut added = 0;
        for source in files {
            if source == zip_path || source == &temp || source.is_dir() {
                continue;
            }
            let original = source.file_name().ok_or_else(|| source.display().to_string())?.to_string_lossy().into_owned();
            let parts = Path::new(&original);
            let stem = parts.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = parts.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
            let mut name = original.clone();
            let mut n = 2;
            while !names.insert(name.to_lowercase()) {
                name = format!("{stem} ({n}){ext}");
                n += 1;
            }
            let mut input = File::open(source).map_err(|e| e.to_string())?;
            writer.start_file(name, options).map_err(|e| e.to_string())?;
            std::io::copy(&mut input, &mut writer).map_err(|e| e.to_string())?;
            added += 1;
        }
        writer.finish().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())?;
        std::fs::rename(&temp, zip_path).map_err(|e| e.to_string())?;
        Ok(added)
    })();
    written.map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        fail(e)
    })
}

pub fn create_zip(sources: &[PathBuf], dest: &Path) -> Result<(), String> {
    if sources.is_empty() {
        return Err(crate::lang::tx("압축할 파일이 없습니다").to_string());
    }
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| tf!("zip 파일을 만들 수 없습니다: {e}"; e))?;
    let dest_abs = std::fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());

    let written = (|| -> Result<(), String> {
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        for source in sources {
            let base = source.parent().unwrap_or_else(|| Path::new(""));
            add_path(&mut zip, source, base, &dest_abs, options)?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    match written {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(dest);
            Err(tf!("압축하지 못했습니다: {e}"; e))
        }
    }
}

fn add_path(
    zip: &mut zip::ZipWriter<File>,
    path: &Path,
    base: &Path,
    dest_abs: &Path,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Ok(()); // 링크(정션 포함)는 따라가지 않는다.
    }
    // 만드는 중인 zip 자신이 원본 폴더 안에 있으면 넣지 않는다.
    if std::fs::canonicalize(path).map(|p| p == dest_abs).unwrap_or(false) {
        return Ok(());
    }
    let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
    let name = rel.to_string_lossy().replace('\\', "/");
    if meta.is_dir() {
        if !name.is_empty() {
            zip.add_directory(&name, options).map_err(|e| e.to_string())?;
        }
        let mut children: Vec<PathBuf> = std::fs::read_dir(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .map(|e| e.map(|e| e.path()).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        children.sort();
        for child in children {
            add_path(zip, &child, base, dest_abs, options)?;
        }
    } else if meta.is_file() {
        zip.start_file(&name, options).map_err(|e| e.to_string())?;
        let mut input = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        std::io::copy(&mut input, zip).map_err(|e| e.to_string())?;
        zip.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod add_tests {
    use super::*;

    #[test]
    fn adding_keeps_old_entries_and_numbers_duplicates() {
        let d = std::env::temp_dir().join(format!("rsg-addzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "one").unwrap();
        let zip = d.join("p.zip");
        create_zip(&[d.join("a.txt")], &zip).unwrap();
        assert_eq!(add_to_zip(&zip, &[d.join("a.txt")]).unwrap(), 1);
        let names: Vec<String> = list_pw(&zip, "", None).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&"a (2).txt".to_string()), "{names:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rsalldir-gpui-arc-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            if name.ends_with('/') {
                w.add_directory(*name, opt).unwrap();
            } else {
                w.start_file(*name, opt).unwrap();
                w.write_all(data).unwrap();
            }
        }
        w.finish().unwrap();
    }

    fn make_zip_aes(path: &Path, entries: &[(&str, &[u8])], pw: &str) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            let opt = zip::write::SimpleFileOptions::default()
                .with_aes_encryption(zip::AesMode::Aes256, pw);
            w.start_file(*name, opt).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    fn make_zip_traditional(path: &Path, entries: &[(&str, &[u8])], pw: &str) {
        use zip::unstable::write::FileOptionsExt;
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            let opt = zip::write::SimpleFileOptions::default().with_deprecated_encryption(pw.as_bytes());
            w.start_file(*name, opt).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    fn make_7z(path: &Path, entries: &[(&str, &[u8])], pw: Option<&str>, encrypt_header: bool) {
        use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
        use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
        let mut w = ArchiveWriter::create(path).unwrap();
        if let Some(pw) = pw {
            w.set_content_methods(vec![AesEncoderOptions::new(pw.into()).into(), Lzma2Options::from_level(1).into()]);
            w.set_encrypt_header(encrypt_header);
        }
        for (name, data) in entries {
            if name.ends_with('/') {
                w.push_archive_entry::<&[u8]>(ArchiveEntry::new_directory(name.trim_end_matches('/')), None).unwrap();
            } else {
                w.push_archive_entry(ArchiveEntry::new_file(name), Some(*data)).unwrap();
            }
        }
        w.finish().unwrap();
    }

    #[test]
    fn extensions_cover_zip_and_7z_families() {
        assert!(is_archive(Path::new("a.ZIP")) && is_zip(Path::new("book.cbz")));
        assert!(is_archive(Path::new("a.7z")) && is_sevenz(Path::new("book.CB7")));
        assert!(!is_archive(Path::new("a.rar")));
        assert!(!is_archive(Path::new("a")));
    }

    #[test]
    fn a_plain_7z_lists_reads_and_extracts_like_a_zip() {
        let d = temp_dir("7z_plain");
        let z = d.join("pack.7z");
        make_7z(&z, &[("a.txt", b"hello"), ("img/one.png", b"1"), ("img/deep/three.jpg", b"333"), ("empty/", b"")], None, false);
        assert!(!needs_password(&z));
        let names: Vec<(String, bool)> = list(&z, "").unwrap().into_iter().map(|i| (i.name, i.is_dir)).collect();
        assert_eq!(names, vec![("empty".into(), true), ("img".into(), true), ("a.txt".into(), false)]);
        assert_eq!(read(&z, "img/deep/three.jpg", 100).unwrap(), b"333");
        assert!(read(&z, "img/deep/three.jpg", 1).is_err());
        let out = d.join("out");
        let all = extract_to(&z, "", &out).unwrap();
        assert_eq!(all.file_name().unwrap(), "pack");
        assert_eq!(std::fs::read(all.join("img").join("one.png")).unwrap(), b"1");
        assert!(all.join("empty").is_dir());
        let one = extract_to(&z, "a.txt", &out).unwrap();
        assert_eq!(std::fs::read(one).unwrap(), b"hello");
    }

    #[test]
    fn an_encrypted_7z_asks_for_a_password_then_accepts_only_the_right_one() {
        for (tag, header) in [("7z_enc_all", true), ("7z_enc_data", false)] {
            let d = temp_dir(tag);
            let z = d.join("pack.cb7");
            make_7z(&z, &[("a.txt", b"hello"), ("img/one.png", b"1")], Some("비밀pw"), header);
            assert!(needs_password(&z), "{tag}");
            assert_eq!(list(&z, "").unwrap_err(), PW_REQUIRED, "{tag}");
            assert_eq!(list_pw(&z, "", Some("틀림")).unwrap_err(), PW_WRONG, "{tag}");
            assert_eq!(read_pw(&z, "a.txt", 100, None).unwrap_err(), PW_REQUIRED, "{tag}");
            assert_eq!(read_pw(&z, "a.txt", 100, Some("틀림")).unwrap_err(), PW_WRONG, "{tag}");
            let items = list_pw(&z, "", Some("비밀pw")).unwrap();
            assert_eq!(items.len(), 2, "{tag}");
            assert!(items.iter().all(|i| i.encrypted), "{tag}");
            assert_eq!(read_pw(&z, "a.txt", 100, Some("비밀pw")).unwrap(), b"hello", "{tag}");
            let out = d.join("out");
            let img = extract_to_pw(&z, "img", &out, Some("비밀pw")).unwrap();
            assert_eq!(std::fs::read(img.join("one.png")).unwrap(), b"1", "{tag}");
        }
    }

    #[test]
    fn encrypted_zips_aes_and_traditional_ask_for_a_password() {
        for tag in ["zip_aes", "zip_trad"] {
            let d = temp_dir(tag);
            let z = d.join("secret.zip");
            if tag == "zip_aes" {
                make_zip_aes(&z, &[("s.txt", b"top secret"), ("d/t.txt", b"tt")], "열쇠1");
            } else {
                make_zip_traditional(&z, &[("s.txt", b"top secret"), ("d/t.txt", b"tt")], "열쇠1");
            }
            assert!(needs_password(&z), "{tag}");
            assert_eq!(list(&z, "").unwrap_err(), PW_REQUIRED, "{tag}");
            assert_eq!(list_pw(&z, "", Some("틀림")).unwrap_err(), PW_WRONG, "{tag}");
            assert_eq!(list_pw(&z, "", Some("열쇠1")).unwrap().len(), 2, "{tag}");
            assert_eq!(read_pw(&z, "s.txt", 100, Some("열쇠1")).unwrap(), b"top secret", "{tag}");
            assert_eq!(read_pw(&z, "s.txt", 100, Some("틀림")).unwrap_err(), PW_WRONG, "{tag}");
            let out = d.join("out");
            assert_eq!(std::fs::read(extract_to_pw(&z, "d/t.txt", &out, Some("열쇠1")).unwrap()).unwrap(), b"tt", "{tag}");
        }
    }

    #[test]
    fn a_wrong_password_never_leaves_a_half_written_file() {
        let d = temp_dir("wrongpw_extract");
        let z = d.join("secret.zip");
        make_zip_aes(&z, &[("s.txt", b"top secret")], "ok");
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(extract_to_pw(&z, "s.txt", &out, Some("bad")).unwrap_err(), PW_WRONG);
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    }

    #[test]
    fn entries_that_try_to_escape_the_target_are_skipped() {
        let d = temp_dir("slip7z");
        let z = d.join("evil.7z");
        make_7z(&z, &[("../escape.txt", b"x"), ("ok/fine.txt", b"y")], None, false);
        let names: Vec<String> = list(&z, "").unwrap().into_iter().map(|i| i.name).collect();
        assert!(!names.iter().any(|n| n.contains("..")), "{names:?}");
        let out = d.join("out");
        extract_to(&z, "", &out).unwrap();
        assert!(!d.join("escape.txt").exists());
        assert!(out.join("evil").join("ok").join("fine.txt").exists());
    }

    #[test]
    fn a_plain_zip_still_works_through_the_old_api() {
        let d = temp_dir("zip_plain");
        let z = d.join("a.cbz");
        make_zip(&z, &[("readme.txt", b"hello"), ("img/one.png", b"1")]);
        assert!(!needs_password(&z));
        assert_eq!(list(&z, "").unwrap().len(), 2);
        assert_eq!(read(&z, "readme.txt", 100).unwrap(), b"hello");
        let out = d.join("out");
        let all = extract_to(&z, "", &out).unwrap();
        assert_eq!(std::fs::read(all.join("img").join("one.png")).unwrap(), b"1");
    }
}
