//! Windows에 들어 있는 아이콘을 그대로 쓴다 (egui판과 같은 모양).
//! 도구줄은 시스템 아이콘 글꼴, 목록·탭은 셸(탐색기)의 폴더·파일 아이콘.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Image, ImageFormat};

/// 도구줄 아이콘 글꼴. Windows 10·11에 들어 있다.
pub const FONT: &str = "Segoe MDL2 Assets";
pub const BACK: &str = "\u{E72B}";
pub const FORWARD: &str = "\u{E72A}";
pub const UP: &str = "\u{E74A}";
pub const NEW_FOLDER: &str = "\u{E8F4}";
pub const LIST: &str = "\u{E8FD}";
pub const PICTURES: &str = "\u{E91B}";
pub const REFRESH: &str = "\u{E72C}";
pub const DOWN: &str = "\u{E70D}";
pub const CLOSE: &str = "\u{E711}";
pub const SEARCH: &str = "\u{E721}";
pub const FOLDER: &str = "\u{E8B7}";
pub const WARNING: &str = "\u{E7BA}";
pub const SYNC: &str = "\u{E895}";
pub const STAR: &str = "\u{E734}";
/// 검색 줄 명령 단추 아이콘 (Segoe MDL2 Assets).
pub const COPY: &str = "\u{E8C8}";
pub const PASTE: &str = "\u{E77F}";
pub const RENAME: &str = "\u{E8AC}";
pub const DELETE: &str = "\u{E74D}";
pub const ARCHIVE: &str = "\u{E7B8}";

/// 셸에서 가져올 아이콘.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Folder,
    Drive,
    /// 소문자 확장자 (없으면 빈 글).
    File(String),
    /// 실제 경로의 아이콘(알려진 폴더, 드라이브). 파일에 직접 묻는다.
    Path(String),
    /// Windows 기본 아이콘 번호(SIID).
    Stock(i32),
}

impl Kind {
    pub fn of(name: &str, is_dir: bool) -> Kind {
        if is_dir {
            return Kind::Folder;
        }
        Kind::File(name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default())
    }

    /// exe·lnk·ico는 확장자 공통 아이콘이 아니라 그 파일 자체의 아이콘을 쓴다.
    pub fn of_path(path: &std::path::Path, is_dir: bool) -> Kind {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
        if !is_dir && matches!(ext.as_str(), "exe" | "lnk" | "ico" | "msi" | "url") {
            return Kind::Path(path.to_string_lossy().into_owned());
        }
        Kind::of(&name, is_dir)
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<Kind, Option<Arc<Image>>>> = RefCell::default();
}

/// 아이콘 그림. 처음 한 번만 셸에 묻고, 못 가져오면 `None`.
pub fn image(kind: Kind) -> Option<Arc<Image>> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        // exe·lnk처럼 파일마다 다른 아이콘이 무한히 쌓이지 않게 상한을 둔다.
        if cache.len() > 512 && !cache.contains_key(&kind) {
            cache.retain(|k, _| !matches!(k, Kind::Path(_)));
            cache.shrink_to_fit();
        }
        cache
            .entry(kind.clone())
            .or_insert_with(|| {
                let (w, h, rgba) = load(&kind)?;
                let mut png = Vec::new();
                image::RgbaImage::from_raw(w, h, rgba)?
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .ok()?;
                Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
            })
            .clone()
    })
}

thread_local! {
    static TYPE_NAMES: RefCell<HashMap<Kind, String>> = RefCell::default();
}

/// 탐색기의 "유형" 글 ("텍스트 문서", "파일 폴더"). Windows가 쓰는 말 그대로이고 종류마다 한 번만 묻는다.
pub fn type_name(kind: &Kind) -> String {
    TYPE_NAMES.with(|cache| {
        let mut cache = cache.borrow_mut();
        // 파일마다 다른 키(Path)가 무한히 쌓이지 않게 아이콘 캐시와 같은 상한을 둔다.
        if cache.len() > 512 && !cache.contains_key(kind) {
            cache.retain(|k, _| !matches!(k, Kind::Path(_)));
            cache.shrink_to_fit();
        }
        cache.entry(kind.clone()).or_insert_with(|| load_type_name(kind)).clone()
    })
}

#[cfg(windows)]
fn load_type_name(kind: &Kind) -> String {
    const TYPE_NAME: u32 = 0x400; // SHGFI_TYPENAME
    const BY_ATTRIBUTES: u32 = 0x10;
    let (name, attributes) = match kind {
        Kind::Folder | Kind::Drive | Kind::Path(_) | Kind::Stock(_) => ("folder".to_string(), 0x10),
        Kind::File(ext) if ext.is_empty() => ("file".to_string(), 0x80),
        Kind::File(ext) => (format!("file.{ext}"), 0x80),
    };
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut info: sys::FileInfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<sys::FileInfo>() as u32;
    if unsafe { sys::SHGetFileInfoW(name.as_ptr(), attributes, &mut info, size, TYPE_NAME | BY_ATTRIBUTES) } == 0 {
        return String::new();
    }
    let end = info.type_name.iter().position(|&c| c == 0).unwrap_or(info.type_name.len());
    String::from_utf16_lossy(&info.type_name[..end])
}

#[cfg(not(windows))]
fn load_type_name(_kind: &Kind) -> String {
    String::new()
}

#[cfg(windows)]
mod sys {
    pub type Handle = *mut core::ffi::c_void;

    #[repr(C)]
    pub struct FileInfo {
        pub icon: Handle,
        pub index: i32,
        pub attributes: u32,
        pub display_name: [u16; 260],
        pub type_name: [u16; 80],
    }

    #[repr(C)]
    pub struct StockIconInfo {
        pub size: u32,
        pub icon: Handle,
        pub image_index: i32,
        pub index: i32,
        pub path: [u16; 260],
    }

    #[repr(C)]
    pub struct IconInfo {
        pub is_icon: i32,
        pub x: u32,
        pub y: u32,
        pub mask: Handle,
        pub color: Handle,
    }

    #[repr(C)]
    pub struct Bitmap {
        pub kind: i32,
        pub width: i32,
        pub height: i32,
        pub width_bytes: i32,
        pub planes: u16,
        pub bits_pixel: u16,
        pub bits: *mut core::ffi::c_void,
    }

    #[repr(C)]
    pub struct BitmapHeader {
        pub size: u32,
        pub width: i32,
        pub height: i32,
        pub planes: u16,
        pub bit_count: u16,
        pub compression: u32,
        pub size_image: u32,
        pub x_per_meter: i32,
        pub y_per_meter: i32,
        pub clr_used: u32,
        pub clr_important: u32,
    }

    #[link(name = "shell32")]
    extern "system" {
        pub fn SHGetFileInfoW(path: *const u16, attributes: u32, info: *mut FileInfo, size: u32, flags: u32) -> usize;
        pub fn SHGetStockIconInfo(id: i32, flags: u32, info: *mut StockIconInfo) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn GetIconInfo(icon: Handle, info: *mut IconInfo) -> i32;
        // tray.rs의 선언과 모양을 맞춘다 (같은 함수를 두 번 선언한다).
        pub fn DestroyIcon(icon: isize) -> i32;
        pub fn GetDC(window: Handle) -> Handle;
        pub fn ReleaseDC(window: Handle, dc: Handle) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        pub fn GetObjectW(object: Handle, size: i32, out: *mut Bitmap) -> i32;
        pub fn GetDIBits(dc: Handle, bitmap: Handle, start: u32, lines: u32, bits: *mut u8, info: *mut BitmapHeader, usage: u32) -> i32;
        pub fn DeleteObject(object: Handle) -> i32;
    }
}

#[cfg(windows)]
fn load(kind: &Kind) -> Option<(u32, u32, Vec<u8>)> {
    const ICON: u32 = 0x100; // SHGFI_ICON / SHGSI_ICON (크게)
    const BY_ATTRIBUTES: u32 = 0x10; // 파일이 없어도 확장자로 아이콘을 고른다
    const NORMAL_FILE: u32 = 0x80;
    let icon = match kind {
        Kind::Folder | Kind::Drive => {
            let id = if *kind == Kind::Folder { 3 } else { 8 }; // SIID_FOLDER, SIID_DRIVEFIXED
            let mut info: sys::StockIconInfo = unsafe { std::mem::zeroed() };
            info.size = std::mem::size_of::<sys::StockIconInfo>() as u32;
            if unsafe { sys::SHGetStockIconInfo(id, ICON, &mut info) } != 0 {
                return None;
            }
            info.icon
        }
        Kind::Stock(id) => {
            let mut info: sys::StockIconInfo = unsafe { std::mem::zeroed() };
            info.size = std::mem::size_of::<sys::StockIconInfo>() as u32;
            if unsafe { sys::SHGetStockIconInfo(*id, ICON, &mut info) } != 0 {
                return None;
            }
            info.icon
        }
        Kind::Path(path) => {
            let name: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut info: sys::FileInfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<sys::FileInfo>() as u32;
            if unsafe { sys::SHGetFileInfoW(name.as_ptr(), 0, &mut info, size, ICON) } == 0 {
                return None;
            }
            info.icon
        }
        Kind::File(ext) => {
            let name: Vec<u16> = format!("file.{ext}").encode_utf16().chain(Some(0)).collect();
            let mut info: sys::FileInfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<sys::FileInfo>() as u32;
            if unsafe { sys::SHGetFileInfoW(name.as_ptr(), NORMAL_FILE, &mut info, size, ICON | BY_ATTRIBUTES) } == 0 {
                return None;
            }
            info.icon
        }
    };
    if icon.is_null() {
        return None;
    }
    let image = icon_pixels(icon);
    unsafe { sys::DestroyIcon(icon as isize) };
    image
}

#[cfg(windows)]
fn icon_pixels(icon: sys::Handle) -> Option<(u32, u32, Vec<u8>)> {
    let mut info: sys::IconInfo = unsafe { std::mem::zeroed() };
    if unsafe { sys::GetIconInfo(icon, &mut info) } == 0 {
        return None;
    }
    let image = bitmap_pixels(info.color, info.mask);
    unsafe {
        sys::DeleteObject(info.color);
        sys::DeleteObject(info.mask);
    }
    image
}

#[cfg(windows)]
fn bitmap_pixels(color: sys::Handle, mask: sys::Handle) -> Option<(u32, u32, Vec<u8>)> {
    let mut bitmap: sys::Bitmap = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<sys::Bitmap>() as i32;
    if color.is_null() || unsafe { sys::GetObjectW(color, size, &mut bitmap) } == 0 {
        return None;
    }
    let (w, h) = (bitmap.width, bitmap.height);
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
        return None;
    }
    let read = |handle: sys::Handle| -> Option<Vec<u8>> {
        let mut header: sys::BitmapHeader = unsafe { std::mem::zeroed() };
        header.size = std::mem::size_of::<sys::BitmapHeader>() as u32;
        header.width = w;
        header.height = -h; // 위에서 아래 순서
        header.planes = 1;
        header.bit_count = 32;
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        let dc = unsafe { sys::GetDC(std::ptr::null_mut()) };
        let lines = unsafe { sys::GetDIBits(dc, handle, 0, h as u32, bytes.as_mut_ptr(), &mut header, 0) };
        unsafe { sys::ReleaseDC(std::ptr::null_mut(), dc) };
        (lines == h).then_some(bytes)
    };
    let mut pixels = read(color)?;
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2); // BGRA -> RGBA
    }
    // 오래된 아이콘은 알파가 없다. 그때는 마스크(흰색 = 투명)를 쓴다.
    if pixels.chunks_exact(4).all(|p| p[3] == 0) {
        let mask = read(mask)?;
        for (p, m) in pixels.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
            p[3] = if m[0] == 0 { 255 } else { 0 };
        }
    }
    Some((w as u32, h as u32, pixels))
}

#[cfg(not(windows))]
fn load(_kind: &Kind) -> Option<(u32, u32, Vec<u8>)> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::*;

    #[test]
    #[cfg(windows)] // 윈도우 API를 쓴다
    fn windows_gives_folder_drive_and_file_icons() {
        for kind in [Kind::Folder, Kind::Drive, Kind::File("txt".into()), Kind::File(String::new())] {
            let image = load(&kind).unwrap_or_else(|| panic!("{kind:?} 아이콘을 못 가져왔다"));
            assert!(image.2.chunks_exact(4).any(|p| p[3] > 0), "{kind:?} 아이콘이 모두 투명하다");
        }
    }
}
