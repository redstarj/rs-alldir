//! 압축 파일(zip, cbz) 안을 폴더처럼 읽는다 (읽기 전용).
//!
//! 압축 파일 안의 위치는 `C:\a.zip|폴더/하위` 모양의 가상 경로로 나타낸다.
//! `|`는 윈도우 파일 이름에 쓸 수 없는 글자라 실제 경로와 겹치지 않는다.

use crate::lang::tr;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 압축 파일 경로와 안쪽 경로를 가르는 글자.
pub const SEP: char = '|';

/// 암호가 필요할 때 / 틀렸을 때의 오류 문구 (화면에 그대로 보인다).
pub const PW_REQUIRED: &str = "암호가 필요합니다";
pub const PW_WRONG: &str = "암호가 틀렸습니다";

/// 화면에 보여 줄 문구. 암호 오류는 위의 고정 값으로 주고받으므로 여기서 옮긴다.
pub fn message(e: &str) -> String {
    match e {
        PW_REQUIRED => tr(PW_REQUIRED, "A password is required").to_string(),
        PW_WRONG => tr(PW_WRONG, "Wrong password").to_string(),
        _ => e.to_string(),
    }
}

/// 오류가 암호 문제인지.
pub fn is_password_error(e: &str) -> bool {
    e == PW_REQUIRED || e == PW_WRONG
}

/// 압축 파일 안의 항목 하나.
#[derive(Debug, Clone)]
pub struct Item {
    pub name: String,
    /// 압축 파일 안에서의 경로 ("img/one.png", 구분자는 '/').
    pub inner: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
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

/// 읽을 수 있는 압축 파일 형식인지 (확장자만 본다).
pub fn is_archive_file(path: &Path) -> bool {
    kind_of(path).is_some()
}

// ---------- 암호 (앱이 켜져 있는 동안만 메모리에 둔다) ----------

#[derive(Clone)]
struct Saved {
    pw: String,
    verified: bool,
}

fn store() -> &'static Mutex<HashMap<PathBuf, Saved>> {
    static S: OnceLock<Mutex<HashMap<PathBuf, Saved>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 이 압축 파일의 암호를 기억한다 (디스크에는 저장하지 않는다).
pub fn set_password(zip: &Path, pw: &str) {
    store().lock().unwrap().insert(zip.to_path_buf(), Saved { pw: pw.to_string(), verified: false });
}

/// 기억한 암호를 잊는다.
pub fn clear_password(zip: &Path) {
    store().lock().unwrap().remove(zip);
}

pub fn password_of(zip: &Path) -> Option<String> {
    store().lock().unwrap().get(zip).map(|s| s.pw.clone())
}

fn mark_verified(zip: &Path) {
    if let Some(s) = store().lock().unwrap().get_mut(zip) {
        s.verified = true;
    }
}

fn is_verified(zip: &Path) -> bool {
    store().lock().unwrap().get(zip).is_some_and(|s| s.verified)
}

fn clean_inner(inner: &str) -> String {
    inner
        .replace('\\', "/")
        .split('/')
        .filter(|c| !c.is_empty() && *c != ".")
        .collect::<Vec<_>>()
        .join("/")
}

/// 압축 파일과 안쪽 폴더로 가상 경로를 만든다 (`inner`가 비면 압축 파일의 맨 위).
pub fn join(zip: &Path, inner: &str) -> PathBuf {
    PathBuf::from(format!("{}{}{}", zip.to_string_lossy(), SEP, clean_inner(inner)))
}

/// 가상 경로를 (압축 파일, 안쪽 경로)로 나눈다. 가상 경로가 아니면 None.
pub fn split(path: &Path) -> Option<(PathBuf, String)> {
    let s = path.to_string_lossy();
    let i = s.find(SEP)?;
    let zip = Path::new(&s[..i]);
    if !is_archive_file(zip) {
        return None;
    }
    Some((zip.to_path_buf(), clean_inner(&s[i + SEP.len_utf8()..])))
}

/// 압축 파일 이름(바이트)을 글자로 바꾼다. UTF-8이 아니면 한글 윈도우의 CP949로 읽는다.
pub fn decode_name(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(raw).0.into_owned(),
    }
}

struct Raw {
    idx: usize,
    /// 정리된 경로 ('/' 구분, 앞뒤 슬래시 없음).
    path: String,
    is_dir: bool,
    size: u64,
    modified: Option<String>,
    encrypted: bool,
}

/// 위험한 이름(상위 폴더로 나가거나 절대 경로·드라이브)은 None으로 걸러낸다.
fn safe_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') {
        return None;
    }
    let comps: Vec<&str> = name.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    // Windows는 끝의 점과 공백을 떼어내고, ':'는 드라이브나 숨은 스트림으로 읽는다.
    if comps.is_empty() || comps.iter().any(|c| c.trim_end_matches(['.', ' ']).is_empty() || c.contains(':')) {
        return None;
    }
    Some(comps.join("/"))
}

fn sz_err(e: sevenz_rust2::Error, has_pw: bool) -> String {
    match e {
        sevenz_rust2::Error::PasswordRequired => PW_REQUIRED.to_string(),
        sevenz_rust2::Error::MaybeBadPassword(_) => if has_pw { PW_WRONG } else { PW_REQUIRED }.to_string(),
        other => tf!("7z 파일을 읽을 수 없습니다: {other}", "Cannot read the 7z file: {other}"; other),
    }
}

fn open_7z(zip: &Path) -> Result<sevenz_rust2::ArchiveReader<File>, String> {
    let pw = password_of(zip);
    let password = sevenz_rust2::Password::from(pw.as_deref().unwrap_or(""));
    sevenz_rust2::ArchiveReader::open(zip, password).map_err(|e| sz_err(e, pw.is_some()))
}

fn open_zip(zip: &Path) -> Result<zip::ZipArchive<File>, String> {
    let f = File::open(zip).map_err(|e| tf!("압축 파일을 열 수 없습니다: {e}", "Cannot open the archive: {e}"; e))?;
    zip::ZipArchive::new(f).map_err(|e| tf!("올바른 zip 파일이 아닙니다: {e}", "Not a valid zip file: {e}"; e))
}

/// 읽어 둔 목록. 경로·수정 시각·크기·암호가 같으면 같은 목록이다.
type Listing = (PathBuf, std::time::SystemTime, u64, Option<String>, std::sync::Arc<Vec<Raw>>);

/// 폴더를 옮길 때마다 전체를 다시 읽지 않게 남겨 두는 목록 수.
const LISTINGS: usize = 2;

thread_local! {
    static CACHE: std::cell::RefCell<Vec<Listing>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 읽어 둔 목록을 버린다 (창을 숨길 때).
pub fn clear_cache() {
    CACHE.with(|c| c.borrow_mut().clear());
}

/// 압축 파일의 항목 목록 (암호 확인 전). 바뀌지 않았으면 읽어 둔 것을 돌려준다.
fn scan(zip: &Path) -> Result<std::sync::Arc<Vec<Raw>>, String> {
    let stamp = std::fs::metadata(zip).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let password = password_of(zip);
    let Some((modified, len)) = stamp else {
        return read_entries(zip).map(std::sync::Arc::new);
    };
    let same = |l: &Listing| l.0 == zip && l.1 == modified && l.2 == len && l.3 == password;
    if let Some(found) = CACHE.with(|c| c.borrow().iter().find(|l| same(l)).map(|l| l.4.clone())) {
        return Ok(found);
    }
    let raws = std::sync::Arc::new(read_entries(zip)?);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|l| l.0 != zip);
        c.insert(0, (zip.to_path_buf(), modified, len, password.clone(), raws.clone()));
        c.truncate(LISTINGS);
    });
    Ok(raws)
}

fn read_entries(zip: &Path) -> Result<Vec<Raw>, String> {
    match kind_of(zip) {
        Some(Kind::SevenZ) => {
            let r = open_7z(zip)?;
            let ar = r.archive();
            let mut out = Vec::new();
            for (idx, f) in ar.files.iter().enumerate() {
                let Some(path) = safe_path(f.name()) else { continue };
                let modified = f.has_last_modified_date.then(|| {
                    let t: std::time::SystemTime = f.last_modified_date().into();
                    chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string()
                });
                out.push(Raw {
                    idx,
                    path,
                    is_dir: f.is_directory(),
                    size: f.size(),
                    modified,
                    encrypted: ar.is_file_encrypted(idx),
                });
            }
            Ok(out)
        }
        _ => {
            let mut ar = open_zip(zip)?;
            let mut out = Vec::new();
            for idx in 0..ar.len() {
                let Ok(f) = ar.by_index_raw(idx) else { continue };
                let name = decode_name(f.name_raw());
                let Some(path) = safe_path(&name) else { continue };
                let is_dir = f.is_dir() || name.ends_with('/') || name.ends_with('\\');
                let modified = f.last_modified().map(|d| {
                    format!("{:04}-{:02}-{:02} {:02}:{:02}", d.year(), d.month(), d.day(), d.hour(), d.minute())
                });
                out.push(Raw { idx, path, is_dir, size: f.size(), modified, encrypted: f.encrypted() });
            }
            Ok(out)
        }
    }
}

/// 선택한 항목의 내용을 차례로 `sink`에 넘긴다. 암호는 저장된 것을 쓴다.
fn visit(
    zip: &Path,
    raws: &[Raw],
    pick: &dyn Fn(&Raw) -> bool,
    sink: &mut dyn FnMut(&Raw, &mut dyn Read) -> Result<(), String>,
) -> Result<(), String> {
    let pw = password_of(zip);
    let wanted: Vec<&Raw> = raws.iter().filter(|r| !r.is_dir && pick(r)).collect();
    if wanted.is_empty() {
        return Ok(());
    }
    // 암호화된 항목이 있는데 암호가 없으면 시작도 하지 않는다.
    if pw.is_none() && wanted.iter().any(|r| r.encrypted) {
        return Err(PW_REQUIRED.to_string());
    }
    let wrap = |r: &Raw, e: String| if r.encrypted { PW_WRONG.to_string() } else { e };
    match kind_of(zip) {
        Some(Kind::SevenZ) => {
            let mut reader = open_7z(zip)?;
            let by_path: HashMap<&str, &Raw> = wanted.iter().map(|r| (r.path.as_str(), *r)).collect();
            let mut remaining = wanted.len();
            let mut failure: Option<String> = None;
            let res = reader.for_each_entries(|entry, rd| {
                let Some(path) = safe_path(entry.name()) else { return Ok(true) };
                let Some(raw) = by_path.get(path.as_str()) else { return Ok(true) };
                if let Err(e) = sink(raw, rd) {
                    failure = Some(wrap(raw, e));
                    return Ok(false);
                }
                remaining -= 1;
                Ok(remaining > 0)
            });
            if let Some(e) = failure {
                return Err(e);
            }
            res.map_err(|e| sz_err(e, pw.is_some()))
        }
        _ => {
            let mut ar = open_zip(zip)?;
            for r in wanted {
                let opened = if r.encrypted {
                    ar.by_index_decrypt(r.idx, pw.as_deref().unwrap_or("").as_bytes())
                } else {
                    ar.by_index(r.idx)
                };
                let mut f = match opened {
                    Ok(f) => f,
                    Err(zip::result::ZipError::InvalidPassword) => return Err(PW_WRONG.to_string()),
                    Err(e) => return Err(wrap(r, tf!("읽기 실패: {e}", "Read failed: {e}"; e))),
                };
                sink(r, &mut f).map_err(|e| wrap(r, e))?;
            }
            Ok(())
        }
    }
}

/// 암호가 필요한 압축 파일이면 암호를 확인한다 (한 번 맞으면 다시 확인하지 않는다).
fn gate(zip: &Path, raws: &[Raw]) -> Result<(), String> {
    let first = raws.iter().find(|r| r.encrypted && !r.is_dir);
    let Some(first) = first else { return Ok(()) };
    if password_of(zip).is_none() {
        return Err(PW_REQUIRED.to_string());
    }
    if is_verified(zip) {
        return Ok(());
    }
    let mut sink = |_: &Raw, rd: &mut dyn Read| -> Result<(), String> {
        std::io::copy(&mut rd.take(65_536), &mut std::io::sink()).map(|_| ()).map_err(|e| e.to_string())
    };
    let idx = first.idx;
    match visit(zip, raws, &|r| r.idx == idx, &mut sink) {
        Ok(()) => {
            mark_verified(zip);
            Ok(())
        }
        Err(e) => {
            if !is_password_error(&e) {
                clear_password(zip);
                return Err(PW_WRONG.to_string());
            }
            Err(e)
        }
    }
}

/// 항목들을 읽고 암호까지 확인한다.
fn scan_checked(zip: &Path) -> Result<std::sync::Arc<Vec<Raw>>, String> {
    let raws = scan(zip)?;
    gate(zip, &raws)?;
    Ok(raws)
}

/// `inner` 폴더 바로 아래의 항목들 (폴더 먼저, 이름순). 폴더 항목이 따로 없어도 경로에서 알아낸다.
pub fn list(zip: &Path, inner: &str) -> Result<Vec<Item>, String> {
    let inner = clean_inner(inner);
    let raws = scan_checked(zip)?;
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    let mut map: BTreeMap<String, Item> = BTreeMap::new();
    for e in raws.iter() {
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
            inner: format!("{prefix}{child}"),
            is_dir,
            size: if is_dir { 0 } else { e.size },
            modified: if more { None } else { e.modified.clone() },
        };
        map.entry(child.to_lowercase())
            .and_modify(|old| {
                if is_dir {
                    old.is_dir = true;
                    old.size = 0;
                }
            })
            .or_insert(item);
    }
    let mut items: Vec<Item> = map.into_values().collect();
    items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(items)
}

/// 가상 경로가 열 수 있는 위치(압축 파일의 맨 위나 그 안의 폴더)인지.
/// 암호 때문에 안을 못 봐도 들어갈 수는 있다 (들어간 뒤 암호를 묻는다).
pub fn exists(path: &Path) -> bool {
    let Some((zip, inner)) = split(path) else { return false };
    let raws = match scan(&zip) {
        Ok(r) => r,
        Err(e) => return is_password_error(&e),
    };
    if inner.is_empty() {
        return true;
    }
    let prefix = format!("{inner}/");
    raws.iter().any(|e| (e.path == inner && e.is_dir) || e.path.starts_with(&prefix))
}

/// 파일 하나의 내용을 읽는다. `max` 바이트보다 크면 거절한다 (메모리 보호).
pub fn read(zip: &Path, inner: &str, max: u64) -> Result<Vec<u8>, String> {
    let inner = clean_inner(inner);
    let raws = scan_checked(zip)?;
    let Some(e) = raws.iter().find(|e| e.path == inner && !e.is_dir) else {
        return Err(tf!("압축 파일 안에 없습니다: {inner}", "Not found in the archive: {inner}"; inner));
    };
    if e.size > max {
        return Err(tf!("파일이 너무 큽니다 ({} MB 넘음)", "The file is too large (over {} MB)", max / 1_000_000));
    }
    let mut buf = Vec::new();
    let mut sink = |_: &Raw, rd: &mut dyn Read| -> Result<(), String> {
        rd.take(max + 1).read_to_end(&mut buf).map(|_| ()).map_err(|e| tf!("압축 해제 실패: {e}", "Decompression failed: {e}"; e))
    };
    visit(zip, &raws, &|r| r.path == inner, &mut sink)?;
    if buf.len() as u64 > max {
        return Err(tr("파일이 너무 큽니다", "The file is too large").to_string());
    }
    Ok(buf)
}

/// 위로 올라간 위치. 압축 파일의 맨 위에서는 압축 파일이 있는 폴더가 된다.
pub fn parent(path: &Path) -> Option<PathBuf> {
    let (zip, inner) = split(path)?;
    if inner.is_empty() {
        return zip.parent().map(|p| p.to_path_buf());
    }
    let up = inner.rsplit_once('/').map(|(a, _)| a).unwrap_or("");
    Some(join(&zip, up))
}

/// 화면에 보여줄 주소 (`|` 대신 `\`).
pub fn display(path: &Path) -> String {
    match split(path) {
        Some((zip, inner)) if inner.is_empty() => zip.to_string_lossy().into_owned(),
        Some((zip, inner)) => format!("{}\\{}", zip.to_string_lossy(), inner.replace('/', "\\")),
        None => path.to_string_lossy().into_owned(),
    }
}

/// 주소창에 친 글을 가상 경로로 바꾼다. `a.zip|폴더`, `a.zip\폴더`, `a.zip` 모두 된다.
pub fn parse_user_path(text: &str) -> Option<PathBuf> {
    let t = text.trim().trim_matches('"').trim();
    if t.contains(SEP) {
        let p = PathBuf::from(t);
        let (zip, inner) = split(&p)?;
        let v = join(&zip, &inner);
        return exists(&v).then_some(v);
    }
    let whole = Path::new(t);
    if is_archive_file(whole) && whole.is_file() {
        return Some(join(whole, ""));
    }
    let lower = t.to_ascii_lowercase();
    for ext in [".zip", ".cbz", ".7z", ".cb7"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(ext) {
            let end = from + i + ext.len();
            from = end;
            let next = t.as_bytes().get(end).copied();
            if next != Some(b'\\') && next != Some(b'/') {
                continue;
            }
            let zip = Path::new(&t[..end]);
            if zip.is_file() {
                let v = join(zip, &t[end + 1..]);
                if exists(&v) {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// 압축 파일 안의 파일/폴더를 `dest_dir`에 푼다 (이름이 겹치면 자동으로 새 이름).
/// `inner`가 비면 압축 파일 전체를 압축 파일 이름의 폴더로 푼다. 풀린 최종 경로를 돌려준다.
/// 실패하면 만들다 만 파일·폴더는 지운다.
pub fn extract_to(zip: &Path, inner: &str, dest_dir: &Path) -> Result<PathBuf, String> {
    let inner = clean_inner(inner);
    let raws = scan_checked(zip)?;
    let is_file = raws.iter().any(|e| e.path == inner && !e.is_dir);
    let name = match inner.rsplit('/').next() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => zip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| tr("압축풀기", "extracted").into()),
    };
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    let under = |e: &Raw| e.path.starts_with(prefix.as_str()) || e.path == inner;
    if !is_file && !inner.is_empty() && !raws.iter().any(|e| under(e)) {
        return Err(tf!("압축 파일 안에 없습니다: {inner}", "Not found in the archive: {inner}"; inner));
    }
    let dest = crate::fileops::resolve_conflict(dest_dir, &name);
    let result = (|| -> Result<(), String> {
        if !is_file {
            std::fs::create_dir_all(&dest).map_err(|e| tf!("폴더 만들기 실패: {e}", "Could not create folder: {e}"; e))?;
            for e in raws.iter().filter(|e| e.is_dir && e.path.starts_with(prefix.as_str())) {
                let rel = &e.path[prefix.len()..];
                if !rel.is_empty() {
                    let t = rel.split('/').fold(dest.clone(), |p, c| p.join(c));
                    std::fs::create_dir_all(t).map_err(|e| tf!("폴더 만들기 실패: {e}", "Could not create folder: {e}"; e))?;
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
                    std::fs::create_dir_all(parent).map_err(|e| tf!("폴더 만들기 실패: {e}", "Could not create folder: {e}"; e))?;
                }
                t
            };
            let mut out = File::create(&target).map_err(|e| tf!("파일 만들기 실패: {e}", "Could not create file: {e}"; e))?;
            std::io::copy(rd, &mut out).map(|_| ()).map_err(|e| tf!("압축 해제 실패: {e}", "Decompression failed: {e}"; e))
        };
        visit(zip, &raws, &|r| if is_file { r.path == inner } else { r.path.starts_with(prefix.as_str()) }, &mut sink)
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

/// 압축 파일의 내용을 폴더를 만들지 않고 `dest_dir`에 바로 푼다. 덮어쓰지 않는다:
/// 맨 위 항목의 이름이 겹치면 번호를 붙이고, 실패하면 이번에 만든 것만 지운다.
pub fn extract_into(zip: &Path, dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let raws = scan_checked(zip)?;
    // 대소문자만 다른 이름은 Windows에서 같은 것이므로 하나로 묶는다.
    let mut tops: HashMap<String, PathBuf> = HashMap::new();
    for e in raws.iter() {
        let top = e.path.split('/').next().unwrap_or_default();
        tops.entry(top.to_lowercase()).or_insert_with(|| crate::fileops::resolve_conflict(dest_dir, top));
    }
    let target_of = |path: &str| {
        let mut parts = path.split('/');
        let top = tops[&parts.next().unwrap_or_default().to_lowercase()].clone();
        parts.fold(top, |p, c| p.join(c))
    };
    let folder = |p: &Path| std::fs::create_dir_all(p).map_err(|e| tf!("폴더 만들기 실패: {e}", "Could not create folder: {e}"; e));
    let result = (|| -> Result<(), String> {
        for e in raws.iter().filter(|e| e.is_dir) {
            folder(&target_of(&e.path))?;
        }
        let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
            let target = target_of(&r.path);
            if let Some(parent) = target.parent() {
                folder(parent)?;
            }
            let mut out = File::options().write(true).create_new(true).open(&target).map_err(|e| tf!("파일 만들기 실패: {e}", "Could not create file: {e}"; e))?;
            std::io::copy(rd, &mut out).map(|_| ()).map_err(|e| tf!("압축 해제 실패: {e}", "Decompression failed: {e}"; e))
        };
        visit(zip, &raws, &|_| true, &mut sink)
    })();
    match result {
        Ok(()) => Ok(tops.into_values().collect()),
        Err(e) => {
            for made in tops.values() {
                if made.is_dir() {
                    let _ = std::fs::remove_dir_all(made);
                } else {
                    let _ = std::fs::remove_file(made);
                }
            }
            Err(e)
        }
    }
}

/// 테스트용 zip 만들기. 이름이 "/"로 끝나면 폴더 항목이다.
#[cfg(test)]
pub fn make_test_zip(path: &Path, entries: &[(&str, &[u8])]) {
    use std::io::Write;
    let f = File::create(path).unwrap();
    let mut w = zip::ZipWriter::new(f);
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

/// 테스트용 7z 만들기 (암호를 주면 내용을, `encrypt_header`면 이름 목록까지 암호화한다).
#[cfg(test)]
pub fn make_test_7z(path: &Path, entries: &[(&str, &[u8])], pw: Option<&str>, encrypt_header: bool) {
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

/// 테스트용 AES-256 암호 zip 만들기.
#[cfg(test)]
pub fn make_test_zip_encrypted(path: &Path, entries: &[(&str, &[u8])], pw: &str) {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        let base = zip::write::SimpleFileOptions::default();
        let opt = base.with_aes_encryption(zip::AesMode::Aes256, pw);
        w.start_file(*name, opt).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rsalldir-arc-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        super::make_test_zip(path, entries)
    }

    #[test]
    fn a_list_is_reused_until_the_archive_changes() {
        let d = temp_dir("cache");
        let z = d.join("a.zip");
        make_zip(&z, &[("one.txt", b"1")]);
        let names = |z: &Path| list(z, "").map(|v| v.into_iter().map(|i| i.name).collect::<Vec<_>>());
        assert_eq!(names(&z).unwrap(), ["one.txt"]);
        // 크기와 수정 시각이 그대로면 다시 읽지 않는다.
        let before = std::fs::metadata(&z).unwrap();
        std::fs::write(&z, vec![0u8; before.len() as usize]).unwrap();
        std::fs::File::options().write(true).open(&z).unwrap().set_modified(before.modified().unwrap()).unwrap();
        assert_eq!(names(&z).unwrap(), ["one.txt"]);
        // 메모리를 놓으라고 하면 다시 읽는다.
        clear_cache();
        assert!(names(&z).is_err());
        // 파일이 바뀌면 새 목록.
        make_zip(&z, &[("one.txt", b"1"), ("two.txt", b"2")]);
        assert_eq!(names(&z).unwrap(), ["one.txt", "two.txt"]);
    }

    fn sample(tag: &str) -> (PathBuf, PathBuf) {
        let d = temp_dir(tag);
        let z = d.join("a.zip");
        make_zip(
            &z,
            &[
                ("readme.txt", b"hello"),
                ("img/one.png", b"1"),
                ("img/two.png", b"22"),
                ("img/deep/three.jpg", b"333"),
                ("empty/", b""),
            ],
        );
        (d, z)
    }

    #[test]
    fn a_virtual_path_splits_into_zip_and_inner_folder() {
        let p = join(Path::new(r"C:\x\a.zip"), "img/deep");
        assert_eq!(p.to_string_lossy(), r"C:\x\a.zip|img/deep");
        let (z, inner) = split(&p).unwrap();
        assert_eq!(z, PathBuf::from(r"C:\x\a.zip"));
        assert_eq!(inner, "img/deep");
        assert_eq!(split(&join(&z, "")).unwrap().1, "", "루트는 빈 문자열");
        assert!(split(Path::new(r"C:\x\plain")).is_none());
        assert!(split(Path::new(r"C:\x\notzip.txt|foo")).is_none(), "zip이 아니면 가상 경로가 아니다");
    }

    #[test]
    fn only_zip_and_cbz_files_count_as_archives() {
        assert!(is_archive_file(Path::new("a.ZIP")));
        assert!(is_archive_file(Path::new("book.cbz")));
        assert!(!is_archive_file(Path::new("a.rar")));
        assert!(!is_archive_file(Path::new("a")));
    }

    #[test]
    fn root_listing_shows_folders_first_and_implied_folders() {
        let (_d, z) = sample("root");
        let items = list(&z, "").unwrap();
        let names: Vec<(&str, bool)> = items.iter().map(|i| (i.name.as_str(), i.is_dir)).collect();
        assert_eq!(names, vec![("empty", true), ("img", true), ("readme.txt", false)]);
        assert_eq!(items[2].size, 5);
        assert_eq!(items[1].inner, "img");
    }

    #[test]
    fn sub_folder_listing_shows_only_direct_children() {
        let (_d, z) = sample("sub");
        let items = list(&z, "img").unwrap();
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["deep", "one.png", "two.png"]);
        assert_eq!(items[1].inner, "img/one.png");
    }

    #[test]
    fn reading_an_entry_returns_its_bytes_and_respects_the_limit() {
        let (_d, z) = sample("read");
        assert_eq!(read(&z, "img/two.png", 100).unwrap(), b"22");
        assert!(read(&z, "img/two.png", 1).is_err(), "한도보다 크면 거절");
        assert!(read(&z, "nope.txt", 100).is_err());
        assert!(read(&z, "img", 100).is_err(), "폴더는 읽을 수 없다");
    }

    #[test]
    fn exists_is_true_for_the_root_and_real_or_implied_folders_only() {
        let (_d, z) = sample("exists");
        assert!(exists(&join(&z, "")));
        assert!(exists(&join(&z, "img/deep")));
        assert!(!exists(&join(&z, "img/one.png")), "파일은 폴더가 아니다");
        assert!(!exists(&join(&z, "ghost")));
        assert!(!exists(&join(&z.with_file_name("missing.zip"), "")));
    }

    #[test]
    fn parent_walks_up_to_the_zip_then_to_its_folder() {
        let z = PathBuf::from(r"C:\x\a.zip");
        assert_eq!(parent(&join(&z, "a/b")), Some(join(&z, "a")));
        assert_eq!(parent(&join(&z, "a")), Some(join(&z, "")));
        assert_eq!(parent(&join(&z, "")), Some(PathBuf::from(r"C:\x")));
        assert_eq!(parent(Path::new(r"C:\x")), None, "일반 경로는 다루지 않는다");
    }

    #[test]
    fn extracting_a_file_copies_it_and_avoids_name_clashes() {
        let (d, z) = sample("extract_file");
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let a = extract_to(&z, "readme.txt", &out).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"hello");
        let b = extract_to(&z, "readme.txt", &out).unwrap();
        assert_ne!(a, b, "같은 이름이 있으면 새 이름");
        assert_eq!(std::fs::read(&b).unwrap(), b"hello");
    }

    #[test]
    fn extracting_a_folder_copies_the_whole_tree_including_empty_folders() {
        let (d, z) = sample("extract_dir");
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let img = extract_to(&z, "img", &out).unwrap();
        assert_eq!(std::fs::read(img.join("one.png")).unwrap(), b"1");
        assert_eq!(std::fs::read(img.join("deep").join("three.jpg")).unwrap(), b"333");
        let all = extract_to(&z, "", &out).unwrap();
        assert!(all.join("empty").is_dir());
        assert_eq!(all.file_name().unwrap(), "a", "루트를 풀면 압축 파일 이름의 폴더");
    }

    #[test]
    fn entries_that_try_to_escape_the_target_are_skipped() {
        let d = temp_dir("slip");
        let z = d.join("evil.zip");
        make_zip(&z, &[("../escape.txt", b"x"), ("ok/fine.txt", b"y"), ("/abs.txt", b"z")]);
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        extract_to(&z, "", &out).unwrap();
        assert!(!d.join("escape.txt").exists());
        assert!(!out.join("escape.txt").exists() || out.join("evil").join("escape.txt").exists());
        let names: Vec<String> = list(&z, "").unwrap().into_iter().map(|i| i.name).collect();
        assert!(!names.iter().any(|n| n.contains("..")), "{names:?}");
        assert!(out.join("evil").join("ok").join("fine.txt").exists());
    }

    #[test]
    fn names_without_the_utf8_flag_are_read_as_korean_cp949() {
        let raw = encoding_rs::EUC_KR.encode("한글 사진.jpg").0.into_owned();
        assert!(std::str::from_utf8(&raw).is_err());
        assert_eq!(decode_name(&raw), "한글 사진.jpg");
        assert_eq!(decode_name("그림.png".as_bytes()), "그림.png");
    }

    #[test]
    fn backslashes_in_entry_names_become_folder_separators() {
        let d = temp_dir("bslash");
        let z = d.join("w.zip");
        make_zip(&z, &[("dir\\file.txt", b"w")]);
        let names: Vec<String> = list(&z, "dir").unwrap().into_iter().map(|i| i.name).collect();
        assert_eq!(names, vec!["file.txt"]);
    }

    #[test]
    fn typed_addresses_are_understood_with_pipe_or_backslash() {
        let (_d, z) = sample("typed");
        let zs = z.to_string_lossy().into_owned();
        assert_eq!(parse_user_path(&format!("{zs}|img")), Some(join(&z, "img")));
        assert_eq!(parse_user_path(&format!("{zs}\\img\\deep")), Some(join(&z, "img/deep")));
        assert_eq!(parse_user_path(&zs), Some(join(&z, "")), "zip 파일 자체는 안으로 들어간다");
        assert_eq!(parse_user_path(&format!("{zs}\\ghost")), None);
        assert_eq!(parse_user_path("C:\\nowhere"), None);
    }

    #[test]
    fn display_shows_backslashes_instead_of_the_pipe() {
        let p = join(Path::new(r"C:\x\a.zip"), "img/deep");
        assert_eq!(display(&p), r"C:\x\a.zip\img\deep");
        assert_eq!(display(Path::new(r"C:\plain")), r"C:\plain");
    }

    #[test]
    fn a_broken_zip_gives_an_error_not_a_crash() {
        let d = temp_dir("broken");
        let z = d.join("bad.zip");
        std::fs::write(&z, b"this is not a zip").unwrap();
        assert!(list(&z, "").is_err());
        assert!(!exists(&join(&z, "")));
    }

    fn make_7z(tag: &str, pw: Option<&str>, encrypt_header: bool) -> (PathBuf, PathBuf) {
        let d = temp_dir(tag);
        let z = d.join("pack.7z");
        make_test_7z(
            &z,
            &[("a.txt", b"hello"), ("img/one.png", b"1"), ("img/deep/three.jpg", b"333"), ("empty/", b"")],
            pw,
            encrypt_header,
        );
        (d, z)
    }

    #[test]
    fn seven_z_and_cb7_count_as_archives() {
        assert!(is_archive_file(Path::new("a.7z")));
        assert!(is_archive_file(Path::new("book.CB7")));
        assert!(!is_archive_file(Path::new("a.rar")));
    }

    #[test]
    fn a_plain_7z_lists_reads_and_extracts_like_a_zip() {
        let (d, z) = make_7z("7z_plain", None, false);
        let names: Vec<(String, bool)> = list(&z, "").unwrap().into_iter().map(|i| (i.name, i.is_dir)).collect();
        assert_eq!(names, vec![("empty".into(), true), ("img".into(), true), ("a.txt".into(), false)]);
        assert_eq!(read(&z, "img/deep/three.jpg", 100).unwrap(), b"333");
        assert!(read(&z, "img/deep/three.jpg", 1).is_err());
        assert!(exists(&join(&z, "img/deep")));
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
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
            let (d, z) = make_7z(tag, Some("비밀pw"), header);
            clear_password(&z);
            let e = list(&z, "").unwrap_err();
            assert!(is_password_error(&e) && e.contains("필요"), "{tag}: {e}");
            assert!(exists(&join(&z, "")), "{tag}: 암호가 필요해도 들어갈 수는 있다");
            set_password(&z, "틀림");
            let e = list(&z, "").unwrap_err();
            assert!(is_password_error(&e) && e.contains("틀"), "{tag}: {e}");
            set_password(&z, "비밀pw");
            assert_eq!(list(&z, "").unwrap().len(), 3, "{tag}");
            assert_eq!(read(&z, "a.txt", 100).unwrap(), b"hello", "{tag}");
            let out = d.join("out");
            std::fs::create_dir_all(&out).unwrap();
            let img = extract_to(&z, "img", &out).unwrap();
            assert_eq!(std::fs::read(img.join("deep").join("three.jpg")).unwrap(), b"333", "{tag}");
            clear_password(&z);
        }
    }

    #[test]
    fn an_encrypted_zip_asks_for_a_password() {
        for tag in ["zip_aes"] {
            let d = temp_dir(tag);
            let z = d.join("secret.zip");
            make_test_zip_encrypted(&z, &[("s.txt", b"top secret"), ("d/t.txt", b"tt")], "열쇠1");
            clear_password(&z);
            let e = list(&z, "").unwrap_err();
            assert!(is_password_error(&e) && e.contains("필요"), "{tag}: {e}");
            set_password(&z, "틀림");
            let e = list(&z, "").unwrap_err();
            assert!(is_password_error(&e) && e.contains("틀"), "{tag}: {e}");
            set_password(&z, "열쇠1");
            assert_eq!(list(&z, "").unwrap().len(), 2, "{tag}");
            assert_eq!(read(&z, "s.txt", 100).unwrap(), b"top secret", "{tag}");
            let out = d.join("out");
            std::fs::create_dir_all(&out).unwrap();
            assert_eq!(std::fs::read(extract_to(&z, "d/t.txt", &out).unwrap()).unwrap(), b"tt", "{tag}");
            clear_password(&z);
        }
    }

    #[test]
    fn a_wrong_password_never_leaves_a_half_written_file() {
        let d = temp_dir("wrongpw_extract");
        let z = d.join("secret.zip");
        make_test_zip_encrypted(&z, &[("s.txt", b"top secret")], "ok");
        set_password(&z, "bad");
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let e = extract_to(&z, "s.txt", &out).unwrap_err();
        assert!(is_password_error(&e), "{e}");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "빈 파일도 남기지 않는다");
        clear_password(&z);
    }

    #[test]
    fn a_password_is_remembered_per_archive_until_cleared() {
        let p = Path::new(r"C:\x\mem.zip");
        assert_eq!(password_of(p), None);
        set_password(p, "pw");
        assert_eq!(password_of(p).as_deref(), Some("pw"));
        clear_password(p);
        assert_eq!(password_of(p), None);
    }
}
