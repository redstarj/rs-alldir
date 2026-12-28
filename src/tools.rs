//! 0.21.6 도구 모음: 동기 탐색, 작업공간, 확장자 색상 규칙, 목록 내보내기,
//! 폴더 크기, 중복 파일 찾기, 폴더 비교. 화면과 떨어진 순수 로직만 둔다.
//! 오래 걸리는 일(중복·비교·폴더 크기)은 부르는 쪽이 백그라운드 스레드에서 돌린다.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- 동기 탐색

/// 한 패널이 `old`에서 `new`로 옮겼을 때, 다른 패널(`other`)이 따라갈 곳.
/// 하위 폴더로 들어가면 같은 이름의 하위 폴더로, 위로 가면 같은 단계만큼 위로,
/// 옆 폴더로 가면 마지막 조각만 바꾼다. 관계가 없으면 None.
pub fn sync_target(old: &Path, new: &Path, other: &Path) -> Option<PathBuf> {
    if old == new {
        return None;
    }
    if let Ok(rel) = new.strip_prefix(old) {
        if !rel.as_os_str().is_empty() {
            return Some(other.join(rel));
        }
    }
    if let Ok(rel) = old.strip_prefix(new) {
        let steps = rel.components().count();
        if steps > 0 {
            let mut target = other.to_path_buf();
            for _ in 0..steps {
                if !target.pop() {
                    return None;
                }
            }
            return Some(target);
        }
    }
    // 옆 폴더: 부모가 같으면 마지막 조각만 바꾼다.
    if old.parent() == new.parent() {
        if let (Some(name), Some(parent)) = (new.file_name(), other.parent()) {
            return Some(parent.join(name));
        }
    }
    None
}

// ---------------------------------------------------------------- 작업공간

/// 저장한 작업공간: 이름과 패널별 (보던 탭 번호, 탭 경로들).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub name: String,
    pub panels: Vec<(usize, Vec<PathBuf>)>,
}

/// 설정 파일 한 줄로: `이름\t탭번호|경로|경로\t탭번호|경로…`.
/// 탭·`|`는 Windows 파일 이름에 쓸 수 없어 구분자로 안전하다.
pub fn workspace_encode(ws: &Workspace) -> String {
    let mut out = ws.name.replace(['\t', '\r', '\n'], " ");
    for (current, tabs) in &ws.panels {
        out.push('\t');
        out.push_str(&current.to_string());
        for tab in tabs {
            out.push('|');
            out.push_str(&tab.to_string_lossy());
        }
    }
    out
}

pub fn workspace_decode(text: &str) -> Option<Workspace> {
    let mut parts = text.split('\t');
    let name = parts.next()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let mut panels = Vec::new();
    for part in parts {
        let mut fields = part.split('|');
        let current = fields.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
        let tabs: Vec<PathBuf> = fields.filter(|p| !p.is_empty()).map(PathBuf::from).collect();
        if !tabs.is_empty() {
            panels.push((current.min(tabs.len() - 1), tabs));
        }
    }
    (!panels.is_empty()).then_some(Workspace { name, panels })
}

// ---------------------------------------------------------------- 확장자 색상

/// 처음 켰을 때 들어 있는 규칙. `확장자,확장자=#RRGGBB` 꼴이다.
pub fn default_ext_colors() -> Vec<String> {
    [
        "jpg,jpeg,png,gif,bmp,webp,svg,ico=#e5c07b",
        "zip,7z,rar,tar,gz,bz2,xz,cbz,cb7=#c678dd",
        "exe,msi,bat,cmd,ps1,com,scr=#e06c75",
        "pdf,doc,docx,hwp,hwpx,xls,xlsx,ppt,pptx,txt,md=#61afef",
        "mp3,wav,flac,ogg,mp4,mkv,avi,mov,webm=#98c379",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// 사용자가 친 규칙을 다듬는다. `jpg,png #e06c75`, `jpg,png=#e06c75`, `.jpg=#abc` 모두 받는다.
pub fn parse_ext_rule(text: &str) -> Option<String> {
    let text = text.trim();
    // 색은 마지막 #부터, 확장자는 그 앞 전부(쉼표·공백으로 나눈다).
    let (exts, color) = match text.rsplit_once('#') {
        Some((a, b)) => (a.trim_end_matches(['=', ' ', '\t']), b.trim()),
        None => match text.split_once('=') {
            Some((a, b)) => (a, b.trim()),
            None => return None,
        },
    };
    let hex = color;
    let rgb = match hex.len() {
        6 if hex.chars().all(|c| c.is_ascii_hexdigit()) => hex.to_lowercase(),
        3 if hex.chars().all(|c| c.is_ascii_hexdigit()) => hex.chars().flat_map(|c| [c, c]).collect::<String>().to_lowercase(),
        _ => return None,
    };
    let mut list: Vec<String> = Vec::new();
    for ext in exts.split([',', ';', ' ']) {
        let ext = ext.trim().trim_start_matches('.').to_lowercase();
        if !ext.is_empty() && ext.chars().all(|c| c.is_alphanumeric()) && !list.contains(&ext) {
            list.push(ext);
        }
    }
    (!list.is_empty()).then(|| format!("{}=#{rgb}", list.join(",")))
}

/// 파일 이름에 맞는 규칙의 색(RGB). 폴더와 확장자 없는 파일은 None. 앞 규칙이 이긴다.
pub fn ext_color(rules: &[String], name: &str, is_dir: bool) -> Option<u32> {
    if is_dir {
        return None;
    }
    let ext = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map(|(_, e)| e.to_lowercase())?;
    for rule in rules {
        let Some((exts, color)) = rule.split_once("=#") else { continue };
        if exts.split(',').any(|e| e == ext) {
            return u32::from_str_radix(color, 16).ok();
        }
    }
    None
}

// ---------------------------------------------------------------- 목록 내보내기

/// 내보낼 한 줄. `size`가 None이면 모르는 값(폴더 크기 미계산 등)이다.
#[derive(Clone, Debug)]
pub struct ListRow {
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: String,
    pub kind: String,
}

/// 표 머리글. 화면 언어로 채워 넘긴다.
#[derive(Clone, Copy)]
pub struct ListLabels<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub size: &'a str,
    pub modified: &'a str,
    pub folder: &'a str,
    pub file: &'a str,
}

fn csv_field(text: &str) -> String {
    // 수식 주입 방지: =, +, -, @ 등으로 시작하면 엑셀이 수식으로 읽으므로
    // 앞에 작은따옴표를 붙여 글자로 만든다. 앞 빈칸·탭 뒤에 숨은 것도 마찬가지다.
    let head = text.trim_start_matches([' ', '\t']);
    let text = if head.starts_with(['=', '+', '-', '@', '|', '%']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

pub fn export_csv(rows: &[ListRow], labels: &ListLabels) -> String {
    // 엑셀이 한글을 알아보게 BOM을 붙인다.
    let mut out = String::from("\u{feff}");
    out.push_str(&[labels.name, labels.kind, labels.size, labels.modified].map(csv_field).join(","));
    out.push_str("\r\n");
    for row in rows {
        let size = row.size.map(|s| s.to_string()).unwrap_or_default();
        out.push_str(&[csv_field(&row.name), csv_field(&row.kind), size, csv_field(&row.modified)].join(","));
        out.push_str("\r\n");
    }
    out
}

pub fn export_txt(rows: &[ListRow], title: &str, labels: &ListLabels, fmt_size: impl Fn(u64) -> String) -> String {
    let width = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(0).clamp(4, 60);
    let mut out = format!("{title}\n{}\n", "-".repeat(width + 40));
    for row in rows {
        let name: String = row.name.chars().take(width).collect();
        let pad = width - name.chars().count();
        let size = row.size.map(&fmt_size).unwrap_or_default();
        out.push_str(&format!(
            "{name}{}  {:>10}  {}  {}\n",
            " ".repeat(pad),
            size,
            row.modified,
            if row.is_dir {
                labels.folder
            } else if row.kind.is_empty() {
                labels.file
            } else {
                &row.kind
            }
        ));
    }
    out
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn export_html(rows: &[ListRow], title: &str, labels: &ListLabels, fmt_size: impl Fn(u64) -> String) -> String {
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"ko\">\n<head>\n<meta charset=\"utf-8\">\n<title>");
    out.push_str(&html_escape(title));
    out.push_str("</title>\n<style>body{font-family:sans-serif}table{border-collapse:collapse}th,td{border:1px solid #ccc;padding:4px 10px;text-align:left}td.n{text-align:right}</style>\n</head>\n<body>\n<h1>");
    out.push_str(&html_escape(title));
    out.push_str("</h1>\n<table>\n<tr>");
    for head in [labels.name, labels.kind, labels.size, labels.modified] {
        out.push_str(&format!("<th>{}</th>", html_escape(head)));
    }
    out.push_str("</tr>\n");
    for row in rows {
        let size = row.size.map(&fmt_size).unwrap_or_default();
        out.push_str(&format!(
            "<tr><td>{}{}</td><td>{}</td><td class=\"n\">{}</td><td>{}</td></tr>\n",
            if row.is_dir { format!("[{}] ", labels.folder) } else { String::new() },
            html_escape(&row.name),
            html_escape(if row.is_dir {
                labels.folder
            } else if row.kind.is_empty() {
                labels.file
            } else {
                &row.kind
            }),
            html_escape(&size),
            html_escape(&row.modified),
        ));
    }
    out.push_str("</table>\n</body>\n</html>\n");
    out
}

// ---------------------------------------------------------------- 폴더 크기

/// 폴더 아래 모든 파일 크기의 합. 심링크는 따라가지 않는다(순환 방지).
#[cfg(test)]
pub fn dir_size(root: &Path) -> u64 {
    dir_size_cancel(root, &std::sync::atomic::AtomicBool::new(false)).unwrap_or(0)
}

/// 취소 표시가 서면 None. 폴더 단위로 자주 확인한다.
pub fn dir_size_cancel(root: &Path, cancel: &std::sync::atomic::AtomicBool) -> Option<u64> {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) { return None; }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 2_000_000 {
                return Some(total);
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file() {
                if let Ok(md) = entry.metadata() {
                    total = total.saturating_add(md.len());
                }
            }
        }
    }
    Some(total)
}

// ---------------------------------------------------------------- 중복 파일

pub use crate::duplicates::DupFile;

/// 중복 검사 진행 숫자. 화면 스레드가 읽고 검사 스레드가 올린다.
pub type DuplicateProgress = crate::scan_cache::ScanProgress;

/// 폴더 아래를 훑어 내용이 같은 파일 묶음을 찾는다.
/// 먼저 크기로 거르고, 크기가 같은 것만 SHA-256 해시를 비교한다. 빈 파일은 뺀다.
/// 돌려주는 값은 (크기와 파일 목록 묶음, 훑은 파일 수).
#[cfg(test)]
pub fn find_duplicates(root: &Path) -> (Vec<(u64, Vec<DupFile>)>, usize) {
    find_duplicates_cancel(root, &std::sync::atomic::AtomicBool::new(false)).unwrap_or_default()
}

/// 취소 표시가 서면 None. 오래 걸리는 해시 단계에서도 자주 본다.
#[cfg(test)]
pub fn find_duplicates_cancel(root: &Path, cancel: &std::sync::atomic::AtomicBool) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    find_duplicates_progress(root, cancel, &DuplicateProgress::default())
}

#[cfg(test)]
pub fn find_duplicates_progress(
    root: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &DuplicateProgress,
) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    find_duplicates_roots(&[root.to_path_buf()], false, cancel, progress)
}

/// 여러 뿌리를 검사한다. 전체 검사에서는 시스템 폴더를 빼고, 파일 경로를
/// 전부 메모리에 쌓지 않게 크기 개수만 먼저 센 뒤 같은 크기 파일만 모은다.
#[allow(dead_code)]
pub fn find_duplicates_roots(
    roots: &[PathBuf],
    exclude_system: bool,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &DuplicateProgress,
) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    find_duplicates_roots_cached(roots, exclude_system, cancel, progress, true, 0)
}

pub fn find_duplicates_roots_cached(
    roots: &[PathBuf],
    exclude_system: bool,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &DuplicateProgress,
    cache_enabled: bool,
    min_size: u64,
) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    use std::sync::atomic::Ordering;
    let mut size_counts: HashMap<u64, usize> = HashMap::new();
    let mut scanned = 0usize;
    walk_files(roots, exclude_system, cancel, &mut |file| {
        scanned += 1;
        progress.scanned.store(scanned, Ordering::Relaxed);
        if file.size > 0 && file.size >= min_size {
            *size_counts.entry(file.size).or_default() += 1;
        }
    })?;
    let mut candidates = Vec::new();
    walk_files(roots, exclude_system, cancel, &mut |file| {
        if file.size >= min_size && size_counts.get(&file.size).copied().unwrap_or(0) > 1 {
            candidates.push(file);
        }
    })?;
    find_duplicates_files_cached(candidates, scanned, cancel, progress, cache_enabled, min_size)
}

/// 색인이나 전체 스캔으로 이미 모은 같은 크기 후보의 내용을 비교한다.
#[cfg(test)]
#[allow(dead_code)]
pub fn find_duplicates_files(
    files: Vec<DupFile>,
    scanned: usize,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &DuplicateProgress,
) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    find_duplicates_files_cached(files, scanned, cancel, progress, true, 0)
}

pub fn find_duplicates_files_cached(
    files: Vec<DupFile>,
    scanned: usize,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &DuplicateProgress,
    cache_enabled: bool,
    min_size: u64,
) -> Option<(Vec<(u64, Vec<DupFile>)>, usize)> {
    use std::sync::atomic::Ordering;
    progress.scanned.store(scanned, Ordering::Relaxed);
    let files = crate::duplicates::filter_min_size(files, min_size);
    let cache = std::sync::Mutex::new(crate::scan_cache::ScanCache::load_default(cache_enabled));
    let groups = crate::duplicates::exact_groups(&files, cancel, progress, &cache);
    // 취소해도 그때까지 계산한 해시는 저장한다. 다음 검사가 이어받는다.
    cache.lock().unwrap_or_else(|e| e.into_inner()).save();
    groups.map(|groups| (groups, scanned))
}

/// 뿌리 아래 파일을 하나씩 넘긴다. 심링크 폴더는 따라가지 않는다.
fn walk_files(
    roots: &[PathBuf],
    exclude_system: bool,
    cancel: &std::sync::atomic::AtomicBool,
    visit: &mut impl FnMut(DupFile),
) -> Option<()> {
    let mut stack: Vec<PathBuf> = roots.to_vec();
    while let Some(dir) = stack.pop() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        if exclude_system && crate::scan_scope::is_system_path(&dir) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return None;
            }
            let path = entry.path();
            if exclude_system && crate::scan_scope::is_system_path(&path) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                if let Ok(md) = entry.metadata() {
                    let modified = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    visit(DupFile { path, size: md.len(), modified });
                }
            }
        }
    }
    Some(())
}

pub(crate) fn hash_file(path: &Path) -> Option<[u8; 32]> {
    hash_file_cancel(path, &std::sync::atomic::AtomicBool::new(false))
}

/// 전체 해시. 취소 표시를 덩어리마다 봐서 큰 파일에서도 바로 멈춘다.
pub(crate) fn hash_file_cancel(
    path: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Option<[u8; 32]> {
    use std::sync::atomic::Ordering;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.finish())
}

/// 앞부분 해시: 큰 파일은 처음 128KB만 읽어 먼저 거른다.
/// 크기가 이미 같으므로, 앞부분까지 같은 후보만 전체를 읽는다.
pub(crate) fn hash_file_prefix_cancel(
    path: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Option<[u8; 32]> {
    use std::sync::atomic::Ordering;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut filled = 0usize;
    while filled < buf.len() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = file.read(&mut buf[filled..]).ok()?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    let mut hasher = Sha256::new();
    hasher.update(&buf[..filled]);
    Some(hasher.finish())
}

// SHA-256 (FIPS 180-4). 의존성을 늘리지 않으려고 직접 둔다.
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buf: [0; 64],
            buf_len: 0,
            total: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let (block, rest) = data.split_at(64);
            let mut block64 = [0u8; 64];
            block64.copy_from_slice(block);
            self.compress(&block64);
            data = rest;
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // 길이 칸은 total을 더 늘리지 않게 직접 넣는다.
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
}

// ---------------------------------------------------------------- 폴더 비교

#[derive(Clone, Debug, Default)]
pub struct CompareReport {
    /// 왼쪽에만 있는 상대 경로.
    pub only_left: Vec<String>,
    /// 오른쪽에만 있는 상대 경로.
    pub only_right: Vec<String>,
    /// 양쪽에 있지만 크기나 수정 시각이 다른 상대 경로.
    pub different: Vec<String>,
    /// 양쪽이 같은 파일 수.
    pub same: usize,
}

/// 두 폴더를 상대 경로 기준으로 비교한다. 크기와 수정 시각(초)이 같으면 같은 파일로 본다.
#[cfg(test)]
pub fn compare_dirs(left: &Path, right: &Path) -> CompareReport {
    compare_dirs_cancel(left, right, &std::sync::atomic::AtomicBool::new(false)).unwrap_or_default()
}

/// 취소 표시가 서면 None.
pub fn compare_dirs_cancel(left: &Path, right: &Path, cancel: &std::sync::atomic::AtomicBool) -> Option<CompareReport> {
    let map = |root: &Path| -> Option<HashMap<String, (u64, u64)>> {
        let mut out = HashMap::new();
        walk_files(&[root.to_path_buf()], false, cancel, &mut |file| {
            if let Ok(rel) = file.path.strip_prefix(root) {
                out.insert(rel.to_string_lossy().replace('\\', "/"), (file.size, file.modified));
            }
        })?;
        Some(out)
    };
    let (a, b) = (map(left)?, map(right)?);
    let mut report = CompareReport::default();
    for (rel, value) in &a {
        match b.get(rel) {
            None => report.only_left.push(rel.clone()),
            Some(other) if other == value => report.same += 1,
            Some(_) => report.different.push(rel.clone()),
        }
    }
    for rel in b.keys() {
        if !a.contains_key(rel) {
            report.only_right.push(rel.clone());
        }
    }
    report.only_left.sort();
    report.only_right.sort();
    report.different.sort();
    Some(report)
}

/// 상대 경로의 첫 조각(지금 폴더 바로 아래 이름). 비교 결과를 목록에서 고를 때 쓴다.
pub fn top_name(rel: &str) -> &str {
    rel.split('/').next().unwrap_or(rel)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rs-alldir-tools-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sync_follows_down_up_and_sideways() {
        // 운영체제마다 구분자가 달라 조각을 이어 붙여 만든다.
        let p = |parts: &[&str]| parts.iter().collect::<PathBuf>();
        let (old, new, other) = (p(&["a"]), p(&["a", "b", "c"]), p(&["x"]));
        assert_eq!(sync_target(&old, &new, &other), Some(p(&["x", "b", "c"])));
        assert_eq!(sync_target(&new, &old, &p(&["x", "b", "c"])), Some(p(&["x"])));
        assert_eq!(sync_target(&p(&["a", "b"]), &p(&["a", "z"]), &p(&["x", "b"])), Some(p(&["x", "z"])));
        assert_eq!(sync_target(&old, &p(&["elsewhere", "deep"]), &other), None);
        assert_eq!(sync_target(&old, &old, &other), None);
    }

    #[test]
    fn workspace_survives_a_round_trip() {
        let ws = Workspace {
            name: "작업 1".into(),
            panels: vec![(1, vec![PathBuf::from(r"C:\a b"), PathBuf::from(r"\\nas\docs")]), (0, vec![PathBuf::from(r"D:\")])],
        };
        assert_eq!(workspace_decode(&workspace_encode(&ws)), Some(ws));
        assert_eq!(workspace_decode(""), None);
        assert_eq!(workspace_decode("이름만"), None);
    }

    #[test]
    fn ext_rules_parse_and_match() {
        assert_eq!(parse_ext_rule("jpg, PNG #E06C75").as_deref(), Some("jpg,png=#e06c75"));
        assert_eq!(parse_ext_rule(".zip=#abc").as_deref(), Some("zip=#aabbcc"));
        assert_eq!(parse_ext_rule("jpg"), None);
        assert_eq!(parse_ext_rule("jpg=#xyz"), None);
        let rules = vec!["jpg,png=#e5c07b".to_string(), "png=#111111".to_string()];
        assert_eq!(ext_color(&rules, "photo.JPG", false), Some(0xe5c07b));
        assert_eq!(ext_color(&rules, "photo.png", true), None);
        assert_eq!(ext_color(&rules, ".gitignore", false), None);
        assert_eq!(ext_color(&rules, "noext", false), None);
    }

    #[test]
    fn exports_escape_and_carry_rows() {
        let labels = ListLabels { name: "이름", kind: "종류", size: "크기", modified: "날짜", folder: "폴더", file: "파일" };
        let rows = vec![
            ListRow { name: "a,\"b\".txt".into(), is_dir: false, size: Some(12), modified: "2026-12-18".into(), kind: "텍스트".into() },
            ListRow { name: "<폴더>".into(), is_dir: true, size: None, modified: String::new(), kind: String::new() },
        ];
        let csv = export_csv(&rows, &labels);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("\"a,\"\"b\"\".txt\""));
        // 수식으로 읽힐 이름은 작은따옴표를 붙여 글자로 만든다.
        let evil = vec![ListRow { name: "=cmd|' /C calc'!A0".into(), is_dir: false, size: Some(1), modified: "2026".into(), kind: "@SUM(1+1)".into() }];
        let csv = export_csv(&evil, &labels);
        assert!(csv.contains("'=cmd"), "{csv}");
        assert!(csv.contains("'@SUM"), "{csv}");
        let txt = export_txt(&rows, "제목", &labels, |s| format!("{s} B"));
        assert!(txt.contains("12 B") && txt.contains("폴더"));
        let html = export_html(&rows, "<제목>", &labels, |s| format!("{s} B"));
        assert!(html.contains("&lt;제목&gt;") && html.contains("&lt;폴더&gt;"));
        assert!(!html.contains("<폴더>"));
    }

    #[test]
    fn dir_size_sums_files_below() {
        let dir = temp_dir("size");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.bin"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("sub/b.bin"), [0u8; 5]).unwrap();
        assert_eq!(dir_size(&dir), 15);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicates_need_same_size_and_same_hash() {
        let dir = temp_dir("dup");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.bin"), b"same-content").unwrap();
        std::fs::write(dir.join("sub/b.bin"), b"same-content").unwrap();
        std::fs::write(dir.join("c.bin"), b"diff-content").unwrap(); // 크기는 같고 내용만 다르다
        std::fs::write(dir.join("empty1"), b"").unwrap();
        std::fs::write(dir.join("empty2"), b"").unwrap();
        let (groups, scanned) = find_duplicates(&dir);
        assert_eq!(scanned, 5);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].1.len(), 2);
        assert!(groups[0].1.iter().all(|f| f.modified > 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_matches_known_vectors() {
        let hex = |data: &[u8]| {
            let mut h = Sha256::new();
            h.update(data);
            h.finish().iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // 블록 경계(64바이트)를 넘는 입력도 쪼개 넣은 것과 같아야 한다.
        let long = vec![b'x'; 200];
        let mut h = Sha256::new();
        for chunk in long.chunks(7) {
            h.update(chunk);
        }
        assert_eq!(h.finish().iter().map(|b| format!("{b:02x}")).collect::<String>(), hex(&long));
    }

    #[test]
    fn compare_splits_only_left_right_different_same() {
        let base = temp_dir("cmp");
        let (left, right) = (base.join("l"), base.join("r"));
        std::fs::create_dir_all(left.join("sub")).unwrap();
        std::fs::create_dir_all(&right).unwrap();
        std::fs::write(left.join("same.txt"), b"same").unwrap();
        std::fs::write(right.join("same.txt"), b"same").unwrap();
        // 수정 시각이 달라지지 않게 양쪽을 같은 내용·크기로 두고, 다른 파일은 크기로 가른다.
        std::fs::write(left.join("diff.txt"), b"12345").unwrap();
        std::fs::write(right.join("diff.txt"), b"123").unwrap();
        std::fs::write(left.join("sub/only-left.txt"), b"x").unwrap();
        std::fs::write(right.join("only-right.txt"), b"x").unwrap();
        // same.txt의 수정 시각이 초 경계를 넘으면 different로 갈 수 있어, 그 경우도 받아들인다.
        let report = compare_dirs(&left, &right);
        assert_eq!(report.only_left, vec!["sub/only-left.txt".to_string()]);
        assert_eq!(report.only_right, vec!["only-right.txt".to_string()]);
        assert!(report.different.contains(&"diff.txt".to_string()));
        assert_eq!(report.same + report.different.len(), 2);
        assert_eq!(top_name("sub/only-left.txt"), "sub");
        let _ = std::fs::remove_dir_all(&base);
    }
}
