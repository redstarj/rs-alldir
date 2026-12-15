//! 내장 편집기가 읽고 쓰는 글 파일. 원래의 글자 방식과 줄 끝을 지킨다.

use std::path::Path;
use std::time::SystemTime;

/// 이보다 큰 파일은 내장 편집기로 열지 않는다.
pub const LIMIT: u64 = 5_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    /// CP949 (예전 메모장의 ANSI).
    Korean,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 BOM",
            Encoding::Utf16Le => "UTF-16 LE",
            Encoding::Korean => "CP949",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    TooLarge,
    Binary,
    /// 읽었다가 그대로 다시 쓸 수 없는 글자 방식.
    Unsupported,
    /// 지금 글자 방식(CP949)으로 적을 수 없는 글자가 있다.
    Unmappable,
    Io,
}

#[derive(Debug)]
pub struct TextFile {
    /// 줄 끝을 `\n`으로 맞춘 내용.
    pub text: String,
    pub encoding: Encoding,
    pub crlf: bool,
    stamp: Option<(SystemTime, u64)>,
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = path.metadata().ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn decode(bytes: &[u8]) -> Result<(String, Encoding), Refusal> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        let text = std::str::from_utf8(rest).map_err(|_| Refusal::Unsupported)?;
        return Ok((text.to_string(), Encoding::Utf8Bom));
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        if rest.len() % 2 != 0 {
            return Err(Refusal::Unsupported);
        }
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16(&units).map(|t| (t, Encoding::Utf16Le)).map_err(|_| Refusal::Unsupported);
    }
    if bytes.contains(&0) {
        return Err(Refusal::Binary);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok((text.to_string(), Encoding::Utf8));
    }
    let (text, broken) = encoding_rs::EUC_KR.decode_without_bom_handling(bytes);
    // 다시 적었을 때 같은 바이트가 아니면 저장하면서 글자를 망친다.
    if broken || encoding_rs::EUC_KR.encode(&text).0 != bytes {
        return Err(Refusal::Unsupported);
    }
    Ok((text.into_owned(), Encoding::Korean))
}

fn encode(text: &str, encoding: Encoding) -> Result<Vec<u8>, Refusal> {
    Ok(match encoding {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf8Bom => [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        Encoding::Korean => {
            let (bytes, _, unmappable) = encoding_rs::EUC_KR.encode(text);
            if unmappable {
                return Err(Refusal::Unmappable);
            }
            bytes.into_owned()
        }
    })
}

impl TextFile {
    pub fn open(path: &Path) -> Result<TextFile, Refusal> {
        let before = stamp(path);
        if path.metadata().map_err(|_| Refusal::Io)?.len() > LIMIT {
            return Err(Refusal::TooLarge);
        }
        let bytes = std::fs::read(path).map_err(|_| Refusal::Io)?;
        let (text, encoding) = decode(&bytes)?;
        // 섞여 있으면 CRLF로 맞춘다.
        let crlf = text.contains("\r\n");
        Ok(TextFile { text: text.replace("\r\n", "\n"), encoding, crlf, stamp: before })
    }

    /// 연 뒤에 다른 곳에서 바뀌었거나 없어졌는지.
    pub fn changed_on_disk(&self, path: &Path) -> bool {
        stamp(path) != self.stamp
    }

    /// `text`를 원래 방식으로 적는다. 임시 파일에 다 쓴 뒤 바꿔치기해서 도중에 끊겨도 원본이 남는다.
    pub fn save(&mut self, path: &Path, text: &str) -> Result<(), Refusal> {
        let lines = text.replace("\r\n", "\n");
        let bytes = encode(&if self.crlf { lines.replace('\n', "\r\n") } else { lines.clone() }, self.encoding)?;
        // 바로 가기 링크면 가리키는 파일을 고친다.
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if real.metadata().is_ok_and(|m| m.permissions().readonly()) {
            return Err(Refusal::Io);
        }
        let mut name = real.file_name().ok_or(Refusal::Io)?.to_os_string();
        name.push(format!(".{}.rsalldir-save", std::process::id()));
        let temp = real.with_file_name(name);
        let written = std::fs::write(&temp, bytes).and_then(|_| replace(&temp, &real));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
            return Err(Refusal::Io);
        }
        self.text = lines;
        self.stamp = stamp(path);
        Ok(())
    }
}

/// `temp`를 `target` 자리에 놓는다. 원래 파일의 속성과 권한을 물려받는다.
#[cfg(windows)]
fn replace(temp: &Path, target: &Path) -> std::io::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{ReplaceFileW, REPLACE_FILE_FLAGS};
    if target.symlink_metadata().is_err() {
        return std::fs::rename(temp, target);
    }
    let (to, from) = (HSTRING::from(target.as_os_str()), HSTRING::from(temp.as_os_str()));
    unsafe { ReplaceFileW(&to, &from, PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None) }.map_err(std::io::Error::other)
}

#[cfg(not(windows))]
fn replace(temp: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::rename(temp, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rsg-textfile-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn saving_without_changes_keeps_every_byte() {
        let korean: &[u8] = b"\xC7\xD1\xB1\xDB\r\nb\r\n";
        for (name, bytes, encoding) in [
            ("utf8", "한글\nb\n".as_bytes().to_vec(), Encoding::Utf8),
            ("bom", b"\xEF\xBB\xBFa\r\nb".to_vec(), Encoding::Utf8Bom),
            ("utf16", vec![0xFF, 0xFE, b'a', 0, b'\r', 0, b'\n', 0], Encoding::Utf16Le),
            ("cp949", korean.to_vec(), Encoding::Korean),
        ] {
            let path = file(name, &bytes);
            let mut opened = TextFile::open(&path).unwrap();
            assert_eq!(opened.encoding, encoding, "{name}");
            assert!(!opened.text.contains('\r'), "{name}");
            let text = opened.text.clone();
            opened.save(&path, &text).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes, "{name}");
            assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "{name}: 임시 파일이 남았다");
        }
    }

    #[test]
    fn what_cannot_be_written_back_is_refused() {
        assert_eq!(TextFile::open(&file("binary", b"MZ\0\x01")).unwrap_err(), Refusal::Binary);
        assert_eq!(TextFile::open(&file("odd", b"\xFF\xFF\xFFz")).unwrap_err(), Refusal::Unsupported);
        assert_eq!(TextFile::open(&file("big", &vec![b'a'; LIMIT as usize + 1])).unwrap_err(), Refusal::TooLarge);
    }

    #[test]
    fn a_letter_cp949_lacks_leaves_the_file_alone() {
        let path = file("unmappable", b"\xC7\xD1");
        let mut opened = TextFile::open(&path).unwrap();
        assert_eq!(opened.save(&path, "한 🙂"), Err(Refusal::Unmappable));
        assert_eq!(std::fs::read(&path).unwrap(), b"\xC7\xD1");
        opened.encoding = Encoding::Utf8;
        opened.save(&path, "한 🙂").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), "한 🙂".as_bytes());
    }

    #[test]
    fn changes_made_elsewhere_are_noticed_and_saving_resets_it() {
        let path = file("elsewhere", b"one");
        let mut opened = TextFile::open(&path).unwrap();
        assert!(!opened.changed_on_disk(&path));
        std::fs::write(&path, b"someone else").unwrap();
        assert!(opened.changed_on_disk(&path));
        opened.save(&path, "mine").unwrap();
        assert!(!opened.changed_on_disk(&path));
    }

    #[test]
    fn a_read_only_file_is_not_overwritten() {
        let path = file("readonly", b"keep");
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions.clone()).unwrap();
        let mut opened = TextFile::open(&path).unwrap();
        assert_eq!(opened.save(&path, "new"), Err(Refusal::Io));
        assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
    }
}
