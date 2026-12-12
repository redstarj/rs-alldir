//! Windows에 들어 있는 아이콘을 그대로 쓴다.
//! 도구줄은 시스템 아이콘 글꼴, 목록·탭은 셸(탐색기)의 폴더·파일 아이콘.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui;

/// 아이콘 글꼴 모음 이름 (`fonts::install`이 등록한다).
pub const FAMILY: &str = "win_icons";

/// 도구줄 아이콘: (아이콘 글꼴 글자, 글꼴이 없을 때 쓸 글자).
pub type Glyph = (char, &'static str);
pub const BACK: Glyph = ('\u{E72B}', "←");
pub const FORWARD: Glyph = ('\u{E72A}', "→");
pub const UP: Glyph = ('\u{E74A}', "▲");
pub const NEW_FOLDER: Glyph = ('\u{E8F4}', "+");
pub const LIST: Glyph = ('\u{E8FD}', "≡");
pub const PICTURES: Glyph = ('\u{E91B}', "▦");
pub const REFRESH: Glyph = ('\u{E72C}', "⟳");
pub const DOWN: Glyph = ('\u{E70D}', "▼");
pub const SETTINGS: Glyph = ('\u{E713}', "");
pub const CLOSE: Glyph = ('\u{E711}', "×");

/// 아이콘 글꼴이 있으면 그 글자를, 없으면 대신 글자를 돌려준다.
pub fn glyph(ctx: &egui::Context, g: Glyph, size: f32) -> egui::RichText {
    let family = egui::FontFamily::Name(FAMILY.into());
    if ctx.fonts(|f| f.families().contains(&family)) {
        egui::RichText::new(g.0).family(family).size(size)
    } else {
        egui::RichText::new(g.1)
    }
}

/// 셸에서 가져올 아이콘.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Folder,
    Drive,
    /// 소문자 확장자 (없으면 빈 글).
    File(String),
}

type Cache = Arc<Mutex<HashMap<Kind, Option<egui::TextureHandle>>>>;

/// 아이콘 텍스처. 처음 한 번만 셸에 묻고, 못 가져오면 `None`.
pub fn texture(ctx: &egui::Context, kind: Kind) -> Option<egui::TextureHandle> {
    let cache: Cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(egui::Id::new("shell_icons")).clone());
    let mut cache = cache.lock().ok()?;
    cache
        .entry(kind.clone())
        .or_insert_with(|| {
            let image = load(&kind)?;
            Some(ctx.load_texture(format!("shell:{kind:?}"), image, egui::TextureOptions::LINEAR))
        })
        .clone()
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
        pub fn DestroyIcon(icon: Handle) -> i32;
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
fn load(kind: &Kind) -> Option<egui::ColorImage> {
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
    unsafe { sys::DestroyIcon(icon) };
    image
}

#[cfg(windows)]
fn icon_pixels(icon: sys::Handle) -> Option<egui::ColorImage> {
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
fn bitmap_pixels(color: sys::Handle, mask: sys::Handle) -> Option<egui::ColorImage> {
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
    Some(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels))
}

#[cfg(not(windows))]
fn load(_kind: &Kind) -> Option<egui::ColorImage> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_gives_folder_drive_and_file_icons() {
        for kind in [Kind::Folder, Kind::Drive, Kind::File("txt".into()), Kind::File(String::new())] {
            let image = load(&kind).unwrap_or_else(|| panic!("{kind:?} 아이콘을 못 가져왔다"));
            assert!(image.pixels.iter().any(|p| p.a() > 0), "{kind:?} 아이콘이 모두 투명하다");
        }
    }
}
