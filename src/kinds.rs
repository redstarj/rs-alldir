//! 파일 종류 분류: 검색 창의 "이미지만, 문서만" 같은 조건에 쓴다.
//! 종류는 확장명으로만 가린다. 폴더는 목록을 읽어야 알 수 있어 따로 다룬다.

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Document,
    Archive,
    Video,
    Audio,
    Program,
    Folder,
}

/// 화면에 늘어놓는 순서.
pub const ALL: [Kind; 7] = [Kind::Image, Kind::Document, Kind::Archive, Kind::Video, Kind::Audio, Kind::Program, Kind::Folder];

impl Kind {
    /// 선택 상태를 한 바이트에 모으는 비트.
    pub fn bit(self) -> u8 {
        1 << (self as u8)
    }

    /// 화면에 쓰는 이름 (한국어 원문, `tx`로 번역한다).
    pub fn label(self) -> &'static str {
        match self {
            Kind::Image => "이미지",
            Kind::Document => "문서",
            Kind::Archive => "압축 파일",
            Kind::Video => "동영상",
            Kind::Audio => "음악",
            Kind::Program => "프로그램",
            Kind::Folder => "폴더",
        }
    }

}

/// 이름의 확장명이 속한 종류. 어디에도 없으면 None.
pub fn of_name(name: &str) -> Option<Kind> {
    // 색인 전체를 훑을 때 항목마다 부른다. 문자열을 만들거나 목록을 선형으로
    // 훑지 않고, 소문자로 바꾼 확장명을 바로 맞춘다 (확장명은 모두 4자 이하).
    let ext = Path::new(name).extension()?.to_str()?.as_bytes();
    if ext.len() > 4 {
        return None;
    }
    let mut lower = [0u8; 4];
    for (dst, src) in lower.iter_mut().zip(ext) {
        *dst = src.to_ascii_lowercase();
    }
    Some(match &lower[..ext.len()] {
        b"jpg" | b"jpeg" | b"png" | b"gif" | b"bmp" | b"webp" | b"tif" | b"tiff" | b"heic" | b"svg" | b"ico" | b"raw" | b"psd" => Kind::Image,
        b"pdf" | b"doc" | b"docx" | b"xls" | b"xlsx" | b"ppt" | b"pptx" | b"hwp" | b"hwpx" | b"txt" | b"rtf" | b"odt" | b"ods" | b"odp" | b"md" | b"csv" | b"epub" => Kind::Document,
        b"zip" | b"7z" | b"rar" | b"tar" | b"gz" | b"tgz" | b"bz2" | b"xz" | b"iso" | b"cab" | b"alz" | b"egg" => Kind::Archive,
        b"mp4" | b"mkv" | b"avi" | b"mov" | b"wmv" | b"flv" | b"webm" | b"m4v" | b"mpg" | b"mpeg" => Kind::Video,
        b"mp3" | b"wav" | b"flac" | b"aac" | b"ogg" | b"m4a" | b"wma" | b"opus" => Kind::Audio,
        b"exe" | b"msi" | b"bat" | b"cmd" | b"com" | b"ps1" | b"lnk" => Kind::Program,
        _ => return None,
    })
}

/// `mask`에 든 종류 가운데 하나라도 이 이름이 속하면 참. 폴더 비트는 보지 않는다.
pub fn name_in(mask: u8, name: &str) -> bool {
    of_name(name).is_some_and(|kind| mask & kind.bit() != 0)
}

/// 폴더인지 확인할 가치가 있는 이름인지. 파일 하나하나를 읽지 않으려는 거름망이라
/// 알려진 파일 확장명이 붙은 이름만 빼고, "my.folder" 같은 점 있는 폴더 이름은 후보로 둔다.
pub fn may_be_folder(name: &str) -> bool {
    of_name(name).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_pick_the_kind_regardless_of_case() {
        assert_eq!(of_name("사진.JPG"), Some(Kind::Image));
        assert_eq!(of_name("보고서.hwpx"), Some(Kind::Document));
        assert_eq!(of_name("a.tar.gz"), Some(Kind::Archive));
        assert_eq!(of_name("setup.exe"), Some(Kind::Program));
        assert_eq!(of_name("noext"), None);
        assert_eq!(of_name("a.unknown"), None);
    }

    #[test]
    fn several_kinds_combine_as_a_union() {
        let mask = Kind::Image.bit() | Kind::Document.bit();
        assert!(name_in(mask, "a.png"));
        assert!(name_in(mask, "b.pdf"));
        assert!(!name_in(mask, "c.zip"));
        assert!(!name_in(0, "a.png"));
    }

    #[test]
    fn every_kind_has_its_own_bit() {
        let all = ALL.iter().fold(0u8, |acc, k| acc | k.bit());
        assert_eq!(all.count_ones() as usize, ALL.len());
    }

    #[test]
    fn folder_prefilter_skips_names_with_extensions() {
        assert!(may_be_folder("Documents"));
        assert!(may_be_folder("my.folder"));
        assert!(!may_be_folder("a.txt"));
        assert!(!may_be_folder("backup.zip"));
    }
}
