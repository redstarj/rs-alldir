//! 압축 파일(zip, cbz, 7z, cb7) 열기/목록/읽기/풀기/만들기.
//!
//! 0.17 `archive.rs`를 참고해 7z와 암호(zip AES·전통 방식, 7z AES-256)를 지원한다.
//! `inner`는 압축 파일 안의 경로로, 구분자는 '/'이고 맨 위는 빈 문자열이다.
//!
//! 암호가 걸린 파일은 `*_pw` 함수에 암호를 넘긴다. 암호가 없거나 틀리면
//! 오류 문자열이 [`PW_REQUIRED`] / [`PW_WRONG`] 중 하나다.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 암호가 필요할 때의 오류 문구 (화면에 그대로 보인다).
pub const PW_REQUIRED: &str = "암호가 필요합니다";
/// 암호가 틀렸을 때의 오류 문구.
pub const PW_WRONG: &str = "암호가 틀렸습니다";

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

fn ext_of(path: &Path) -> Option<String> {
    path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase())
}

/// 분할 조각 확장자(.001, .002…)인지. 세 자리 숫자로 본다.
fn is_part_ext(ext: &str) -> bool {
    ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()) && ext != "000"
}

/// 첫 조각 앞부분의 마법 숫자로 형식을 알아낸다 (이름.001 꼴).
fn sniff_kind(path: &Path) -> Option<Kind> {
    let mut head = [0u8; 6];
    let mut f = File::open(path).ok()?;
    let n = f.read(&mut head).ok()?;
    if n >= 4 && &head[..2] == b"PK" {
        Some(Kind::Zip)
    } else if n >= 6 && head == [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
        Some(Kind::SevenZ)
    } else {
        None
    }
}

fn kind_of(path: &Path) -> Option<Kind> {
    match ext_of(path).as_deref() {
        Some("zip") | Some("cbz") => Some(Kind::Zip),
        Some("7z") | Some("cb7") => Some(Kind::SevenZ),
        // 분할 압축 조각: 이름.zip.001은 안쪽 확장자로, 이름.001은 마법 숫자로 가른다.
        // 어느 조각을 열어도 첫 조각부터 이어 읽는다.
        Some(ext) if is_part_ext(ext) => match path.with_extension("").extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("zip") | Some("cbz") => Some(Kind::Zip),
            Some("7z") | Some("cb7") => Some(Kind::SevenZ),
            _ => sniff_kind(&first_part_path(path)),
        },
        // 옛 분할 zip의 앞 조각(.z01, .z02…). 마지막 조각은 .zip이다.
        Some(ext) if ext.len() == 3 && ext.starts_with('z') && ext[1..].bytes().all(|b| b.is_ascii_digit()) => Some(Kind::Zip),
        _ => None,
    }
}

/// 분할 압축인지 (조각 이름이거나, .zip 옆에 .z01 조각이 있는 경우).
pub fn is_split(path: &Path) -> bool {
    match ext_of(path).as_deref() {
        Some(ext) if is_part_ext(ext) => kind_of(path).is_some(),
        Some(ext) if ext.len() == 3 && ext.starts_with('z') && ext[1..].bytes().all(|b| b.is_ascii_digit()) => true,
        Some("zip") | Some("cbz") => path.with_extension("z01").is_file(),
        _ => false,
    }
}

/// 조각 이름에서 첫 조각 경로를 만든다 (이름.zip.003 -> 이름.zip.001).
fn first_part_path(path: &Path) -> PathBuf {
    match ext_of(path).as_deref() {
        Some(ext) if is_part_ext(ext) => path.with_extension("001"),
        Some(ext) if ext.len() == 3 && ext.starts_with('z') => path.with_extension("z01"),
        _ => path.to_path_buf(),
    }
}

/// 이어 읽을 조각 경로들을 차례로 모은다. 분할이 아니면 자기 하나만.
fn part_paths(path: &Path) -> Result<Vec<PathBuf>, String> {
    let ext = ext_of(path).unwrap_or_default();
    if is_part_ext(&ext) {
        let base = path.with_extension("");
        let mut parts = Vec::new();
        for n in 1..=999u32 {
            let part = PathBuf::from(format!("{}.{n:03}", base.display()));
            if part.is_file() {
                parts.push(part);
            } else if n == 1 {
                return Err(tf!("분할 압축 첫 조각이 없습니다: {}", part.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
            } else {
                // 다음 조각이 있는데 중간이 비면 빠진 조각을 알려 준다.
                let next = PathBuf::from(format!("{}.{:03}", base.display(), n + 1));
                if next.is_file() {
                    return Err(tf!("분할 압축 조각이 없습니다: {}", part.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
                }
                break;
            }
        }
        return Ok(parts);
    }
    // 옛 분할 zip: 이름.z01, 이름.z02, …, 이름.zip(마지막).
    let stem = path.with_extension("");
    if ext == "zip" || ext == "cbz" || (ext.len() == 3 && ext.starts_with('z')) {
        if stem.with_extension("z01").is_file() {
            let mut parts = Vec::new();
            for n in 1..=99u32 {
                let part = stem.with_extension(format!("z{n:02}"));
                if part.is_file() {
                    parts.push(part);
                } else {
                    break;
                }
            }
            let last = stem.with_extension("zip");
            if !last.is_file() {
                return Err(tf!("분할 압축 조각이 없습니다: {}", last.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
            }
            parts.push(last);
            return Ok(parts);
        }
    }
    Ok(vec![path.to_path_buf()])
}

/// 조각 파일들을 하나의 이어진 파일처럼 읽는 리더. 분할 압축을 풀지 않고
/// 그 자리에서 열기 위해서다 (조각을 합친 임시 파일을 만들지 않는다).
struct PartReader {
    parts: Vec<(File, u64)>,
    starts: Vec<u64>,
    total: u64,
    pos: u64,
}

impl PartReader {
    fn open(path: &Path) -> Result<PartReader, String> {
        let mut parts = Vec::new();
        let mut starts = Vec::new();
        let mut total = 0u64;
        for part in part_paths(path)? {
            let f = File::open(&part).map_err(|e| tf!("압축 파일을 열 수 없습니다: {e}"; e))?;
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            starts.push(total);
            total += len;
            parts.push((f, len));
        }
        Ok(PartReader { parts, starts, total, pos: 0 })
    }
}

impl Read for PartReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() || self.pos >= self.total {
            return Ok(0);
        }
        // 지금 위치가 든 조각을 찾는다.
        let idx = match self.starts.binary_search(&self.pos) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let (file, len) = &mut self.parts[idx];
        let within = self.pos - self.starts[idx];
        if within >= *len {
            // 빈 조각이면 다음 조각으로 넘어간다.
            self.pos = self.starts[idx] + *len;
            return self.read(buf);
        }
        file.seek(SeekFrom::Start(within))?;
        let room = (*len - within).min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..room])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for PartReader {
    fn seek(&mut self, at: SeekFrom) -> std::io::Result<u64> {
        let next = match at {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(n) => self.total as i128 + n as i128,
            SeekFrom::Current(n) => self.pos as i128 + n as i128,
        };
        if next < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "negative seek"));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

/// 읽을 수 있는 압축 파일 형식인지 (확장자 zip/cbz/7z/cb7만 본다).
pub fn is_archive(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// 7z 계열(7z/cb7)인지. (시험에서만 쓴다. 화면 쪽은 `edit_blocked`가 가른다.)
#[cfg(test)]
pub fn is_sevenz(path: &Path) -> bool {
    kind_of(path) == Some(Kind::SevenZ)
}

/// zip 계열(zip/cbz)인지. 안에 파일을 넣을 수 있는 쪽이다(7z는 넣기 미지원).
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

/// 사용자가 준 `inner`를 정리한다 ('\\'→'/', 빈 조각·'.' 제거).
/// `..`는 물론 Windows가 `..`로 접는 변형(`.. `, `.. .` 등)과
/// 예약 이름·금지 문자가 든 조각도 거절한다 (`safe_path`와 같은 기준).
fn clean_inner(inner: &str) -> Result<String, String> {
    let cleaned: Vec<String> = inner
        .replace('\\', "/")
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .map(|p| p.to_string())
        .collect();
    if cleaned.is_empty() {
        return Ok(String::new());
    }
    let joined = cleaned.join("/");
    match safe_path(&joined) {
        Some(p) if p == joined => Ok(joined),
        _ => Err(tf!("잘못된 압축 내부 경로: {inner}"; inner)),
    }
}

/// Windows 예약 장치 이름인지. 확장명이 붙어도(`CON.txt`),
/// 줄기 끝 빈칸·점이 있어도(`COM1 .txt`), 위첨자 숫자(`COM¹`)여도 장치로 본다.
fn is_reserved_name(comp: &str) -> bool {
    let stem = comp.split('.').next().unwrap_or(comp).trim_end_matches([' ', '.']);
    let stem: String = stem
        .chars()
        .map(|c| match c {
            '¹' => '1',
            '²' => '2',
            '³' => '3',
            c => c.to_ascii_uppercase(),
        })
        .collect();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            | "COM0" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT0" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

/// 압축 항목 이름이 안전한 상대 경로인지 검사하고 정리한다.
/// 상위 폴더로 나가거나(`..`) 절대 경로·드라이브(`C:`)·ADS(`:`)인 이름은 None으로 걸러낸다.
/// Windows는 조각 끝의 빈칸·점을 지우고 보므로 `.. `·`.. .`·`...` 같은 변형도
/// `..`/`.`/빈 이름으로 접혀 탈출·덮어쓰기가 된다. 그런 조각과 예약 이름,
/// 금지 문자(`< > : " | ? *`와 제어 문자)가 든 조각도 함께 걸러낸다.
/// 경로 조각 하나가 안전한지. UNC 주소 해석도 같은 기준을 쓴다.
pub(crate) fn safe_component(c: &str) -> bool {
    // 끝 빈칸·점은 Windows가 지운다: `.. `→`..`, `...`→빈 이름, `file.`→`file`(충돌).
    // 앞 빈칸만 있는 ` ..`도 같은 것으로 보고 거절한다.
    !c.is_empty()
        && !c.ends_with(' ')
        && !c.ends_with('.')
        && !matches!(c.trim_matches(' '), "." | "..")
        && !c.chars().any(|ch| ch.is_control() || "<>:\"|?*".contains(ch))
        && !is_reserved_name(c)
}

fn safe_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') {
        return None;
    }
    let comps: Vec<&str> = name.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    if comps.is_empty() {
        return None;
    }
    if comps.iter().all(|c| safe_component(c)) {
        Some(comps.join("/"))
    } else {
        None
    }
}

struct Raw {
    idx: usize,
    /// 정리된 경로 ('/' 구분, 앞뒤 슬래시 없음).
    path: String,
    is_dir: bool,
    size: u64,
    encrypted: bool,
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<PartReader>, String> {
    let f = PartReader::open(path)?;
    let split = is_split(path);
    zip::ZipArchive::new(f).map_err(|e| {
        if split {
            tf!("분할 압축을 읽지 못했습니다. 조각이 모두 같은 폴더에 있는지 확인하세요: {e}"; e)
        } else {
            tf!("올바른 zip 파일이 아닙니다: {e}"; e)
        }
    })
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

fn open_7z(path: &Path, pw: Option<&str>) -> Result<sevenz_rust2::ArchiveReader<PartReader>, String> {
    let password = sevenz_rust2::Password::from(pw.unwrap_or(""));
    let reader = PartReader::open(path)?;
    // 헤더까지 암호화된 7z는 여는 단계에서 암호가 확인된다.
    sevenz_rust2::ArchiveReader::new(reader, password).map_err(|e| sz_err(e, pw, true))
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
            match open_7z(path, None) {
                Ok(reader) => {
                    let ar = reader.archive();
                    ar.files.iter().enumerate().any(|(idx, f)| !f.is_directory() && ar.is_file_encrypted(idx))
                }
                // 헤더까지 암호화돼 암호 없이는 목록조차 못 읽는 경우.
                Err(e) => e == crate::lang::tx(PW_REQUIRED) || e == crate::lang::tx(PW_WRONG),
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
            let pw_bytes = pw.map(|pw| zip_password(path, raws, pw)).unwrap_or_default();
            let mut ar = open_zip(path)?;
            for r in wanted {
                // AES와 전통 방식(ZipCrypto) 모두 by_index_decrypt가 푼다.
                let opened = if r.encrypted {
                    ar.by_index_decrypt(r.idx, &pw_bytes)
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

/// zip 암호를 바이트로 바꾼다. 반디집 같은 한글 윈도우 프로그램은 암호를 CP949로,
/// 이 프로그램은 UTF-8로 쓴다. zip에는 어느 쪽인지 적혀 있지 않아 풀어 보고 고른다.
/// 둘 다 안 맞으면 UTF-8을 돌려주고, 틀린 암호라는 판정은 부른 쪽이 읽다가 한다.
fn zip_password(path: &Path, raws: &[Raw], pw: &str) -> Vec<u8> {
    let utf8 = pw.as_bytes().to_vec();
    let (cp949, _, unmappable) = encoding_rs::EUC_KR.encode(pw);
    if pw.is_ascii() || unmappable {
        return utf8;
    }
    static KNOWN: OnceLock<Mutex<HashMap<(PathBuf, u64, std::time::SystemTime, u64), bool>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    let key = pw_key(path, pw);
    if let Some(is_cp949) = key.as_ref().and_then(|k| known.lock().unwrap().get(k).copied()) {
        return if is_cp949 { cp949.into_owned() } else { utf8 };
    }
    // 가장 작은 암호 항목을 풀어 본다. 전통 방식은 암호 확인이 한 바이트뿐이라
    // 틀린 암호도 256번에 한 번은 통과하므로, 내용의 체크섬까지 봐야 한다.
    let Some(probe) = raws.iter().filter(|r| r.encrypted && !r.is_dir).min_by_key(|r| (r.size == 0, r.size)) else {
        return utf8;
    };
    let opens = |bytes: &[u8], limit: u64| -> bool {
        let Ok(mut ar) = open_zip(path) else { return false };
        let Ok(mut f) = ar.by_index_decrypt(probe.idx, bytes) else { return false };
        std::io::copy(&mut f.by_ref().take(limit), &mut std::io::sink()).is_ok()
    };
    let is_cp949 = match (opens(&cp949, GATE_LIMIT), opens(&utf8, GATE_LIMIT)) {
        (false, false) => return utf8,
        // 큰 파일의 앞부분만으로는 가릴 수 없으면 끝까지 읽어 체크섬으로 가린다.
        (true, true) => opens(&cp949, u64::MAX),
        (cp949_ok, _) => cp949_ok,
    };
    if let Some(key) = key {
        let mut known = known.lock().unwrap();
        if known.len() >= 64 {
            known.clear();
        }
        known.insert(key, is_cp949);
    }
    if is_cp949 { cp949.into_owned() } else { utf8 }
}

/// 이 파일에서 이 암호를 이미 확인했는지 기억할 때 쓰는 열쇠.
fn pw_key(path: &Path, pw: &str) -> Option<(PathBuf, u64, std::time::SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((path.to_path_buf(), m.len(), m.modified().ok()?, pw_fingerprint(pw)))
}

/// 암호 항목이 있으면 암호가 맞는지 확인한다 (목록을 보여 주기 전에 묻기 위해서).
fn gate(path: &Path, raws: &[Raw], pw: Option<&str>) -> Result<(), String> {
    let Some(first) = raws.iter().find(|r| r.encrypted && !r.is_dir) else {
        return Ok(());
    };
    let Some(pw) = pw else {
        return Err(crate::lang::tx(PW_REQUIRED).to_string());
    };
    let key = pw_key(path, pw);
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
            let mut f = match ar.by_index_decrypt(first.idx, &zip_password(path, raws, pw)) {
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
#[cfg(test)]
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
    // 같은 이름 항목이 여럿이면 첫 번째만 읽는다. 경로만으로 고르면
    // 중복 항목 내용이 뒤에 계속 붙어 크기가 불어나고 내용도 섞인다.
    let target_idx = e.idx;
    let mut buf = Vec::new();
    let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
        // 누적 크기도 상한을 넘지 않게 남은 만큼만 읽는다.
        let room = (max + 1).saturating_sub(buf.len() as u64);
        rd.take(room).read_to_end(&mut buf).map(|_| ()).map_err(|err| {
            if r.encrypted {
                crate::lang::tx(PW_WRONG).to_string()
            } else {
                tf!("압축 해제 실패: {err}"; err)
            }
        })
    };
    visit(path, &raws, pw, &|r| r.idx == target_idx, &mut sink)?;
    if buf.len() as u64 > max {
        return Err(crate::lang::tx("파일이 너무 큽니다").to_string());
    }
    Ok(buf)
}

/// 암호 없는 압축 파일에서 파일 하나를 읽는다.
#[cfg(test)]
pub fn read(path: &Path, inner: &str, max: u64) -> Result<Vec<u8>, String> {
    read_pw(path, inner, max, None)
}


/// 압축 내부 미디어 미리보기용으로 파일 하나와 같은 이름 자막을 임시 폴더에 푼다.
///
/// 선언 크기와 실제 풀린 크기를 모두 `max`로 검사한다. 자막은 4MiB까지만
/// 함께 풀고, 실패해도 미디어 재생은 막지 않는다. 취소하면 오류를 돌려주며
/// 호출 쪽이 임시 폴더를 지운다.
pub fn extract_preview_pw(
    path: &Path,
    inner: &str,
    dest_dir: &Path,
    media_name: &str,
    max: u64,
    pw: Option<&str>,
    cancel: &std::sync::atomic::AtomicBool,
    done: &std::sync::atomic::AtomicU64,
) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let inner = clean_inner(inner)?;
    let raws = scan(path, pw)?;
    let Some(media) = raws.iter().find(|e| e.path == inner && !e.is_dir) else {
        return Err(tf!("압축 파일 안에 없습니다: {inner}"; inner));
    };
    if media.size > max {
        return Err(tf!(
            "압축 안 파일이 너무 커서 임시로 풀지 않았습니다 ({} · 제한 {})",
            crate::format::fmt_size(media.size),
            crate::format::fmt_size(max)
        ));
    }
    if media.encrypted && pw.is_none() {
        return Err(crate::lang::tx(PW_REQUIRED).to_string());
    }
    let media_idx = media.idx;
    let parent = inner.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default();
    let stem = Path::new(&inner)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let subtitle_names: Vec<String> = ["srt", "vtt", "ko.srt", "kor.srt", "en.srt", "eng.srt", "ko.vtt", "en.vtt"]
        .iter()
        .map(|ext| {
            if parent.is_empty() {
                format!("{stem}.{ext}")
            } else {
                format!("{parent}/{stem}.{ext}")
            }
        })
        .collect();
    let subtitle = raws.iter().find(|e| {
        !e.is_dir
            && (!e.encrypted || pw.is_some())
            && e.size <= 4 * 1024 * 1024
            && subtitle_names.iter().any(|name| name.eq_ignore_ascii_case(&e.path))
    });
    let subtitle_idx = subtitle.map(|e| e.idx);
    let subtitle_ext = subtitle
        .and_then(|e| Path::new(&e.path).extension().map(|x| x.to_string_lossy().to_lowercase()))
        .unwrap_or_else(|| "srt".into());
    let media_stem = Path::new(media_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media".into());
    std::fs::create_dir_all(dest_dir).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
    let mut media_written = 0u64;
    let mut subtitle_written = 0u64;
    let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
        let is_media = r.idx == media_idx;
        let target = if is_media {
            dest_dir.join(media_name)
        } else {
            dest_dir.join(format!("{media_stem}.{subtitle_ext}"))
        };
        let limit = if is_media { max } else { 4 * 1024 * 1024 };
        let mut out = File::create(&target).map_err(|e| tf!("파일 만들기 실패: {e}"; e))?;
        let mut buf = [0u8; 65_536];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(crate::lang::tx("임시 압축 해제를 취소했습니다").to_string());
            }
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
            let written = if is_media { &mut media_written } else { &mut subtitle_written };
            *written += n as u64;
            if *written > limit {
                return Err(tf!(
                    "압축 안 파일이 너무 커서 임시로 풀지 않았습니다 ({} · 제한 {})",
                    crate::format::fmt_size(*written),
                    crate::format::fmt_size(limit)
                ));
            }
            out.write_all(&buf[..n]).map_err(|e| tf!("파일 쓰기 실패: {e}"; e))?;
            done.store(media_written + subtitle_written, Ordering::Relaxed);
        }
        Ok(())
    };
    visit(path, &raws, pw, &|r| r.idx == media_idx || Some(r.idx) == subtitle_idx, &mut sink)?;
    Ok(subtitle_idx.is_some())
}

/// 이름이 겹치면 "이름 (1).확장자" 식으로 빈 이름을 찾는다.
/// 깨진 심링크도 있는 것으로 본다: `exists()`는 링크를 따라가 false가 되어
/// 그 자리에 쓰면 링크 대상(폴더 밖일 수 있다)을 덮어쓴다.
fn resolve_conflict(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if candidate.symlink_metadata().is_err() {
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
        if candidate.symlink_metadata().is_err() {
            return candidate;
        }
        n += 1;
    }
}

/// zip 안 항목들을 여러 코어에 나눠 푼다 (병렬처리 옵션). 항목마다 zip을 따로 열어
/// 각자 위치에서 읽으므로 서로 막지 않는다. 7z는 솔리드 블록이라 차례로만 풀 수 있어
/// 이 길을 타지 않는다. 이름 겹침은 풀기 전에 차례로 정해 둔다.
fn extract_zip_parallel(path: &Path, raws: &[Raw], wanted: &[&Raw], prefix: &str, dest: &Path, pw: Option<&str>) -> Result<(), String> {
    const MAX_EXTRACT_BYTES: u64 = 64 * 1024 * 1024 * 1024;
    if pw.is_none() && wanted.iter().any(|r| r.encrypted) {
        return Err(crate::lang::tx(PW_REQUIRED).to_string());
    }
    let mut written_names: HashSet<String> = HashSet::new();
    let mut jobs: Vec<(usize, bool, PathBuf)> = Vec::with_capacity(wanted.len());
    for r in wanted {
        let rel = &r.path[prefix.len()..];
        let target = rel.split('/').fold(dest.to_path_buf(), |p, c| p.join(c));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
        }
        let target = if written_names.insert(rel.to_lowercase()) {
            target
        } else {
            let parent = target.parent().map(Path::to_path_buf).unwrap_or_else(|| dest.to_path_buf());
            let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            resolve_conflict(&parent, &name)
        };
        jobs.push((r.idx, r.encrypted, target));
    }
    let pw_bytes = pw.map(|pw| zip_password(path, raws, pw)).unwrap_or_default();
    let written_total = std::sync::atomic::AtomicU64::new(0);
    let results = crate::parallel::map_ordered(&jobs, |(idx, encrypted, target)| -> Result<(), String> {
        let mut ar = open_zip(path)?;
        let opened = if *encrypted {
            ar.by_index_decrypt(*idx, &pw_bytes)
        } else {
            ar.by_index(*idx)
        };
        let mut f = match opened {
            Ok(f) => f,
            Err(zip::result::ZipError::InvalidPassword) => return Err(crate::lang::tx(PW_WRONG).to_string()),
            Err(e) => return Err(tf!("읽기 실패: {e}"; e)),
        };
        let mut out = File::create(target).map_err(|e| tf!("파일 만들기 실패: {e}"; e))?;
        let mut buf = [0u8; 65_536];
        loop {
            let n = f.read(&mut buf).map_err(|e| {
                if *encrypted {
                    crate::lang::tx(PW_WRONG).to_string()
                } else {
                    tf!("압축 해제 실패: {e}"; e)
                }
            })?;
            if n == 0 {
                break;
            }
            if written_total.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed) + n as u64 > MAX_EXTRACT_BYTES {
                return Err(crate::lang::tx("압축을 풀면 너무 커집니다 (64GB 넘음)").into());
            }
            out.write_all(&buf[..n]).map_err(|e| tf!("파일 쓰기 실패: {e}"; e))?;
        }
        Ok(())
    });
    results.into_iter().collect()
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
    // 풀기 전에 항목 수·총량을 본다 (zip 폭탄 방지). 실제 쓴 양도 아래에서 센다.
    const MAX_EXTRACT_ENTRIES: usize = 200_000;
    const MAX_EXTRACT_BYTES: u64 = 64 * 1024 * 1024 * 1024;
    let wanted: Vec<&Raw> = raws
        .iter()
        .filter(|e| !e.is_dir && (if is_file { e.path == inner } else { e.path.starts_with(prefix.as_str()) }))
        .collect();
    if wanted.len() > MAX_EXTRACT_ENTRIES {
        return Err(tf!("압축 파일 안 항목이 너무 많습니다 ({}개)", wanted.len()));
    }
    // 같은 이름 항목이 여럿이면 파일 하나 풀기는 첫 번째만, 폴더 풀기는
    // 아래에서 이름을 바꿔 나란히 둔다 (덮어쓰지 않는다).
    let total: u64 = wanted.iter().map(|e| e.size).sum();
    if !is_file && total > MAX_EXTRACT_BYTES {
        return Err(crate::lang::tx("압축을 풀면 너무 커집니다 (64GB 넘음)").into());
    }
    let first_idx = wanted.first().map(|e| e.idx);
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
        // 병렬처리: zip이고 항목이 여럿이면 코어에 나눠 푼다.
        if !is_file && kind_of(path) == Some(Kind::Zip) && wanted.len() >= 8 && crate::parallel::workers() > 1 {
            return extract_zip_parallel(path, &raws, &wanted, &prefix, &dest, pw);
        }
        let mut written_total: u64 = 0;
        let mut written_names: HashSet<String> = HashSet::new();
        let mut sink = |r: &Raw, rd: &mut dyn Read| -> Result<(), String> {
            let target = if is_file {
                dest.clone()
            } else {
                let rel = &r.path[prefix.len()..];
                let t = rel.split('/').fold(dest.clone(), |p, c| p.join(c));
                if let Some(parent) = t.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
                }
                // 중복 항목(대소문자만 다른 것 포함)은 덮어쓰지 않고 새 이름으로 둔다.
                if written_names.insert(rel.to_lowercase()) {
                    t
                } else {
                    let parent = t.parent().map(Path::to_path_buf).unwrap_or_else(|| dest.clone());
                    let name = t.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    resolve_conflict(&parent, &name)
                }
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
                written_total += n as u64;
                if written_total > MAX_EXTRACT_BYTES {
                    return Err(crate::lang::tx("압축을 풀면 너무 커집니다 (64GB 넘음)").into());
                }
                out.write_all(&buf[..n]).map_err(|e| tf!("파일 쓰기 실패: {e}"; e))?;
            }
            Ok(())
        };
        visit(
            path,
            &raws,
            pw,
            &|r| if is_file { Some(r.idx) == first_idx } else { r.path.starts_with(prefix.as_str()) },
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
#[cfg(test)]
pub fn extract_to(path: &Path, inner: &str, dest_dir: &Path) -> Result<PathBuf, String> {
    extract_to_pw(path, inner, dest_dir, None)
}

/// 안에서 고칠 수 없는 압축 파일이면 그 까닭. 고칠 수 있으면 None.
/// 화면이 먼저 알려 주려고 쓴다. 실제 고치기 함수들도 같은 검사를 한다.
/// 7z 계열은 읽기 전용으로 두고, 암호가 걸린 zip은 암호를 벗기지 않도록 거절한다.
pub fn edit_blocked(path: &Path) -> Option<String> {
    match kind_of(path) {
        Some(Kind::SevenZ) => Some(
            crate::lang::tx("7z 압축 파일은 안에서 바꿀 수 없습니다 (읽기 전용). 풀어서 고친 뒤 다시 압축하세요.").into(),
        ),
        Some(Kind::Zip) if is_split(path) => Some(
            crate::lang::tx("분할 압축 파일은 안에서 바꿀 수 없습니다 (읽기 전용). 풀어서 고친 뒤 다시 압축하세요.").into(),
        ),
        Some(Kind::Zip) if needs_password(path) => Some(
            crate::lang::tx("암호가 걸린 압축 파일은 안에서 바꿀 수 없습니다. 암호를 풀어 다시 압축한 뒤 고치세요.").into(),
        ),
        Some(Kind::Zip) => None,
        None => Some(crate::lang::tx("zip 파일만 안에서 바꿀 수 있습니다.").into()),
    }
}

fn edit_err(e: impl std::fmt::Display) -> String {
    tf!("압축 파일을 고치지 못했습니다: {e}"; e)
}

/// 재작성할 때 항목 하나를 어떻게 할지.
enum Keep {
    /// 원래 이름 그대로.
    Same,
    /// 빼고 쓴다 (삭제).
    Drop,
    /// 이 이름으로 쓴다 (이름 변경). 폴더면 끝의 '/'는 쓰기 쪽이 붙인다.
    As(String),
}

/// zip 항목 하나의 정보. `raw`는 원래 이름(CP949면 풀어 읽은 글자),
/// `path`는 안전 검사를 통과한 정리된 경로다. 위험한 이름이면 None이고,
/// 그런 항목은 목록에 안 보이지만 고칠 때 조용히 지우지 않고 그대로 옮긴다.
struct Meta {
    idx: usize,
    raw: String,
    path: Option<String>,
    is_dir: bool,
}

fn zip_metas(ar: &mut zip::ZipArchive<PartReader>) -> Result<Vec<Meta>, String> {
    let mut out = Vec::with_capacity(ar.len());
    for idx in 0..ar.len() {
        let f = ar.by_index_raw(idx).map_err(edit_err)?;
        if f.encrypted() {
            return Err(crate::lang::tx(
                "암호가 걸린 압축 파일은 안에서 바꿀 수 없습니다. 암호를 풀어 다시 압축한 뒤 고치세요.",
            )
            .into());
        }
        let raw = decode_name(f.name_raw());
        let is_dir = f.is_dir() || raw.ends_with('/') || raw.ends_with('\\');
        out.push(Meta { idx, path: safe_path(&raw), raw, is_dir });
    }
    Ok(out)
}

/// 같은 폴더에 임시 파일을 새로 만든다. 이름이 겹치면 다른 번호로 다시 시도한다.
fn create_temp(zip_path: &Path) -> Result<(PathBuf, File), String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    for _ in 0..100 {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut name = zip_path.as_os_str().to_owned();
        name.push(format!(".{}-{n}.tmp", std::process::id()));
        let temp = PathBuf::from(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(edit_err(e)),
        }
    }
    Err(edit_err(crate::lang::tx("임시 파일을 만들 수 없습니다")))
}

/// zip을 임시 파일에 다시 쓴 다음 원본과 바꿔치기한다.
/// 중간에 실패하면 임시 파일만 지우고 원본은 그대로다.
/// 남기는 항목은 압축된 바이트를 그대로 옮기므로 다시 압축하지 않고,
/// 이 프로그램이 풀 수 없는 압축 방식의 항목도 그대로 남는다.
/// `plan`은 항목 목록과 원본·쓰기 쪽을 받아 `copy_entries`로 남길 것을 쓰고
/// 더 넣을 것을 쓰면 된다. 마지막 인수는 임시 파일 경로다(자기 자신을 넣지 않게).
fn rewrite_zip<T>(
    zip_path: &Path,
    plan: impl FnOnce(&[Meta], &mut zip::ZipArchive<PartReader>, &mut zip::ZipWriter<File>, &Path) -> Result<T, String>,
) -> Result<T, String> {
    if kind_of(zip_path) != Some(Kind::Zip) {
        return Err(edit_blocked(zip_path).unwrap_or_default());
    }
    let mut src = open_zip(zip_path)?;
    let metas = zip_metas(&mut src)?;
    let comment = src.comment().to_vec();
    let (temp, file) = create_temp(zip_path)?;
    let written = (|| -> Result<T, String> {
        let mut writer = zip::ZipWriter::new(file);
        writer.set_raw_comment(comment.into_boxed_slice());
        let out = plan(&metas, &mut src, &mut writer, &temp)?;
        let file = writer.finish().map_err(edit_err)?;
        file.sync_all().map_err(edit_err)?;
        Ok(out)
    })();
    // 윈도우에서는 열어 둔 파일을 바꿔치기할 수 없어 먼저 닫는다.
    drop(src);
    match written {
        Ok(out) => {
            if let Ok(meta) = std::fs::metadata(zip_path) {
                let _ = std::fs::set_permissions(&temp, meta.permissions());
            }
            match std::fs::rename(&temp, zip_path) {
                Ok(()) => Ok(out),
                Err(e) => {
                    let _ = std::fs::remove_file(&temp);
                    Err(edit_err(e))
                }
            }
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// `keeps`대로 항목들을 새 zip에 옮긴다. 파일은 압축된 채로, 폴더는 이름과 날짜만 옮긴다.
fn copy_entries(
    src: &mut zip::ZipArchive<PartReader>,
    writer: &mut zip::ZipWriter<File>,
    metas: &[Meta],
    keeps: &[Keep],
) -> Result<(), String> {
    for (meta, keep) in metas.iter().zip(keeps) {
        let name = match keep {
            Keep::Drop => continue,
            Keep::Same => meta.raw.replace('\\', "/"),
            Keep::As(name) => name.clone(),
        };
        let entry = src.by_index_raw(meta.idx).map_err(edit_err)?;
        if meta.is_dir {
            let mut options = zip::write::SimpleFileOptions::default()
                .unix_permissions(entry.unix_mode().unwrap_or(0o755));
            if let Some(mtime) = entry.last_modified().filter(|m| m.is_valid()) {
                options = options.last_modified_time(mtime);
            }
            writer.add_directory(name.trim_end_matches('/'), options).map_err(edit_err)?;
        } else {
            writer.raw_copy_file_rename(entry, name).map_err(edit_err)?;
        }
    }
    Ok(())
}

/// 이미 있는 이름들(소문자로 바꾼 전체 경로와 그 상위 폴더들).
/// 폴더 항목이 따로 없어도 파일 경로에서 폴더가 있는 것으로 본다.
fn taken_names(metas: &[Meta]) -> HashSet<String> {
    let mut taken = HashSet::new();
    for meta in metas {
        let Some(path) = &meta.path else { continue };
        let mut prefix = String::new();
        for part in path.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            taken.insert(prefix.to_lowercase());
        }
    }
    taken
}

/// `inner_dir` 아래 `name`이 겹치면 "이름 (2).확장자" 식으로 빈 이름을 찾아 전체 경로를 돌려준다.
fn numbered_name(taken: &mut HashSet<String>, inner_dir: &str, name: &str, is_dir: bool) -> String {
    let join = |n: &str| if inner_dir.is_empty() { n.to_string() } else { format!("{inner_dir}/{n}") };
    let mut candidate = name.to_string();
    let mut n = 2;
    while !taken.insert(join(&candidate).to_lowercase()) {
        candidate = match name.rsplit_once('.') {
            Some((stem, ext)) if !is_dir && !stem.is_empty() => format!("{stem} ({n}).{ext}"),
            _ => format!("{name} ({n})"),
        };
        n += 1;
    }
    join(&candidate)
}

/// 원본 파일·폴더를 `dest` 자리(압축 안 전체 경로)에 쓴다. 폴더는 재귀로 넣고 링크는 따라가지 않는다.
/// 고치는 중인 zip 자신과 임시 파일은 건너뛴다 (zip이 든 폴더를 통째로 넣을 때).
fn write_source(
    writer: &mut zip::ZipWriter<File>,
    source: &Path,
    dest: &str,
    skip: &[&Path],
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(source).map_err(edit_err)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let same = |p: &Path| {
        source == p
            || (source.file_name() == p.file_name()
                && matches!(
                    (std::fs::canonicalize(source), std::fs::canonicalize(p)),
                    (Ok(a), Ok(b)) if a == b
                ))
    };
    if skip.iter().any(|p| same(p)) {
        return Ok(());
    }
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    if meta.is_dir() {
        writer.add_directory(dest, options).map_err(edit_err)?;
        let mut children: Vec<PathBuf> = std::fs::read_dir(source)
            .map_err(edit_err)?
            .map(|e| e.map(|e| e.path()).map_err(edit_err))
            .collect::<Result<_, _>>()?;
        children.sort();
        for child in children {
            let name = child.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !name.is_empty() {
                write_source(writer, &child, &format!("{dest}/{name}"), skip)?;
            }
        }
    } else if meta.is_file() {
        writer.start_file(dest, options).map_err(edit_err)?;
        let mut input = File::open(source).map_err(edit_err)?;
        std::io::copy(&mut input, writer).map_err(edit_err)?;
    }
    Ok(())
}

/// zip 안 `inner_dir` 폴더에 파일·폴더를 넣는다. 폴더는 재귀로 넣고,
/// 같은 이름이 있으면 번호를 붙여 둘 다 둔다. 넣은 개수를 돌려준다.
pub fn add_to_zip_at(zip_path: &Path, inner_dir: &str, files: &[PathBuf]) -> Result<usize, String> {
    let inner = clean_inner(inner_dir)?;
    if files.is_empty() {
        return Err(crate::lang::tx("넣을 파일이 없습니다").into());
    }
    for source in files {
        if source.file_name().is_none() || source.symlink_metadata().is_err() {
            return Err(tf!("넣을 파일이 없습니다: {}", source.display()));
        }
    }
    rewrite_zip(zip_path, |metas, src, writer, temp| {
        copy_entries(src, writer, metas, &vec_same(metas.len()))?;
        let mut taken = taken_names(metas);
        let mut added = 0;
        for source in files {
            if source == zip_path || source == temp {
                continue;
            }
            let name = source.file_name().unwrap().to_string_lossy().into_owned();
            let is_dir = source.is_dir() && !source.is_symlink();
            let dest = numbered_name(&mut taken, &inner, &name, is_dir);
            write_source(writer, source, &dest, &[zip_path, temp])?;
            added += 1;
        }
        if added == 0 {
            return Err(crate::lang::tx("넣을 파일이 없습니다").into());
        }
        Ok(added)
    })
}

fn vec_same(n: usize) -> Vec<Keep> {
    (0..n).map(|_| Keep::Same).collect()
}

/// zip 맨 위에 파일·폴더를 넣는다.
#[cfg(test)]
pub fn add_to_zip(zip_path: &Path, files: &[PathBuf]) -> Result<usize, String> {
    add_to_zip_at(zip_path, "", files)
}

/// 대소문자를 가리지 않고 `path`가 `target` 자신이거나 그 아래인지.
/// 목록이 대소문자만 다른 이름을 하나로 합쳐 보이므로 삭제·이름 변경도 그렇게 맞춘다.
fn at_or_under(path: &str, target: &str) -> bool {
    let (path, target) = (path.to_lowercase(), target.to_lowercase());
    path == target || path.starts_with(&format!("{target}/"))
}

/// zip 안의 파일·폴더들을 지운다. 폴더는 아래까지 함께 지운다. 지운 개수를 돌려준다.
/// 휴지통이 없어 되돌릴 수 없으므로 화면 쪽에서 먼저 묻는다.
pub fn delete_from_zip(zip_path: &Path, inners: &[String]) -> Result<usize, String> {
    let mut targets = Vec::new();
    for inner in inners {
        let inner = clean_inner(inner)?;
        if inner.is_empty() {
            return Err(crate::lang::tx("지울 항목을 고르세요").into());
        }
        targets.push(inner);
    }
    if targets.is_empty() {
        return Err(crate::lang::tx("지울 항목을 고르세요").into());
    }
    rewrite_zip(zip_path, |metas, src, writer, _temp| {
        for target in &targets {
            if !metas.iter().any(|m| m.path.as_deref().is_some_and(|p| at_or_under(p, target))) {
                return Err(tf!("압축 파일 안에 없습니다: {inner}"; inner = target));
            }
        }
        let keeps: Vec<Keep> = metas
            .iter()
            .map(|m| match &m.path {
                Some(p) if targets.iter().any(|t| at_or_under(p, t)) => Keep::Drop,
                _ => Keep::Same,
            })
            .collect();
        copy_entries(src, writer, metas, &keeps)?;
        Ok(targets.len())
    })
}

/// zip 안 항목 하나의 이름을 바꾼다. 폴더면 아래 항목들의 경로도 함께 바뀐다.
/// `new_name`은 이름 하나만 받는다 (다른 폴더로 옮기기는 안 된다).
pub fn rename_in_zip(zip_path: &Path, inner: &str, new_name: &str) -> Result<(), String> {
    crate::fs_ops::validate_name(new_name)?;
    let inner = clean_inner(inner)?;
    if inner.is_empty() {
        return Err(crate::lang::tx("이름을 바꿀 항목을 고르세요").into());
    }
    let parent = inner.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    let new_full = if parent.is_empty() { new_name.to_string() } else { format!("{parent}/{new_name}") };
    let depth = inner.split('/').count();
    rewrite_zip(zip_path, |metas, src, writer, _temp| {
        if !metas.iter().any(|m| m.path.as_deref().is_some_and(|p| at_or_under(p, &inner))) {
            return Err(tf!("압축 파일 안에 없습니다: {inner}"; inner));
        }
        // 대소문자만 바꾸는 것은 겹침이 아니다.
        if new_full.to_lowercase() != inner.to_lowercase() && taken_names(metas).contains(&new_full.to_lowercase()) {
            return Err(tf!("같은 이름이 이미 있습니다: {new_name}"; new_name));
        }
        let keeps: Vec<Keep> = metas
            .iter()
            .map(|m| match &m.path {
                Some(p) if at_or_under(p, &inner) => {
                    let rest: Vec<&str> = p.split('/').skip(depth).collect();
                    if rest.is_empty() {
                        Keep::As(new_full.clone())
                    } else {
                        Keep::As(format!("{new_full}/{}", rest.join("/")))
                    }
                }
                _ => Keep::Same,
            })
            .collect();
        copy_entries(src, writer, metas, &keeps)
    })
}

/// zip 안 `inner_dir` 아래에 새 폴더를 만든다. 겹치면 번호를 붙이고 실제 이름을 돌려준다.
pub fn new_folder_in_zip(zip_path: &Path, inner_dir: &str, name: &str) -> Result<String, String> {
    crate::fs_ops::validate_name(name)?;
    let inner = clean_inner(inner_dir)?;
    rewrite_zip(zip_path, |metas, src, writer, _temp| {
        copy_entries(src, writer, metas, &vec_same(metas.len()))?;
        let mut taken = taken_names(metas);
        let dest = numbered_name(&mut taken, &inner, name, true);
        let options = zip::write::SimpleFileOptions::default();
        writer.add_directory(&dest, options).map_err(edit_err)?;
        Ok(dest.rsplit('/').next().unwrap_or(&dest).to_string())
    })
}


/// 만들 압축 형식. TAR은 묶기만 하고 압축·암호가 없다.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CreateFormat {
    Zip,
    SevenZ,
    Tar,
}

impl CreateFormat {
    pub fn ext(self) -> &'static str {
        match self {
            CreateFormat::Zip => "zip",
            CreateFormat::SevenZ => "7z",
            CreateFormat::Tar => "tar",
        }
    }
}

/// 압축 만들기 옵션. `split_bytes`가 있으면 결과를 `이름.zip.001`, `.002`…로 나눈다.
#[derive(Clone, Debug)]
pub struct CreateOptions {
    pub format: CreateFormat,
    pub password: Option<String>,
    pub split_bytes: Option<u64>,
}

impl Default for CreateOptions {
    fn default() -> Self {
        CreateOptions { format: CreateFormat::Zip, password: None, split_bytes: None }
    }
}

struct SourceEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    size: u64,
    modified: u64,
}

fn collect_sources(sources: &[PathBuf], skip: &Path) -> Result<Vec<SourceEntry>, String> {
    fn walk(path: &Path, base: &Path, skip: &Path, out: &mut Vec<SourceEntry>) -> Result<(), String> {
        let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Ok(());
        }
        if std::fs::canonicalize(path).map(|p| p == skip).unwrap_or(false) {
            return Ok(());
        }
        let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
        let name = rel.to_string_lossy().replace('\\', "/");
        if name.is_empty() {
            return Ok(());
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if meta.is_dir() {
            out.push(SourceEntry { path: path.to_path_buf(), name, is_dir: true, size: 0, modified });
            let mut children: Vec<PathBuf> = std::fs::read_dir(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .map(|e| e.map(|e| e.path()).map_err(|e| e.to_string()))
                .collect::<Result<_, _>>()?;
            children.sort();
            for child in children {
                walk(&child, base, skip, out)?;
            }
        } else if meta.is_file() {
            out.push(SourceEntry { path: path.to_path_buf(), name, is_dir: false, size: meta.len(), modified });
        }
        Ok(())
    }
    let mut out = Vec::new();
    for source in sources {
        let base = source.parent().unwrap_or_else(|| Path::new(""));
        walk(source, base, skip, &mut out)?;
    }
    if out.is_empty() {
        return Err(crate::lang::tx("압축할 파일이 없습니다").to_string());
    }
    Ok(out)
}

fn write_zip_entries(file: File, entries: &[SourceEntry], password: Option<&str>) -> Result<(), String> {
    let mut zip = zip::ZipWriter::new(file);
    for entry in entries {
        if entry.is_dir {
            let options = zip::write::SimpleFileOptions::default().large_file(true);
            zip.add_directory(&entry.name, options).map_err(|e| e.to_string())?;
        } else if let Some(pw) = password {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(true)
                .with_aes_encryption(zip::AesMode::Aes256, pw);
            zip.start_file(&entry.name, options).map_err(|e| e.to_string())?;
            let mut input = File::open(&entry.path).map_err(|e| e.to_string())?;
            std::io::copy(&mut input, &mut zip).map_err(|e| e.to_string())?;
        } else {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(true);
            zip.start_file(&entry.name, options).map_err(|e| e.to_string())?;
            let mut input = File::open(&entry.path).map_err(|e| e.to_string())?;
            std::io::copy(&mut input, &mut zip).map_err(|e| e.to_string())?;
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn write_7z_entries(file: File, entries: &[SourceEntry], password: Option<&str>) -> Result<(), String> {
    use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
    let mut writer = ArchiveWriter::new(file).map_err(|e| e.to_string())?;
    if let Some(pw) = password {
        writer.set_content_methods(vec![AesEncoderOptions::new(pw.into()).into(), Lzma2Options::default().into()]);
        writer.set_encrypt_header(true);
    }
    for entry in entries {
        if entry.is_dir {
            writer
                .push_archive_entry::<&[u8]>(ArchiveEntry::new_directory(&entry.name), None)
                .map_err(|e| e.to_string())?;
        } else {
            let input = File::open(&entry.path).map_err(|e| e.to_string())?;
            writer
                .push_archive_entry(ArchiveEntry::new_file(&entry.name), Some(input))
                .map_err(|e| e.to_string())?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// ustar 헤더 한 칸을 8진수 글자로 채운다.
fn tar_octal(field: &mut [u8], value: u64) {
    let text = format!("{:0width$o}", value, width = field.len() - 1);
    let bytes = text.as_bytes();
    let width = field.len() - 1;
    let start = width - bytes.len().min(width);
    field[start..width].copy_from_slice(&bytes[bytes.len().saturating_sub(width)..]);
}

fn write_tar_entries(mut file: File, entries: &[SourceEntry]) -> Result<(), String> {
    for entry in entries {
        let name = if entry.is_dir { format!("{}/", entry.name.trim_end_matches('/')) } else { entry.name.clone() };
        // ustar는 이름 100자 + 접두사 155자까지. 넘으면 pax 확장 헤더로 긴 이름을 적는다.
        if name.len() > 100 {
            let pax = format!("{} path={}\n", name.len() + 14, name);
            // 길이 숫자의 자릿수가 바뀌면 전체 길이를 다시 맞춘다.
            let mut record = pax;
            loop {
                let total = record.len();
                let fixed = format!("{total} path={name}\n");
                if fixed.len() == total {
                    record = fixed;
                    break;
                }
                record = fixed;
            }
            write_tar_header(&mut file, "PaxHeaders.0/rs-alldir", record.len() as u64, 0, b'x')?;
            file.write_all(record.as_bytes()).map_err(|e| e.to_string())?;
            pad_tar(&mut file, record.len() as u64)?;
        }
        let short: String = name.chars().take_while(|_| true).collect();
        let header_name = if short.len() > 100 { &short[short.len() - 100..] } else { &short };
        // 바이트 경계가 아닌 곳에서 자르면 깨지므로 글자 단위로 줄인다.
        let mut header_name = header_name.to_string();
        while header_name.len() > 100 {
            header_name.remove(0);
        }
        write_tar_header(&mut file, &header_name, if entry.is_dir { 0 } else { entry.size }, entry.modified, if entry.is_dir { b'5' } else { b'0' })?;
        if !entry.is_dir {
            let mut input = File::open(&entry.path).map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut input, &mut file).map_err(|e| e.to_string())?;
            if copied != entry.size {
                return Err(tf!("압축하는 동안 파일이 바뀌었습니다: {}", entry.path.display()));
            }
            pad_tar(&mut file, entry.size)?;
        }
    }
    file.write_all(&[0u8; 1024]).map_err(|e| e.to_string())?;
    Ok(())
}

fn pad_tar(file: &mut File, size: u64) -> Result<(), String> {
    let pad = (512 - (size % 512)) % 512;
    if pad > 0 {
        file.write_all(&vec![0u8; pad as usize]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn write_tar_header(file: &mut File, name: &str, size: u64, modified: u64, kind: u8) -> Result<(), String> {
    let mut header = [0u8; 512];
    let name_bytes = name.as_bytes();
    header[..name_bytes.len().min(100)].copy_from_slice(&name_bytes[..name_bytes.len().min(100)]);
    tar_octal(&mut header[100..108], 0o644);
    tar_octal(&mut header[108..116], 0);
    tar_octal(&mut header[116..124], 0);
    tar_octal(&mut header[124..136], size);
    tar_octal(&mut header[136..148], modified);
    header[148..156].fill(b' ');
    header[156] = kind;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let checksum: u32 = header.iter().map(|b| *b as u32).sum();
    let text = format!("{checksum:06o}\0 ");
    header[148..156].copy_from_slice(text.as_bytes());
    file.write_all(&header).map_err(|e| e.to_string())
}

fn split_file(source: &Path, dest: &Path, split_bytes: u64) -> Result<Vec<PathBuf>, String> {
    let mut input = File::open(source).map_err(|e| e.to_string())?;
    let mut parts = Vec::new();
    let mut index = 1usize;
    loop {
        let part = PathBuf::from(format!("{}.{index:03}", dest.display()));
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut std::io::Read::by_ref(&mut input).take(split_bytes), &mut output).map_err(|e| e.to_string())?;
        if copied == 0 && !parts.is_empty() {
            drop(output);
            let _ = std::fs::remove_file(&part);
            break;
        }
        parts.push(part);
        index += 1;
        if copied < split_bytes {
            break;
        }
    }
    Ok(parts)
}

/// 고른 파일·폴더를 옵션대로 압축한다. 나눈 경우 조각 경로들을 돌려준다.
/// 이미 있는 파일은 덮어쓰지 않고, 실패하면 만들다 만 것을 지운다.
pub fn create_archive(sources: &[PathBuf], dest: &Path, options: &CreateOptions) -> Result<Vec<PathBuf>, String> {
    if sources.is_empty() {
        return Err(crate::lang::tx("압축할 파일이 없습니다").to_string());
    }
    if options.format == CreateFormat::Tar && options.password.as_deref().is_some_and(|p| !p.is_empty()) {
        return Err(crate::lang::tx("TAR 형식은 비밀번호를 걸 수 없습니다. ZIP이나 7z를 고르세요").to_string());
    }
    if options.split_bytes == Some(0) {
        return Err(crate::lang::tx("나눌 크기는 0보다 커야 합니다").to_string());
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    // 나누면 임시 파일에 먼저 만들고 조각으로 자른다. 조각이 이미 있으면 시작 전에 알린다.
    let work = if options.split_bytes.is_some() {
        let first = PathBuf::from(format!("{}.001", dest.display()));
        if first.exists() {
            return Err(tf!("같은 이름이 이미 있습니다: {}", first.display()));
        }
        crate::fs_ops::unique_dest(parent, ".rsalldir-archive.tmp")
    } else {
        dest.to_path_buf()
    };
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&work).map_err(|e| tf!("압축 파일을 만들 수 없습니다: {e}"; e))?;
    let work_abs = std::fs::canonicalize(&work).unwrap_or_else(|_| work.clone());
    let written = (|| -> Result<Vec<PathBuf>, String> {
        let entries = collect_sources(sources, &work_abs)?;
        let password = options.password.as_deref().filter(|p| !p.is_empty());
        match options.format {
            CreateFormat::Zip => write_zip_entries(file, &entries, password)?,
            CreateFormat::SevenZ => write_7z_entries(file, &entries, password)?,
            CreateFormat::Tar => write_tar_entries(file, &entries)?,
        }
        match options.split_bytes {
            Some(split) => split_file(&work, dest, split),
            None => Ok(vec![dest.to_path_buf()]),
        }
    })();
    if options.split_bytes.is_some() {
        let _ = std::fs::remove_file(&work);
    }
    match written {
        Ok(parts) => Ok(parts),
        Err(e) => {
            if options.split_bytes.is_none() {
                let _ = std::fs::remove_file(dest);
            } else {
                for index in 1..1000 {
                    let part = PathBuf::from(format!("{}.{index:03}", dest.display()));
                    if std::fs::remove_file(&part).is_err() {
                        break;
                    }
                }
            }
            Err(tf!("압축하지 못했습니다: {e}"; e))
        }
    }
}

/// 고른 파일·폴더를 `dest` zip 하나로 묶는다. 폴더는 재귀로 넣고,
/// 항목 이름은 각 원본의 부모 폴더 기준 상대 경로다. 링크는 따라가지 않는다.
/// 이미 있는 `dest`는 덮어쓰지 않고, 실패하면 만들다 만 zip을 지운다.
#[cfg(test)]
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

#[cfg(test)]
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
    fn split_archives_open_from_any_part() {
        let d = temp_dir("split");
        // 이름.zip.001/.002/.003: 어느 조각을 열어도 전체가 보인다.
        let whole = d.join("whole.zip");
        make_zip(&whole, &[("a.txt", &vec![b'x'; 5000]), ("dir/b.txt", b"hello")]);
        let bytes = std::fs::read(&whole).unwrap();
        let third = bytes.len() / 3;
        for (n, chunk) in [&bytes[..third], &bytes[third..third * 2], &bytes[third * 2..]].iter().enumerate() {
            std::fs::write(d.join(format!("book.zip.{:03}", n + 1)), chunk).unwrap();
        }
        for part in ["book.zip.001", "book.zip.002", "book.zip.003"] {
            let p = d.join(part);
            assert!(is_archive(&p) && is_split(&p), "{part}");
            let items = list(&p, "").unwrap();
            assert_eq!(items.len(), 2, "{part}");
            assert_eq!(read(&p, "dir/b.txt", 100).unwrap(), b"hello", "{part}");
        }
        // 분할은 읽기 전용이다.
        assert!(edit_blocked(&d.join("book.zip.001")).is_some());
        // 이름.001 꼴은 마법 숫자로 알아낸다.
        std::fs::write(d.join("plain.001"), &bytes[..third]).unwrap();
        std::fs::write(d.join("plain.002"), &bytes[third..]).unwrap();
        assert!(is_archive(&d.join("plain.001")));
        assert_eq!(read(&d.join("plain.002"), "dir/b.txt", 100).unwrap(), b"hello");
        // 옛 분할 zip: 이름.z01 + 이름.zip.
        std::fs::write(d.join("old.z01"), &bytes[..third]).unwrap();
        std::fs::write(d.join("old.zip"), &bytes[third..]).unwrap();
        assert_eq!(read(&d.join("old.zip"), "dir/b.txt", 100).unwrap(), b"hello");
        assert_eq!(read(&d.join("old.z01"), "dir/b.txt", 100).unwrap(), b"hello");
        // 7z 분할도 같다.
        let whole7 = d.join("whole.7z");
        make_7z(&whole7, &[("a.txt", &vec![b'y'; 4000])], None, false);
        let bytes7 = std::fs::read(&whole7).unwrap();
        let half = bytes7.len() / 2;
        std::fs::write(d.join("pack.7z.001"), &bytes7[..half]).unwrap();
        std::fs::write(d.join("pack.7z.002"), &bytes7[half..]).unwrap();
        assert_eq!(read(&d.join("pack.7z.001"), "a.txt", 100_000).unwrap().len(), 4000);
        // 중간 조각이 빠지면 어느 조각이 없는지 알려 준다.
        std::fs::remove_file(d.join("book.zip.002")).unwrap();
        let err = list(&d.join("book.zip.001"), "").unwrap_err();
        assert!(err.contains("book.zip.002"), "{err}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn extensions_cover_zip_and_7z_families() {
        assert!(is_archive(Path::new("a.ZIP")) && is_zip(Path::new("book.cbz")));
        assert!(is_archive(Path::new("a.7z")) && is_sevenz(Path::new("book.CB7")));
        assert!(!is_archive(Path::new("a.rar")));
        assert!(!is_archive(Path::new("a")));
    }


    #[test]
    fn preview_extracts_media_and_same_name_subtitle_with_limits() {
        let d = temp_dir("preview_media");
        let zip = d.join("media.zip");
        make_zip(&zip, &[("clip/movie.mp4", b"video-bytes"), ("clip/movie.ko.srt", b"subtitle")]);
        let out = d.join("out");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let done = std::sync::atomic::AtomicU64::new(0);
        assert!(extract_preview_pw(&zip, "clip/movie.mp4", &out, "movie.mp4", 1024, None, &cancel, &done).unwrap());
        assert_eq!(std::fs::read(out.join("movie.mp4")).unwrap(), b"video-bytes");
        assert_eq!(std::fs::read(out.join("movie.srt")).unwrap(), b"subtitle");
        assert!(done.load(std::sync::atomic::Ordering::Relaxed) > 0);
        let err = extract_preview_pw(&zip, "clip/movie.mp4", &d.join("small"), "movie.mp4", 4, None, &cancel, &done).unwrap_err();
        assert!(err.contains("제한"), "{err}");
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let err = extract_preview_pw(&zip, "clip/movie.mp4", &d.join("cancel"), "movie.mp4", 1024, None, &cancel, &done).unwrap_err();
        assert!(err.contains("취소"), "{err}");
    }

    #[test]
    fn creating_7z_tar_password_and_split_archives() {
        let d = temp_dir("create_options");
        std::fs::create_dir_all(d.join("폴더")).unwrap();
        std::fs::write(d.join("폴더").join("a.txt"), (0..3000).map(|i| (i * 37 % 251) as u8).collect::<Vec<_>>()).unwrap();
        std::fs::write(d.join("b.txt"), "hello").unwrap();
        let sources = vec![d.join("폴더"), d.join("b.txt")];

        let seven = d.join("pack.7z");
        let opts = CreateOptions { format: CreateFormat::SevenZ, password: Some("pw1234".into()), split_bytes: None };
        assert_eq!(create_archive(&sources, &seven, &opts).unwrap(), vec![seven.clone()]);
        assert!(needs_password(&seven));
        assert_eq!(read_pw(&seven, "폴더/a.txt", 4000, Some("pw1234")).unwrap().len(), 3000);
        assert!(read_pw(&seven, "b.txt", 100, Some("틀림")).is_err());

        let zip = d.join("pack.zip");
        let opts = CreateOptions { format: CreateFormat::Zip, password: Some("pw1234".into()), split_bytes: Some(700) };
        let parts = create_archive(&sources, &zip, &opts).unwrap();
        assert!(parts.len() > 1, "{parts:?}");
        assert!(parts.iter().all(|part| std::fs::metadata(part).unwrap().len() <= 700));
        assert!(!zip.exists());
        let joined = d.join("joined.zip");
        let mut out = File::create(&joined).unwrap();
        for part in &parts {
            out.write_all(&std::fs::read(part).unwrap()).unwrap();
        }
        drop(out);
        assert_eq!(read_pw(&joined, "b.txt", 100, Some("pw1234")).unwrap(), b"hello");

        let tar = d.join("pack.tar");
        let opts = CreateOptions { format: CreateFormat::Tar, password: None, split_bytes: None };
        create_archive(&sources, &tar, &opts).unwrap();
        let bytes = std::fs::read(&tar).unwrap();
        assert_eq!(bytes.len() % 512, 0);
        assert_eq!(&bytes[257..262], b"ustar");
        assert!(bytes.windows(5).any(|w| w == b"hello"));
        let opts = CreateOptions { format: CreateFormat::Tar, password: Some("pw".into()), split_bytes: None };
        assert!(create_archive(&sources, &d.join("no.tar"), &opts).is_err());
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

    /// 반디집 등 한글 윈도우 프로그램처럼 암호를 CP949 바이트로 써서 잠근 zip을 만든다.
    fn make_zip_cp949(path: &Path, entries: &[(&str, &[u8])], pw: &str) {
        use zip::unstable::write::FileOptionsExt;
        let bytes = encoding_rs::EUC_KR.encode(pw).0;
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            let opt = zip::write::SimpleFileOptions::default().with_deprecated_encryption(&bytes);
            w.start_file(*name, opt).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn korean_passwords_written_as_cp949_open_too() {
        let d = temp_dir("zip_cp949");
        // 전통 방식은 암호 확인이 한 바이트뿐이라, 여러 암호로 시험해 우연히 맞는 경우까지 본다.
        for n in 0..600 {
            let z = d.join(format!("s{n}.zip"));
            let pw = format!("열쇠{n}");
            make_zip_cp949(&z, &[("s.txt", b"top secret"), ("d/t.txt", b"tt")], &pw);
            assert_eq!(list_pw(&z, "", Some(&pw)).unwrap().len(), 2, "{pw}");
            assert_eq!(read_pw(&z, "s.txt", 100, Some(&pw)).unwrap(), b"top secret", "{pw}");
        }
        let z = d.join("s1.zip");
        assert_eq!(list_pw(&z, "", Some("틀림")).unwrap_err(), PW_WRONG);
        // 전부 풀기(여러 코어)와 하나 풀기.
        let out = extract_to_pw(&z, "", &d.join("all"), Some("열쇠1")).unwrap();
        assert_eq!(std::fs::read(out.join("d").join("t.txt")).unwrap(), b"tt");
        let one = extract_to_pw(&z, "d/t.txt", &d.join("one"), Some("열쇠1")).unwrap();
        assert_eq!(std::fs::read(one).unwrap(), b"tt");
        // UTF-8로 잠근 것도 그대로 열린다.
        for n in 0..600 {
            let z = d.join(format!("u{n}.zip"));
            let pw = format!("열쇠{n}");
            make_zip_traditional(&z, &[("s.txt", b"top secret")], &pw);
            assert_eq!(read_pw(&z, "s.txt", 100, Some(&pw)).unwrap(), b"top secret", "{pw}");
        }
    }

    /// 실제 파일로 확인하는 용도: `RSG_ZIP=경로 RSG_PW=암호 cargo test sample_zip -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn sample_zip_opens_with_its_password() {
        let (z, pw) = (std::env::var("RSG_ZIP").unwrap(), std::env::var("RSG_PW").unwrap());
        for z in z.split(';') {
            let out = temp_dir("sample_zip");
            println!("{z}: {:?}", extract_to_pw(Path::new(z), "", &out, Some(&pw)));
            assert!(extract_to_pw(Path::new(z), "", &out, Some("틀림")).is_err());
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
    fn safe_path_rejects_windows_dot_space_reserved_and_forbidden_variants() {
        for bad in [
            "../escape.txt",
            ".. /escape.txt",
            ".. ./escape.txt",
            " .. /escape.txt",
            ".../escape.txt",
            "a/.. /escape.txt",
            "a/. ./escape.txt",
            "CON",
            "con.txt",
            "a/COM1 .txt",
            "LPT9",
            "COM¹.txt",
            "a<b.txt",
            "a>b.txt",
            "a\"b.txt",
            "a|b.txt",
            "a?b.txt",
            "a*b.txt",
            "a:b.txt",
            "file.",
            "file ",
            "dir./file.txt",
        ] {
            assert_eq!(safe_path(bad), None, "{bad:?}");
            assert!(clean_inner(bad).is_err(), "{bad:?}");
        }
        for good in ["a.txt", "img/one.png", ".hidden", "..hidden", "file..txt", "console.txt", "com10.txt"] {
            assert_eq!(safe_path(good).as_deref(), Some(good), "{good:?}");
        }
    }

    #[test]
    fn reading_a_duplicated_entry_does_not_accumulate_copies() {
        let d = temp_dir("dup_read");
        let z = d.join("dup.zip");
        // 이름 표기만 다르고 정리하면 같은 경로가 되는 항목 둘.
        make_zip(&z, &[("a.txt", b"first"), ("./a.txt", b"second-copy")]);
        assert_eq!(read(&z, "a.txt", 100).unwrap(), b"first");
        // 전체를 풀면 중복 항목이 앞엣것을 덮지 않고 나란히 남는다.
        let out = d.join("out");
        let all = extract_to(&z, "", &out).unwrap();
        assert_eq!(std::fs::read(all.join("a.txt")).unwrap(), b"first");
        assert_eq!(std::fs::read(all.join("a (1).txt")).unwrap(), b"second-copy");
        // 파일 하나만 풀면 첫 번째만 나온다.
        let one = extract_to(&z, "a.txt", &d.join("one")).unwrap();
        assert_eq!(std::fs::read(one).unwrap(), b"first");
    }

    #[cfg(unix)]
    #[test]
    fn resolve_conflict_treats_a_broken_symlink_as_taken() {
        let d = temp_dir("broken_link");
        std::os::unix::fs::symlink(d.join("nowhere"), d.join("a.txt")).unwrap();
        assert_eq!(resolve_conflict(&d, "a.txt"), d.join("a (1).txt"));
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

    fn names_in(z: &Path, inner: &str) -> Vec<String> {
        list(z, inner).unwrap().into_iter().map(|i| i.name).collect()
    }

    #[test]
    fn adding_into_a_folder_inside_the_zip_keeps_the_rest() {
        let d = temp_dir("edit_add");
        let z = d.join("p.zip");
        make_zip(&z, &[("a.txt", b"one"), ("img/one.png", b"1"), ("img/keep.txt", b"k")]);
        std::fs::write(d.join("one.png"), "new").unwrap();
        std::fs::create_dir_all(d.join("pack/deep")).unwrap();
        std::fs::write(d.join("pack/deep/x.txt"), "x").unwrap();
        // 폴더와 파일 함께, 겹치는 이름은 번호를 붙인다.
        assert_eq!(add_to_zip_at(&z, "img", &[d.join("one.png"), d.join("pack")]).unwrap(), 2);
        assert_eq!(names_in(&z, "img"), vec!["pack", "keep.txt", "one (2).png", "one.png"]);
        assert_eq!(read(&z, "img/one.png", 100).unwrap(), b"1");
        assert_eq!(read(&z, "img/one (2).png", 100).unwrap(), b"new");
        assert_eq!(read(&z, "img/pack/deep/x.txt", 100).unwrap(), b"x");
        assert_eq!(read(&z, "a.txt", 100).unwrap(), b"one");
        // 없는 파일은 원본을 건드리지 않고 거절한다.
        let before = std::fs::read(&z).unwrap();
        assert!(add_to_zip_at(&z, "img", &[d.join("없음.txt")]).is_err());
        assert_eq!(std::fs::read(&z).unwrap(), before);
    }

    #[test]
    fn deleting_and_renaming_inside_the_zip() {
        let d = temp_dir("edit_del_rename");
        let z = d.join("p.zip");
        make_zip(
            &z,
            &[("a.txt", b"one"), ("img/one.png", b"1"), ("img/deep/two.png", b"2"), ("empty/", b"")],
        );
        rename_in_zip(&z, "img", "사진").unwrap();
        assert_eq!(read(&z, "사진/deep/two.png", 100).unwrap(), b"2");
        rename_in_zip(&z, "a.txt", "A.txt").unwrap(); // 대소문자만 바꾸기
        assert!(names_in(&z, "").contains(&"A.txt".to_string()));
        // 겹치는 이름과 없는 항목은 원본 그대로 거절한다.
        let before = std::fs::read(&z).unwrap();
        assert!(rename_in_zip(&z, "A.txt", "사진").is_err());
        assert!(rename_in_zip(&z, "없음.txt", "b.txt").is_err());
        assert!(rename_in_zip(&z, "A.txt", "../b.txt").is_err());
        assert!(delete_from_zip(&z, &["없음".to_string()]).is_err());
        assert_eq!(std::fs::read(&z).unwrap(), before);
        // 폴더 삭제는 아래까지, 빈 폴더도 지운다.
        assert_eq!(delete_from_zip(&z, &["사진/deep".to_string(), "empty".to_string()]).unwrap(), 2);
        assert_eq!(names_in(&z, ""), vec!["사진", "A.txt"]);
        assert_eq!(names_in(&z, "사진"), vec!["one.png"]);
        // 마지막 항목까지 지우면 빈 zip이 남는다.
        delete_from_zip(&z, &["사진".to_string(), "A.txt".to_string()]).unwrap();
        assert!(list(&z, "").unwrap().is_empty());
    }

    #[test]
    fn a_new_folder_inside_the_zip_gets_a_number_when_taken() {
        let d = temp_dir("edit_new_folder");
        let z = d.join("p.zip");
        make_zip(&z, &[("img/one.png", b"1")]);
        assert_eq!(new_folder_in_zip(&z, "img", "새 폴더").unwrap(), "새 폴더");
        assert_eq!(new_folder_in_zip(&z, "img", "새 폴더").unwrap(), "새 폴더 (2)");
        assert!(names_in(&z, "img").contains(&"새 폴더".to_string()));
        assert_eq!(read(&z, "img/one.png", 100).unwrap(), b"1");
    }

    #[test]
    fn encrypted_zips_and_7z_refuse_edits_and_stay_untouched() {
        let d = temp_dir("edit_blocked");
        std::fs::write(d.join("x.txt"), "x").unwrap();
        let secret = d.join("secret.zip");
        make_zip_aes(&secret, &[("s.txt", b"top")], "열쇠1");
        assert!(edit_blocked(&secret).is_some());
        let before = std::fs::read(&secret).unwrap();
        assert!(add_to_zip_at(&secret, "", &[d.join("x.txt")]).is_err());
        assert!(delete_from_zip(&secret, &["s.txt".to_string()]).is_err());
        assert!(rename_in_zip(&secret, "s.txt", "t.txt").is_err());
        assert!(new_folder_in_zip(&secret, "", "새 폴더").is_err());
        assert_eq!(std::fs::read(&secret).unwrap(), before);
        assert_eq!(read_pw(&secret, "s.txt", 100, Some("열쇠1")).unwrap(), b"top");

        let seven = d.join("p.7z");
        make_7z(&seven, &[("a.txt", b"hello")], None, false);
        assert!(edit_blocked(&seven).is_some());
        let before = std::fs::read(&seven).unwrap();
        assert!(add_to_zip_at(&seven, "", &[d.join("x.txt")]).is_err());
        assert!(delete_from_zip(&seven, &["a.txt".to_string()]).is_err());
        assert!(rename_in_zip(&seven, "a.txt", "b.txt").is_err());
        assert_eq!(std::fs::read(&seven).unwrap(), before);

        let plain = d.join("p.zip");
        make_zip(&plain, &[("a.txt", b"one")]);
        assert!(edit_blocked(&plain).is_none());
    }

    #[test]
    fn rewriting_keeps_the_archive_comment_and_other_entries() {
        let d = temp_dir("edit_comment");
        let z = d.join("p.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&z).unwrap());
            w.set_comment("메모");
            let opt = zip::write::SimpleFileOptions::default();
            w.start_file("a.txt", opt).unwrap();
            w.write_all(b"one").unwrap();
            w.start_file("b.txt", opt).unwrap();
            w.write_all(b"two").unwrap();
            w.finish().unwrap();
        }
        delete_from_zip(&z, &["b.txt".to_string()]).unwrap();
        let ar = zip::ZipArchive::new(File::open(&z).unwrap()).unwrap();
        assert_eq!(ar.comment(), "메모".as_bytes());
        assert_eq!(read(&z, "a.txt", 100).unwrap(), b"one");
    }
}
