//! PDF 내용 검색용 글 추출. 외부 프로그램 없이 스트림을 풀어
//! 글자 그리기 연산자(Tj·TJ·'·")의 문자열을 모은다.
//! ToUnicode CMap이 있으면 CID를 유니코드로 바꾼다.
//! 암호 PDF·이미지 PDF는 글이 안 나올 수 있다.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_STREAM: u64 = 16 * 1024 * 1024;
const MAX_CHARS: usize = 200_000;

pub fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub fn extract(path: &Path) -> Option<String> {
    if std::fs::metadata(path).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if !data.starts_with(b"%PDF") {
        return None;
    }
    Some(extract_bytes(&data))
}

fn streams(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = find(&data[i..], b"stream") {
        let start = i + pos + 6;
        // "endstream"의 stream은 건너뛴다.
        if pos >= 3 && &data[i + pos - 3..i + pos] == b"end" {
            i = start;
            continue;
        }
        let mut begin = start;
        if data.get(begin) == Some(&b'\r') {
            begin += 1;
        }
        if data.get(begin) == Some(&b'\n') {
            begin += 1;
        }
        let Some(end_rel) = find(&data[begin..], b"endstream") else { break };
        let mut end = begin + end_rel;
        while end > begin && matches!(data[end - 1], b'\n' | b'\r') {
            end -= 1;
        }
        let raw = &data[begin..end];
        // 사전에 FlateDecode가 있으면 zlib로 푼다. 실패하면 원본 그대로.
        let dict_start = i + pos;
        let dict = &data[dict_start.saturating_sub(512)..dict_start];
        if find(dict, b"FlateDecode").is_some() {
            let mut buf = Vec::new();
            if flate2::read::ZlibDecoder::new(raw).take(MAX_STREAM).read_to_end(&mut buf).is_ok() && !buf.is_empty() {
                out.push(buf);
            }
        } else if raw.len() as u64 <= MAX_STREAM {
            out.push(raw.to_vec());
        }
        i = begin + end_rel + 9;
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// ToUnicode CMap: <0001> <AC00> 짝과 범위.
fn cmap(streams: &[Vec<u8>]) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for s in streams {
        let text = String::from_utf8_lossy(s);
        if !text.contains("beginbf") {
            continue;
        }
        for line in text.lines() {
            let hexes: Vec<&str> = line
                .split(|c: char| c == '<' || c == '>' || c.is_whitespace() || c == '[' || c == ']')
                .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_hexdigit()))
                .collect();
            if hexes.len() == 2 {
                if let (Ok(code), Some(ch)) = (u32::from_str_radix(hexes[0], 16), decode_hex_text(hexes[1])) {
                    map.insert(code, ch);
                }
            } else if hexes.len() >= 3 {
                // bfrange: 시작 끝 첫값
                if let (Ok(a), Ok(b), Ok(first)) = (
                    u32::from_str_radix(hexes[0], 16),
                    u32::from_str_radix(hexes[1], 16),
                    u32::from_str_radix(hexes[2], 16),
                ) {
                    if b >= a && b - a < 4096 {
                        for (k, code) in (a..=b).enumerate() {
                            if let Some(ch) = char::from_u32(first + k as u32) {
                                map.insert(code, ch.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

fn decode_hex_text(hex: &str) -> Option<String> {
    // ToUnicode 값은 UTF-16BE 코드 단위 나열이다.
    let units: Vec<u16> = (0..hex.len()).step_by(4).filter_map(|i| u16::from_str_radix(hex.get(i..i + 4)?, 16).ok()).collect();
    if units.is_empty() { return None; }
    Some(String::from_utf16_lossy(&units))
}

fn decode_bytes(bytes: &[u8], map: &HashMap<u32, String>) -> String {
    // UTF-16BE BOM
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    if !map.is_empty() && bytes.len() % 2 == 0 && bytes.len() >= 2 {
        let mut out = String::new();
        let mut hit = false;
        for c in bytes.chunks_exact(2) {
            let code = u16::from_be_bytes([c[0], c[1]]) as u32;
            match map.get(&code) {
                Some(s) => {
                    out.push_str(s);
                    hit = true;
                }
                None => {
                    if let Some(ch) = char::from_u32(code) {
                        if !ch.is_control() {
                            out.push(ch);
                        }
                    }
                }
            }
        }
        if hit {
            return out;
        }
    }
    // 그 외: UTF-8 우선, 안 되면 EUC-KR(한글 PDF의 옛 인코딩 근사).
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

/// 내용 스트림에서 글자 연산자 앞의 문자열들을 모은다.
fn text_of_stream(s: &[u8], map: &HashMap<u32, String>, out: &mut String) {
    let mut i = 0;
    let mut last_string: Option<Vec<u8>> = None;
    let mut array_strings: Vec<Vec<u8>> = Vec::new();
    let mut in_array = false;
    while i < s.len() && out.chars().count() < MAX_CHARS {
        match s[i] {
            b'(' => {
                let (bytes, next) = literal_string(s, i);
                if in_array {
                    array_strings.push(bytes);
                } else {
                    last_string = Some(bytes);
                }
                i = next;
            }
            b'<' if s.get(i + 1) != Some(&b'<') => {
                if let Some(end) = find(&s[i..], b">") {
                    let hex: String = s[i + 1..i + end].iter().filter(|b| b.is_ascii_hexdigit()).map(|b| *b as char).collect();
                    let bytes: Vec<u8> = (0..hex.len()).step_by(2).filter_map(|k| u8::from_str_radix(hex.get(k..k + 2)?, 16).ok()).collect();
                    if in_array {
                        array_strings.push(bytes);
                    } else {
                        last_string = Some(bytes);
                    }
                    i += end + 1;
                } else {
                    break;
                }
            }
            b'[' => {
                in_array = true;
                array_strings.clear();
                i += 1;
            }
            b']' => {
                in_array = false;
                i += 1;
            }
            b'T' if s.get(i + 1) == Some(&b'j') => {
                if let Some(bytes) = last_string.take() {
                    out.push_str(&decode_bytes(&bytes, map));
                    out.push(' ');
                }
                i += 2;
            }
            b'T' if s.get(i + 1) == Some(&b'J') => {
                for bytes in array_strings.drain(..) {
                    out.push_str(&decode_bytes(&bytes, map));
                }
                out.push(' ');
                i += 2;
            }
            b'\'' | b'"' => {
                if let Some(bytes) = last_string.take() {
                    out.push_str(&decode_bytes(&bytes, map));
                    out.push('\n');
                }
                i += 1;
            }
            b'T' if matches!(s.get(i + 1), Some(b'd') | Some(b'D') | Some(b'*')) => {
                out.push('\n');
                i += 2;
            }
            _ => i += 1,
        }
    }
}

fn literal_string(s: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut depth = 1usize;
    let mut i = start + 1;
    while i < s.len() {
        match s[i] {
            b'\\' => {
                i += 1;
                if i >= s.len() {
                    break;
                }
                match s[i] {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'(' => out.push(b'('),
                    b')' => out.push(b')'),
                    b'\\' => out.push(b'\\'),
                    c @ b'0'..=b'7' => {
                        let mut v = (c - b'0') as u32;
                        for _ in 0..2 {
                            match s.get(i + 1) {
                                Some(n @ b'0'..=b'7') => {
                                    v = v * 8 + (n - b'0') as u32;
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(v as u8);
                    }
                    b'\n' | b'\r' => {}
                    c => out.push(c),
                }
                i += 1;
            }
            b'(' => {
                depth += 1;
                out.push(b'(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return (out, i + 1);
                }
                out.push(b')');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    (out, i)
}

pub fn extract_bytes(data: &[u8]) -> String {
    let all = streams(data);
    let map = cmap(&all);
    let mut out = String::new();
    for s in &all {
        if find(s, b"beginbf").is_some() {
            continue;
        }
        text_of_stream(s, &map, &mut out);
        if out.chars().count() >= MAX_CHARS {
            break;
        }
    }
    out.chars().take(MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdf_with_stream(stream: &[u8], flate: bool) -> Vec<u8> {
        let body = if flate {
            use std::io::Write;
            let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(stream).unwrap();
            enc.finish().unwrap()
        } else {
            stream.to_vec()
        };
        let filter = if flate { " /Filter /FlateDecode" } else { "" };
        let mut pdf = format!("%PDF-1.4\n1 0 obj\n<< /Length {}{filter} >>\nstream\n", body.len()).into_bytes();
        pdf.extend_from_slice(&body);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        pdf
    }

    #[test]
    fn extracts_literal_and_array_text() {
        let pdf = pdf_with_stream(b"BT (Hello budget) Tj [(wor) 10 (ld)] TJ ET", false);
        let text = extract_bytes(&pdf);
        assert!(text.contains("Hello budget"), "{text}");
        assert!(text.contains("world"), "{text}");
    }

    #[test]
    fn extracts_flate_and_utf16_hex() {
        // <FEFF...> UTF-16BE "예산"
        let pdf = pdf_with_stream(b"BT <FEFFC608C0B0> Tj ET", true);
        assert!(extract_bytes(&pdf).contains("예산"));
    }

    #[test]
    fn tounicode_cmap_maps_cids() {
        let cmap_stream = b"/CIDInit /ProcSet findresource begin\n1 begincmap\n2 beginbfchar\n<0001> <C608>\n<0002> <C0B0>\nendbfchar\nendcmap";
        let mut pdf = pdf_with_stream(cmap_stream, false);
        pdf.extend_from_slice(&pdf_with_stream(b"BT <00010002> Tj ET", false));
        assert!(extract_bytes(&pdf).contains("예산"));
    }
}
