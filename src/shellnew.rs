//! 빈 곳 메뉴의 "새 문서": Windows에 등록된 새로 만들기 양식(ShellNew)을 읽어,
//! 설치된 프로그램의 문서 형식만 보인다.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 새 파일에 넣을 내용.
#[derive(Clone, Debug)]
pub enum Body {
    Bytes(Vec<u8>),
    /// Windows에 등록된 양식 파일. (Windows에서만 만든다.)
    #[cfg_attr(not(windows), allow(dead_code))]
    Template(PathBuf),
}

pub struct Kind {
    pub ext: &'static str,
    /// 메뉴 동작 이름.
    pub id: &'static str,
    /// 메뉴에 보일 글(한국어 키).
    pub label: &'static str,
    /// 새 파일 이름(한국어 키, 확장자 없이).
    pub name: &'static str,
    pub body: Body,
}

const WANTED: &[(&str, &str, &str, &str)] = &[
    ("docx", "new_ext_docx", "새 Word 문서", "새 Word 문서"),
    ("xlsx", "new_ext_xlsx", "새 Excel 통합 문서", "새 Excel 통합 문서"),
    ("pptx", "new_ext_pptx", "새 PowerPoint 프레젠테이션", "새 PowerPoint 프레젠테이션"),
    ("hwp", "new_ext_hwp", "새 한글 문서 (hwp)", "새 한글 문서"),
    ("hwpx", "new_ext_hwpx", "새 한글 문서 (hwpx)", "새 한글 문서"),
    ("bmp", "new_ext_bmp", "새 비트맵 이미지", "새 비트맵 이미지"),
    ("zip", "new_ext_zip", "새 압축 파일 (zip)", "새 압축 파일"),
];

/// 빈 zip 파일(끝 기록만 있다).
const EMPTY_ZIP: [u8; 22] = [0x50, 0x4b, 5, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// 이 PC에서 만들 수 있는 형식. 처음 한 번만 레지스트리를 읽는다.
pub fn kinds() -> &'static [Kind] {
    static KINDS: OnceLock<Vec<Kind>> = OnceLock::new();
    KINDS.get_or_init(|| {
        WANTED
            .iter()
            .filter_map(|&(ext, id, label, name)| {
                let body = if ext == "zip" { Some(Body::Bytes(EMPTY_ZIP.to_vec())) } else { registered(ext) }?;
                Some(Kind { ext, id, label, name, body })
            })
            .collect()
    })
}

/// 덮어쓰지 않고 새 파일을 만든다.
pub fn create(body: &Body, dest: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let bytes = match body {
        Body::Bytes(bytes) => bytes.clone(),
        Body::Template(path) => std::fs::read(path)?,
    };
    std::fs::File::create_new(dest)?.write_all(&bytes)
}

/// 양식 파일 이름을 실제 경로로. 이름만 적혀 있으면 Windows의 양식 폴더에서 찾는다.
#[cfg(windows)]
fn template(name: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(name);
    if direct.is_absolute() {
        return direct.is_file().then_some(direct);
    }
    ["SystemRoot", "ProgramData", "APPDATA"]
        .iter()
        .zip(["ShellNew", r"Microsoft\Windows\Templates", r"Microsoft\Windows\Templates"])
        .filter_map(|(var, sub)| std::env::var_os(var).map(|base| PathBuf::from(base).join(sub).join(name)))
        .find(|p| p.is_file())
}

#[cfg(windows)]
fn registered(ext: &str) -> Option<Body> {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::*;

    fn value(key: &str, name: &str) -> Option<Vec<u8>> {
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let mut size = 0u32;
        // SAFETY: 먼저 크기만 묻고, 그 크기의 버퍼에 읽는다.
        unsafe {
            if RegGetValueW(HKEY_CLASSES_ROOT, &key, &name, RRF_RT_ANY, None, None, Some(&mut size)) != ERROR_SUCCESS {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if RegGetValueW(HKEY_CLASSES_ROOT, &key, &name, RRF_RT_ANY, None, Some(data.as_mut_ptr().cast()), Some(&mut size)) != ERROR_SUCCESS {
                return None;
            }
            data.truncate(size as usize);
            Some(data)
        }
    }
    let text = |bytes: Vec<u8>| {
        let wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        String::from_utf16_lossy(&wide)
    };
    let body = |key: &str| {
        if let Some(name) = value(key, "FileName") {
            return template(&text(name)).map(Body::Template);
        }
        if let Some(data) = value(key, "Data") {
            return Some(Body::Bytes(data));
        }
        value(key, "NullFile").map(|_| Body::Bytes(Vec::new()))
    };

    let root = format!(".{ext}");
    if let Some(found) = body(&format!(r"{root}\ShellNew")) {
        return Some(found);
    }
    // `.ext\프로그램ID\ShellNew` 꼴.
    let mut subkeys = Vec::new();
    // SAFETY: 연 키를 닫고, 이름 버퍼의 길이를 함께 넘긴다.
    unsafe {
        let mut handle = HKEY::default();
        if RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(root.as_str()), None, KEY_READ, &mut handle) != ERROR_SUCCESS {
            return None;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(handle, index, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            subkeys.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(handle);
    }
    subkeys.iter().find_map(|sub| body(&format!(r"{root}\{sub}\ShellNew")))
}

#[cfg(not(windows))]
fn registered(_ext: &str) -> Option<Body> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_zip_is_a_valid_archive_and_nothing_is_overwritten() {
        let dest = std::env::temp_dir().join(format!("rsalldir_shellnew_{}.zip", std::process::id()));
        let _ = std::fs::remove_file(&dest);
        let zip = kinds().iter().find(|k| k.ext == "zip").expect("zip은 늘 있다");
        create(&zip.body, &dest).unwrap();
        assert!(zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap().is_empty());
        assert!(create(&zip.body, &dest).is_err());
        let _ = std::fs::remove_file(&dest);
    }
}
