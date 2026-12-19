//! 옛 형식 문서에서 글 뽑기: 워드(doc), 엑셀(xls), 파워포인트(ppt), 한글 5.x(hwp).
//! 모두 "복합 파일(CFB)" 안에 스트림으로 들어 있다. 서식·그림은 버리고 글과 표 칸만 남긴다.
//! 암호가 걸린 문서는 읽지 못한다.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use crate::lang::tx;

/// 스트림 하나의 가장 큰 크기.
const MAX_STREAM: usize = 96 * 1024 * 1024;
/// 엑셀 한 시트에서 보여 주는 줄·칸 수 (docview와 같다).
const MAX_ROWS: usize = 500;
const MAX_COLS: usize = 40;

fn u16_at(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?))
}

// ───────────────────────── 복합 파일 (CFB) ─────────────────────────

struct Entry {
    name: String,
    kind: u8,
    start: u32,
    size: u64,
    left: u32,
    right: u32,
    child: u32,
}

pub struct Cfb {
    data: Vec<u8>,
    shift: usize,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    cutoff: u64,
    entries: Vec<Entry>,
    ministream: Vec<u8>,
}

const END: u32 = 0xFFFF_FFFA;

impl Cfb {
    pub fn open(data: Vec<u8>) -> Result<Cfb, String> {
        let bad = || tx("옛 형식 문서의 구조를 읽지 못했습니다").to_string();
        if data.get(..8) != Some(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
            return Err(tx("옛 형식 문서가 아닙니다").into());
        }
        let shift = u16_at(&data, 30).ok_or_else(bad)? as usize;
        if shift != 9 && shift != 12 {
            return Err(bad());
        }
        let ssz = 1usize << shift;
        let mut cfb = Cfb { data, shift, fat: Vec::new(), minifat: Vec::new(), cutoff: 4096, entries: Vec::new(), ministream: Vec::new() };
        let first_dir = u32_at(&cfb.data, 48).ok_or_else(bad)?;
        cfb.cutoff = u32_at(&cfb.data, 56).ok_or_else(bad)? as u64;
        let first_minifat = u32_at(&cfb.data, 60).ok_or_else(bad)?;
        let mut difat_next = u32_at(&cfb.data, 68).ok_or_else(bad)?;

        // 표를 담은 구역 번호들: 머리말에 109개, 모자라면 이어지는 구역에.
        let mut fat_sectors: Vec<u32> = (0..109).filter_map(|i| u32_at(&cfb.data, 76 + i * 4)).filter(|&s| s < END).collect();
        let mut guard = 0;
        while difat_next < END && guard < 4096 {
            guard += 1;
            let Some(sector) = cfb.sector(difat_next) else { break };
            let per = ssz / 4 - 1;
            for i in 0..per {
                if let Some(s) = u32_at(sector, i * 4).filter(|&s| s < END) {
                    fat_sectors.push(s);
                }
            }
            difat_next = u32_at(sector, per * 4).unwrap_or(END);
        }
        for s in fat_sectors {
            if let Some(sector) = cfb.sector(s) {
                let words: Vec<u32> = sector.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                cfb.fat.extend(words);
            }
        }

        let dir = cfb.read_chain(first_dir, usize::MAX);
        for raw in dir.chunks_exact(128) {
            let name_len = (u16_at(raw, 64).unwrap_or(0) as usize).min(64);
            let units: Vec<u16> = raw[..name_len.saturating_sub(2)].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            cfb.entries.push(Entry {
                name: String::from_utf16_lossy(&units),
                kind: raw[66],
                start: u32_at(raw, 116).unwrap_or(END),
                size: u32_at(raw, 120).unwrap_or(0) as u64,
                left: u32_at(raw, 68).unwrap_or(0xFFFF_FFFF),
                right: u32_at(raw, 72).unwrap_or(0xFFFF_FFFF),
                child: u32_at(raw, 76).unwrap_or(0xFFFF_FFFF),
            });
        }
        let root = cfb.entries.first().ok_or_else(bad)?;
        let (root_start, root_size) = (root.start, root.size as usize);
        cfb.ministream = cfb.read_chain(root_start, root_size);
        let mini = cfb.read_chain(first_minifat, usize::MAX);
        cfb.minifat = mini.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(cfb)
    }

    fn sector(&self, id: u32) -> Option<&[u8]> {
        let start = (id as usize + 1) << self.shift;
        let end = (start + (1 << self.shift)).min(self.data.len());
        self.data.get(start..end).filter(|s| !s.is_empty())
    }

    /// 큰 스트림: 표(FAT)를 따라 구역을 이어 붙인다.
    fn read_chain(&self, start: u32, limit: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut id = start;
        let mut steps = 0;
        while id < END && steps <= self.fat.len() && out.len() < limit.min(MAX_STREAM) {
            let Some(sector) = self.sector(id) else { break };
            out.extend_from_slice(sector);
            id = self.fat.get(id as usize).copied().unwrap_or(END);
            steps += 1;
        }
        out.truncate(limit.min(MAX_STREAM));
        out
    }

    /// 작은 스트림: 미니 표를 따라 64바이트 조각을 이어 붙인다.
    fn read_mini(&self, start: u32, size: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut id = start;
        let mut steps = 0;
        while id < END && steps <= self.minifat.len() && out.len() < size {
            let from = id as usize * 64;
            let Some(piece) = self.ministream.get(from..(from + 64).min(self.ministream.len())) else { break };
            out.extend_from_slice(piece);
            id = self.minifat.get(id as usize).copied().unwrap_or(END);
            steps += 1;
        }
        out.truncate(size);
        out
    }

    /// 저장소 `parent`(0이 맨 위) 바로 아래 항목들의 번호. 같은 이름이 안쪽 저장소에도 있어서 계층을 따라가야 한다.
    fn children(&self, parent: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![self.entries.get(parent).map_or(0xFFFF_FFFF, |e| e.child)];
        while let Some(i) = stack.pop() {
            if i as usize >= self.entries.len() || out.len() > self.entries.len() {
                continue;
            }
            out.push(i as usize);
            stack.push(self.entries[i as usize].left);
            stack.push(self.entries[i as usize].right);
        }
        out
    }

    /// 맨 위에 있는 스트림(대소문자 무시)의 내용.
    pub fn stream(&self, name: &str) -> Option<Vec<u8>> {
        let i = self.children(0).into_iter().find(|&i| self.entries[i].kind == 2 && self.entries[i].name.eq_ignore_ascii_case(name))?;
        Some(self.stream_of(&self.entries[i]))
    }

    fn stream_of(&self, entry: &Entry) -> Vec<u8> {
        if entry.size < self.cutoff {
            self.read_mini(entry.start, entry.size as usize)
        } else {
            self.read_chain(entry.start, entry.size as usize)
        }
    }

    /// 저장소 `storage` 아래에서 이름이 `prefix`로 시작하는 스트림들을 이름 속 숫자 순서로.
    fn streams_starting(&self, storage: &str, prefix: &str) -> Vec<Vec<u8>> {
        let Some(parent) = self.children(0).into_iter().find(|&i| self.entries[i].kind == 1 && self.entries[i].name == storage) else {
            return Vec::new();
        };
        let mut found: Vec<(u32, &Entry)> = self
            .children(parent)
            .into_iter()
            .map(|i| &self.entries[i])
            .filter(|e| e.kind == 2 && e.name.starts_with(prefix))
            .map(|e| (e.name[prefix.len()..].parse().unwrap_or(0), e))
            .collect();
        found.sort_by_key(|(n, _)| *n);
        found.into_iter().map(|(_, e)| self.stream_of(e)).collect()
    }
}

// ───────────────────────── 들머리 ─────────────────────────

/// 확장자에 맞는 읽기를 불러 줄들을 돌려준다.
pub fn read(path: &Path, ext: &str) -> Result<Vec<String>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let cfb = Cfb::open(data)?;
    match ext {
        "doc" => word(&cfb),
        "xls" => excel(&cfb),
        "ppt" => powerpoint(&cfb),
        "hwp" => hangul(&cfb),
        _ => Err(tx("옛 형식 문서가 아닙니다").into()),
    }
}

fn missing(name: &str) -> String {
    format!("{} ({name})", tx("옛 형식 문서의 구조를 읽지 못했습니다"))
}

// ───────────────────────── 워드 97–2003 ─────────────────────────

fn word(cfb: &Cfb) -> Result<Vec<String>, String> {
    let main = cfb.stream("WordDocument").ok_or_else(|| missing("WordDocument"))?;
    if u16_at(&main, 0) != Some(0xA5EC) {
        return Err(tx("옛 형식 문서의 구조를 읽지 못했습니다").into());
    }
    let flags = u16_at(&main, 0x0A).unwrap_or(0);
    if flags & 0x0100 != 0 {
        return Err(tx("암호가 걸린 문서는 미리볼 수 없습니다").into());
    }
    let table = cfb.stream(if flags & 0x0200 != 0 { "1Table" } else { "0Table" }).ok_or_else(|| missing("Table"))?;

    // 머리말(FIB)의 가변 구역을 건너뛰어 글자 수와 조각 표의 자리를 찾는다.
    let csw = u16_at(&main, 32).ok_or_else(|| missing("FIB"))? as usize;
    let lw = 34 + csw * 2;
    let cslw = u16_at(&main, lw).ok_or_else(|| missing("FIB"))? as usize;
    let rg_lw = lw + 2;
    let ccp_text = u32_at(&main, rg_lw + 3 * 4).ok_or_else(|| missing("FIB"))? as usize;
    let fc_lcb = rg_lw + cslw * 4 + 2;
    let clx_at = u32_at(&main, fc_lcb + 33 * 8).ok_or_else(|| missing("FIB"))? as usize;
    let clx_len = u32_at(&main, fc_lcb + 33 * 8 + 4).ok_or_else(|| missing("FIB"))? as usize;
    let clx = table.get(clx_at..clx_at.saturating_add(clx_len).min(table.len())).ok_or_else(|| missing("CLX"))?;

    // CLX: 서식 묶음(0x01)들을 건너뛰고 조각 표(0x02)를 찾는다.
    let mut p = 0;
    let plc = loop {
        match clx.get(p) {
            Some(1) => p += 3 + u16_at(clx, p + 1).ok_or_else(|| missing("CLX"))? as usize,
            Some(2) => {
                let len = u32_at(clx, p + 1).ok_or_else(|| missing("CLX"))? as usize;
                break clx.get(p + 5..p + 5 + len).ok_or_else(|| missing("CLX"))?;
            }
            _ => return Err(missing("CLX")),
        }
    };
    let pieces = (plc.len().saturating_sub(4)) / 12;
    let mut text: Vec<u16> = Vec::new();
    for i in 0..pieces {
        let cp0 = u32_at(plc, i * 4).unwrap_or(0) as usize;
        let cp1 = u32_at(plc, (i + 1) * 4).unwrap_or(0) as usize;
        let fc = u32_at(plc, (pieces + 1) * 4 + i * 8 + 2).unwrap_or(0);
        let count = cp1.saturating_sub(cp0).min(ccp_text.saturating_sub(text.len()));
        if fc & 0x4000_0000 != 0 {
            let at = ((fc & !0x4000_0000) / 2) as usize;
            let bytes = main.get(at..(at + count).min(main.len())).unwrap_or(&[]);
            let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            text.extend(decoded.encode_utf16());
        } else {
            let at = fc as usize;
            let bytes = main.get(at..(at + count * 2).min(main.len())).unwrap_or(&[]);
            text.extend(bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
        }
        if text.len() >= ccp_text {
            break;
        }
    }
    Ok(word_lines(&text))
}

/// 워드 글자 흐름을 줄로: 문단 끝(\r), 칸 끝(\x07), 필드 코드 숨기기.
fn word_lines(text: &[u16]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    // 필드: 코드 부분(0x13~0x14)은 감추고 결과 부분(0x14~0x15)만 보인다.
    let mut fields: Vec<bool> = Vec::new(); // true면 코드 부분
    let mut last_cell = false;
    for &unit in text {
        if fields.last() == Some(&true) && unit != 0x14 && unit != 0x15 && unit != 0x13 {
            continue;
        }
        match unit {
            0x13 => fields.push(true),
            0x14 => {
                if let Some(top) = fields.last_mut() {
                    *top = false;
                }
            }
            0x15 => {
                fields.pop();
            }
            0x0D => {
                lines.push(std::mem::take(&mut line));
            }
            0x07 => {
                if last_cell {
                    // 칸 끝이 겹치면 줄 끝이다.
                    while line.ends_with('\t') {
                        line.pop();
                    }
                    lines.push(std::mem::take(&mut line));
                    last_cell = false;
                } else {
                    line.push('\t');
                    last_cell = true;
                }
                continue;
            }
            0x0B | 0x0C => line.push('\n'),
            0x09 => line.push('\t'),
            0xA0 => line.push(' '),
            u if u < 0x20 => {}
            u => line.push(char::from_u32(u as u32).unwrap_or(' ')),
        }
        last_cell = false;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// ───────────────────────── 엑셀 97–2003 ─────────────────────────

/// 엑셀 문자열은 레코드 경계(CONTINUE)에서 끊길 수 있다. 조각들을 이어 읽는 커서.
struct Segs<'a> {
    segs: Vec<&'a [u8]>,
    i: usize,
    p: usize,
}

impl<'a> Segs<'a> {
    fn u8(&mut self) -> Option<u8> {
        loop {
            let s = self.segs.get(self.i)?;
            if self.p < s.len() {
                self.p += 1;
                return Some(s[self.p - 1]);
            }
            self.i += 1;
            self.p = 0;
        }
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        for _ in 0..n {
            self.u8()?;
        }
        Some(())
    }

    fn at_boundary(&self) -> bool {
        self.segs.get(self.i).is_none_or(|s| self.p >= s.len())
    }

    /// `count`글자를 읽는다. 조각이 바뀌면 그 앞에 부호 방식을 알리는 한 바이트가 있다.
    fn chars(&mut self, count: usize, mut wide: bool) -> String {
        let mut out = String::new();
        let mut left = count;
        while left > 0 {
            if self.at_boundary() {
                self.i += 1;
                self.p = 0;
                if self.i >= self.segs.len() {
                    break;
                }
                let Some(flag) = self.u8() else { break };
                wide = flag & 1 == 1;
            }
            let avail = self.segs[self.i].len() - self.p;
            let width = if wide { 2 } else { 1 };
            let n = (avail / width).min(left);
            if n == 0 {
                self.p += avail;
                continue;
            }
            for _ in 0..n {
                if wide {
                    let unit = self.u16().unwrap_or(0x20);
                    out.push(char::from_u32(unit as u32).unwrap_or(' '));
                } else {
                    out.push(self.u8().unwrap_or(b' ') as char);
                }
            }
            left -= n;
        }
        out
    }
}

/// 문자열 표(SST)를 읽는다.
fn shared_strings(segs: Vec<&[u8]>) -> Vec<String> {
    let mut cur = Segs { segs, i: 0, p: 0 };
    let mut out = Vec::new();
    let Some(()) = cur.skip(4) else { return out };
    let Some(unique) = cur.u32() else { return out };
    for _ in 0..unique.min(2_000_000) {
        let (Some(cch), Some(flags)) = (cur.u16(), cur.u8()) else { break };
        let runs = if flags & 8 != 0 { cur.u16().unwrap_or(0) as usize } else { 0 };
        let ext = if flags & 4 != 0 { cur.u32().unwrap_or(0) as usize } else { 0 };
        out.push(cur.chars(cch as usize, flags & 1 == 1));
        if cur.skip(runs * 4 + ext).is_none() {
            break;
        }
    }
    out
}

/// 레코드 안에서 `[글자 수 u16][부호 u8][글자…]` 꼴의 문자열을 읽는다.
fn string_at(d: &[u8], p: usize) -> String {
    let (Some(cch), Some(&flags)) = (u16_at(d, p), d.get(p + 2)) else { return String::new() };
    let body = d.get(p + 3..).unwrap_or(&[]);
    if flags & 1 == 1 {
        let units: Vec<u16> = body.chunks_exact(2).take(cch as usize).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        body.iter().take(cch as usize).map(|&b| b as char).collect()
    }
}

fn number_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn rk_value(rk: u32) -> f64 {
    let v = if rk & 2 != 0 { ((rk as i32) >> 2) as f64 } else { f64::from_bits(((rk & 0xFFFF_FFFC) as u64) << 32) };
    if rk & 1 != 0 { v / 100.0 } else { v }
}

fn excel(cfb: &Cfb) -> Result<Vec<String>, String> {
    let book = cfb.stream("Workbook").or_else(|| cfb.stream("Book")).ok_or_else(|| missing("Workbook"))?;
    // 레코드: [번호 u16][길이 u16][내용]
    let mut records: Vec<(u16, &[u8])> = Vec::new();
    let mut p = 0;
    while let (Some(id), Some(len)) = (u16_at(&book, p), u16_at(&book, p + 2)) {
        let Some(data) = book.get(p + 4..p + 4 + len as usize) else { break };
        records.push((id, data));
        p += 4 + len as usize;
    }
    if records.first().map(|r| r.0) == Some(0x0809) && records[0].1.len() >= 2 && u16_at(records[0].1, 0) == Some(0x0600) {
        // BIFF8
    } else if records.first().is_none_or(|r| r.0 != 0x0809) {
        return Err(tx("옛 형식 문서의 구조를 읽지 못했습니다").into());
    }
    if records.iter().any(|(id, _)| *id == 0x002F) {
        return Err(tx("암호가 걸린 문서는 미리볼 수 없습니다").into());
    }

    let mut shared: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut sheet = 0usize;
    let mut collecting = false;
    let mut rows: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    let mut formula_at: Option<(u16, u16)> = None;

    let put = |rows: &mut BTreeMap<u16, Vec<String>>, row: u16, col: u16, text: String| {
        let col = col as usize;
        if col >= MAX_COLS || text.is_empty() || (!rows.contains_key(&row) && rows.len() > MAX_ROWS) {
            return;
        }
        let cells = rows.entry(row).or_default();
        if cells.len() <= col {
            cells.resize(col + 1, String::new());
        }
        cells[col] = text.replace(['\t', '\n', '\r'], " ");
    };

    let mut i = 0;
    while i < records.len() {
        let (id, d) = records[i];
        match id {
            0x0809 => {
                if depth == 0 {
                    let kind = u16_at(d, 2).unwrap_or(0);
                    if kind != 0x0005 {
                        collecting = kind == 0x0010;
                        rows.clear();
                        lines.push(String::new());
                        lines.push(format!("── {} ──", names.get(sheet).cloned().unwrap_or_else(|| format!("{} {}", tx("시트"), sheet + 1))));
                        sheet += 1;
                    }
                }
                depth += 1;
            }
            0x000A => {
                depth = depth.saturating_sub(1);
                if depth == 0 && collecting {
                    collecting = false;
                    let mut shown = 0;
                    for cells in rows.values() {
                        if shown >= MAX_ROWS {
                            lines.push(format!("… {}", tx("(이하 생략)")));
                            break;
                        }
                        lines.push(cells.join("\t"));
                        shown += 1;
                    }
                    rows.clear();
                }
            }
            0x0085 if depth == 1 => {
                // 시트 이름: [위치 u32][상태 u8][종류 u8][글자 수 u8][부호 u8][글자…]
                if let (Some(&cch), Some(&flags)) = (d.get(6), d.get(7)) {
                    let body = d.get(8..).unwrap_or(&[]);
                    names.push(if flags & 1 == 1 {
                        String::from_utf16_lossy(&body.chunks_exact(2).take(cch as usize).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
                    } else {
                        body.iter().take(cch as usize).map(|&b| b as char).collect()
                    });
                }
            }
            0x00FC if depth == 1 => {
                let mut segs = vec![d];
                while records.get(i + 1).is_some_and(|r| r.0 == 0x003C) {
                    i += 1;
                    segs.push(records[i].1);
                }
                shared = shared_strings(segs);
            }
            0x00FD if collecting => {
                if let (Some(r), Some(c), Some(s)) = (u16_at(d, 0), u16_at(d, 2), u32_at(d, 6)) {
                    put(&mut rows, r, c, shared.get(s as usize).cloned().unwrap_or_default());
                }
            }
            0x0204 if collecting => {
                if let (Some(r), Some(c)) = (u16_at(d, 0), u16_at(d, 2)) {
                    put(&mut rows, r, c, string_at(d, 6));
                }
            }
            0x0203 if collecting => {
                if let (Some(r), Some(c), Some(b)) = (u16_at(d, 0), u16_at(d, 2), d.get(6..14)) {
                    put(&mut rows, r, c, number_text(f64::from_le_bytes(b.try_into().unwrap_or([0; 8]))));
                }
            }
            0x027E if collecting => {
                if let (Some(r), Some(c), Some(rk)) = (u16_at(d, 0), u16_at(d, 2), u32_at(d, 6)) {
                    put(&mut rows, r, c, number_text(rk_value(rk)));
                }
            }
            0x00BD if collecting => {
                if let (Some(r), Some(first)) = (u16_at(d, 0), u16_at(d, 2)) {
                    let count = d.len().saturating_sub(6) / 6;
                    for k in 0..count {
                        if let Some(rk) = u32_at(d, 4 + k * 6 + 2) {
                            put(&mut rows, r, first + k as u16, number_text(rk_value(rk)));
                        }
                    }
                }
            }
            0x0205 if collecting => {
                if let (Some(r), Some(c), Some(&v), Some(&is_err)) = (u16_at(d, 0), u16_at(d, 2), d.get(6), d.get(7)) {
                    put(&mut rows, r, c, if is_err == 0 { (if v == 1 { "TRUE" } else { "FALSE" }).into() } else { "#ERR".into() });
                }
            }
            0x0006 if collecting => {
                if let (Some(r), Some(c), Some(b)) = (u16_at(d, 0), u16_at(d, 2), d.get(6..14)) {
                    if b[6] == 0xFF && b[7] == 0xFF {
                        // 글 결과는 뒤따르는 STRING 레코드에 있다.
                        formula_at = Some((r, c));
                    } else {
                        put(&mut rows, r, c, number_text(f64::from_le_bytes(b.try_into().unwrap_or([0; 8]))));
                    }
                }
            }
            0x0207 if collecting => {
                if let Some((r, c)) = formula_at.take() {
                    put(&mut rows, r, c, string_at(d, 0));
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(lines)
}

// ───────────────────────── 파워포인트 97–2003 ─────────────────────────

fn powerpoint(cfb: &Cfb) -> Result<Vec<String>, String> {
    let doc = cfb.stream("PowerPoint Document").ok_or_else(|| missing("PowerPoint Document"))?;
    let mut slides: Vec<Vec<String>> = Vec::new();
    ppt_slides(&doc, &mut slides);
    // 슬라이드 안에서 글을 못 찾으면 슬라이드 목록에 적힌 글로 대신한다.
    if slides.iter().all(|s| s.is_empty()) {
        slides.clear();
        ppt_walk(&doc, false, &mut slides);
    }
    let mut lines = Vec::new();
    for (n, slide) in slides.iter().enumerate() {
        lines.push(String::new());
        lines.push(format!("── {} ──", tf!("슬라이드 {}", n + 1)));
        lines.extend(slide.iter().cloned());
    }
    Ok(lines)
}

/// 글 조각 레코드 하나를 줄들로.
fn ppt_text(kind: u16, body: &[u8]) -> Vec<String> {
    let text = if kind == 0x0FA0 {
        String::from_utf16_lossy(&body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        encoding_rs::WINDOWS_1252.decode(body).0.into_owned()
    };
    text.split(['\r', '\u{000B}']).map(str::to_string).collect()
}

/// 컨테이너 안을 끝까지 내려가며 글 조각을 모은다 (도형의 글상자 안에 들어 있다).
fn ppt_collect(d: &[u8], out: &mut Vec<String>) {
    let mut p = 0;
    while let (Some(ver_inst), Some(kind), Some(len)) = (u16_at(d, p), u16_at(d, p + 2), u32_at(d, p + 4)) {
        let Some(body) = d.get(p + 8..p + 8 + len as usize) else { break };
        p += 8 + len as usize;
        if kind == 0x0FA0 || kind == 0x0FA8 {
            out.extend(ppt_text(kind, body));
        } else if ver_inst & 0xF == 0xF {
            ppt_collect(body, out);
        }
    }
}

/// 슬라이드(0x03EE)마다 글을 모은다. 노트, 마스터, 슬라이드 목록은 건너뛴다.
fn ppt_slides(d: &[u8], slides: &mut Vec<Vec<String>>) {
    let mut p = 0;
    while let (Some(ver_inst), Some(kind), Some(len)) = (u16_at(d, p), u16_at(d, p + 2), u32_at(d, p + 4)) {
        let Some(body) = d.get(p + 8..p + 8 + len as usize) else { break };
        p += 8 + len as usize;
        match kind {
            0x03EE => {
                let mut text = Vec::new();
                ppt_collect(body, &mut text);
                slides.push(text);
            }
            0x03F0 | 0x03F8 | 0x0FF0 => {}
            _ if ver_inst & 0xF == 0xF => ppt_slides(body, slides),
            _ => {}
        }
    }
}

/// 레코드 [버전·번호 u16][종류 u16][길이 u32]를 따라 내려가며, 슬라이드 목록 안의 글만 모은다.
fn ppt_walk(d: &[u8], in_slides: bool, slides: &mut Vec<Vec<String>>) {
    let mut p = 0;
    while let (Some(ver_inst), Some(kind), Some(len)) = (u16_at(d, p), u16_at(d, p + 2), u32_at(d, p + 4)) {
        let Some(body) = d.get(p + 8..p + 8 + len as usize) else { break };
        p += 8 + len as usize;
        match kind {
            // 슬라이드 목록(0x0FF0)에서 번호 0이 슬라이드, 2는 노트다.
            0x0FF0 => ppt_walk(body, (ver_inst >> 4) == 0, slides),
            // 슬라이드 하나가 시작된다.
            0x03F3 if in_slides => slides.push(Vec::new()),
            0x0FA0 | 0x0FA8 if in_slides => {
                let text = if kind == 0x0FA0 {
                    String::from_utf16_lossy(&body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
                } else {
                    encoding_rs::WINDOWS_1252.decode(body).0.into_owned()
                };
                if let Some(slide) = slides.last_mut() {
                    slide.extend(text.split(['\r', '\u{000B}']).map(str::to_string));
                }
            }
            _ if ver_inst & 0xF == 0xF => ppt_walk(body, in_slides, slides),
            _ => {}
        }
    }
}

// ───────────────────────── 한글 5.x (hwp) ─────────────────────────

fn hangul(cfb: &Cfb) -> Result<Vec<String>, String> {
    let header = cfb.stream("FileHeader").ok_or_else(|| missing("FileHeader"))?;
    if !header.starts_with(b"HWP Document File") {
        return Err(tx("옛 형식 문서의 구조를 읽지 못했습니다").into());
    }
    let flags = u32_at(&header, 36).unwrap_or(0);
    if flags & 2 != 0 {
        return Err(tx("암호가 걸린 문서는 미리볼 수 없습니다").into());
    }
    let compressed = flags & 1 != 0;
    let sections = cfb.streams_starting("BodyText", "Section");
    let mut lines = Vec::new();
    if flags & 4 != 0 || sections.is_empty() {
        // 배포용 문서는 본문이 암호화돼 있어, 문서가 따로 담은 앞부분 글만 보인다.
        if let Some(preview) = cfb.stream("PrvText") {
            let units: Vec<u16> = preview.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            lines.extend(String::from_utf16_lossy(&units).lines().map(str::to_string));
            lines.push(String::new());
            lines.push(tx("(배포용 문서라 앞부분만 보입니다)").to_string());
            return Ok(lines);
        }
        return Err(tx("배포용 문서는 미리볼 수 없습니다").into());
    }
    for section in sections {
        let body = if compressed {
            let mut out = Vec::new();
            flate2::read::DeflateDecoder::new(section.as_slice()).take(MAX_STREAM as u64).read_to_end(&mut out).map_err(|e| e.to_string())?;
            out
        } else {
            section
        };
        hwp_paragraphs(&body, &mut lines);
    }
    Ok(lines)
}

/// 레코드 머리: 종류 10비트, 깊이 10비트, 길이 12비트(꽉 차면 다음 4바이트가 길이).
fn hwp_paragraphs(d: &[u8], lines: &mut Vec<String>) {
    const PARA_TEXT: u32 = 0x43;
    let mut p = 0;
    while let Some(head) = u32_at(d, p) {
        p += 4;
        let tag = head & 0x3FF;
        let mut len = (head >> 20) as usize;
        if len == 0xFFF {
            let Some(l) = u32_at(d, p) else { break };
            len = l as usize;
            p += 4;
        }
        let Some(body) = d.get(p..p + len) else { break };
        p += len;
        if tag != PARA_TEXT {
            continue;
        }
        let units: Vec<u16> = body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut line = String::new();
        let mut k = 0;
        while k < units.len() {
            let u = units[k];
            match u {
                // 글자 하나만 차지하는 제어: 줄 나눔, 문단 끝, 하이픈 따위.
                10 => line.push('\n'),
                13 | 0 | 24..=29 => {}
                30 | 31 => line.push(' '),
                // 나머지 제어 글자는 뒤 7글자와 함께 8글자를 차지한다 (탭은 글로 남긴다).
                1..=9 | 11 | 12 | 14..=23 => {
                    if u == 9 {
                        line.push('\t');
                    }
                    k += 7;
                }
                // 서로게이트 쌍(이모지 등)은 두 글자를 합친다.
                0xD800..=0xDBFF if k + 1 < units.len() && (0xDC00..=0xDFFF).contains(&units[k + 1]) => {
                    let c = 0x10000 + ((u as u32 - 0xD800) << 10) + (units[k + 1] as u32 - 0xDC00);
                    line.push(char::from_u32(c).unwrap_or(' '));
                    k += 1;
                }
                u => line.push(char::from_u32(u as u32).unwrap_or(' ')),
            }
            k += 1;
        }
        lines.push(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_text_drops_field_codes_and_marks_cells() {
        let text: Vec<u16> = "가\u{13}HYPERLINK x\u{14}나\u{15}\r1\u{7}2\u{7}\u{7}다\r".encode_utf16().collect();
        assert_eq!(word_lines(&text), vec!["가나", "1\t2", "다"]);
    }

    #[test]
    fn excel_numbers_and_strings() {
        assert_eq!(rk_value(0x0000_0A0A), 642.0); // 정수 RK
        assert_eq!(rk_value(0x0000_0A0B), 6.42); // 정수 ÷ 100
        assert_eq!(number_text(30.0), "30");
        assert_eq!(number_text(1.5), "1.5");
        // 글이 조각(CONTINUE)을 넘어가면 둘째 조각 앞에 부호 바이트가 하나 더 있다.
        let mut sst = vec![0u8; 8];
        sst[4] = 1; // 고유 문자열 1개
        sst.extend([4, 0, 0, b'a', b'b']); // 4글자 중 2글자
        let cont = [1u8, b'c', 0, b'd', 0]; // 부호 1(UTF-16): c, d
        assert_eq!(shared_strings(vec![&sst, &cont]), vec!["abcd"]);
    }

    #[test]
    fn hangul_paragraph_text_skips_controls() {
        let mut body: Vec<u16> = vec![2, 0, 0, 0, 0, 0, 0, 0]; // 구역 정의 같은 8글자 제어
        body.extend("한글".encode_utf16());
        body.push(9);
        body.extend([0u16; 7]);
        body.extend("끝".encode_utf16());
        body.push(13);
        let bytes: Vec<u8> = body.iter().flat_map(|u| u.to_le_bytes()).collect();
        let mut record = ((0x43u32) | ((bytes.len() as u32) << 20)).to_le_bytes().to_vec();
        record.extend(bytes);
        let mut lines = Vec::new();
        hwp_paragraphs(&record, &mut lines);
        assert_eq!(lines, vec!["한글\t끝"]);
    }


    #[test]
    fn hangul_synthetic_cfb_end_to_end() {
        // 최소 CFB: FileHeader(압축 표시) + BodyText/Section0(raw deflate PARA_TEXT)
        let mut header = b"HWP Document File".to_vec();
        header.resize(36, 0);
        header.extend(1u32.to_le_bytes());
        header.resize(4096, 0);
        let para: Vec<u8> = "한글 본문 \u{1F600}".encode_utf16().chain([13]).flat_map(|u| u.to_le_bytes()).collect();
        let mut record = (0x43u32 | ((para.len() as u32) << 20)).to_le_bytes().to_vec();
        record.extend(&para);
        let mut section = Vec::new();
        {
            use std::io::Write;
            let mut enc = flate2::write::DeflateEncoder::new(&mut section, flate2::Compression::default());
            enc.write_all(&record).unwrap();
            enc.finish().unwrap();
        }
        section.resize(4096, 0);
        let entry = |name: &str, kind: u8, start: u32, size: u64, right: u32, child: u32| {
            let mut e = vec![0u8; 128];
            let n: Vec<u8> = name.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
            e[..n.len()].copy_from_slice(&n);
            e[64..66].copy_from_slice(&(n.len() as u16).to_le_bytes());
            e[66] = kind;
            e[68..72].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            e[72..76].copy_from_slice(&right.to_le_bytes());
            e[76..80].copy_from_slice(&child.to_le_bytes());
            e[116..120].copy_from_slice(&start.to_le_bytes());
            e[120..128].copy_from_slice(&size.to_le_bytes());
            e
        };
        let mut dir = entry("Root Entry", 5, END, 0, 0xFFFF_FFFF, 1);
        dir.extend(entry("FileHeader", 2, 2, 4096, 2, 0xFFFF_FFFF));
        dir.extend(entry("BodyText", 1, 0, 0, 0xFFFF_FFFF, 3));
        dir.extend(entry("Section0", 2, 10, 4096, 0xFFFF_FFFF, 0xFFFF_FFFF));
        let mut fat = vec![END; 128];
        fat[1] = 0xFFFF_FFFD;
        for i in 2..9 { fat[i] = i as u32 + 1; }
        for i in 10..17 { fat[i] = i as u32 + 1; }
        let mut hdr = vec![0u8; 512];
        hdr[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        hdr[30..32].copy_from_slice(&9u16.to_le_bytes());
        hdr[32..34].copy_from_slice(&6u16.to_le_bytes());
        hdr[44..48].copy_from_slice(&1u32.to_le_bytes());
        hdr[56..60].copy_from_slice(&4096u32.to_le_bytes());
        hdr[60..64].copy_from_slice(&END.to_le_bytes());
        hdr[68..72].copy_from_slice(&END.to_le_bytes());
        for i in 0..109 {
            let v: u32 = if i == 0 { 1 } else { 0xFFFF_FFFF };
            hdr[76 + i * 4..80 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut file = hdr;
        file.extend(dir);
        file.extend(fat.iter().flat_map(|v| v.to_le_bytes()));
        file.extend(header);
        file.extend(section);
        let path = std::env::temp_dir().join(format!("rsg-hwp-{}.hwp", std::process::id()));
        std::fs::write(&path, file).unwrap();
        let text = crate::docview::extract(&path).unwrap().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(text, "한글 본문 \u{1F600}\n");
    }

    #[test]
    fn powerpoint_text_comes_from_the_slide_list() {
        let atom = |kind: u16, body: &[u8]| {
            let mut v = 0u16.to_le_bytes().to_vec();
            v.extend(kind.to_le_bytes());
            v.extend((body.len() as u32).to_le_bytes());
            v.extend(body);
            v
        };
        let text: Vec<u8> = "제목\r내용".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut inner = atom(0x03F3, &[0; 20]);
        inner.extend(atom(0x0FA0, &text));
        // 슬라이드 목록 컨테이너: 버전 0xF, 번호 0
        let mut list = 0x000Fu16.to_le_bytes().to_vec();
        list.extend(0x0FF0u16.to_le_bytes());
        list.extend((inner.len() as u32).to_le_bytes());
        list.extend(inner);
        let mut slides = Vec::new();
        ppt_walk(&list, false, &mut slides);
        assert_eq!(slides, vec![vec!["제목".to_string(), "내용".to_string()]]);
    }

    #[test]
    fn not_a_compound_file_is_refused() {
        assert!(Cfb::open(b"hello world, definitely not a compound file".to_vec()).is_err());
    }

    /// 실제 파일로 눈으로 확인하는 용도: `RSG_SAMPLE=경로;경로 cargo test sample -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn sample_files_print_their_text() {
        for path in std::env::var("RSG_SAMPLE").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
            let path = Path::new(path);
            match crate::docview::extract(path) {
                Some(Ok(text)) => {
                    println!("== {} ({} chars)", path.file_name().unwrap().to_string_lossy(), text.chars().count());
                    for line in text.lines().take(12) {
                        println!("   {}", line.chars().take(110).collect::<String>());
                    }
                }
                other => println!("== {}: {:?}", path.display(), other),
            }
        }
    }
}
