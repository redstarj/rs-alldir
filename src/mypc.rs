//! "내 PC" 화면에 보여줄 정보: 기본 폴더와 드라이브(종류·전체 크기·남은 공간).

use crate::lang::tr;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DriveKind {
    Local,
    Removable,
    Network,
    Optical,
    Other,
}

impl DriveKind {
    pub fn text(self) -> &'static str {
        match self {
            DriveKind::Local => tr("로컬 디스크", "Local Disk"),
            DriveKind::Removable => tr("이동식 디스크", "Removable Disk"),
            DriveKind::Network => tr("네트워크 드라이브", "Network Drive"),
            DriveKind::Optical => tr("광 드라이브", "Optical Drive"),
            DriveKind::Other => tr("드라이브", "Drive"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub root: PathBuf,
    /// 볼륨 이름 (없으면 빈 문자열).
    pub label: String,
    pub kind: DriveKind,
    pub total: Option<u64>,
    pub free: Option<u64>,
}

impl DriveInfo {
    /// 화면에 보여줄 이름: "Windows (C:)" 또는 "로컬 디스크 (C:)".
    pub fn display_name(&self) -> String {
        let letter = self.root.to_string_lossy().trim_end_matches('\\').to_string();
        let base = if self.label.is_empty() { self.kind.text().to_string() } else { self.label.clone() };
        format!("{base} ({letter})")
    }
}

/// 기본 폴더 (문서·다운로드·동영상·바탕 화면·사진·음악). 실제로 있는 것만.
pub fn known_folders() -> Vec<(String, PathBuf)> {
    [
        (tr("문서", "Documents"), dirs::document_dir()),
        (tr("다운로드", "Downloads"), dirs::download_dir()),
        (tr("동영상", "Videos"), dirs::video_dir()),
        (tr("바탕 화면", "Desktop"), dirs::desktop_dir()),
        (tr("사진", "Pictures"), dirs::picture_dir()),
        (tr("음악", "Music"), dirs::audio_dir()),
    ]
    .into_iter()
    .filter_map(|(n, p)| p.filter(|p| p.is_dir()).map(|p| (n.to_string(), p)))
    .collect()
}

#[cfg(windows)]
mod sys {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(root: *const u16) -> u32;
        pub fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
        pub fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_comp: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fs_len: u32,
        ) -> i32;
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 컴퓨터의 드라이브 목록. 네트워크·광 드라이브는 응답이 느릴 수 있어 크기를 묻지 않는다.
#[cfg(windows)]
pub fn drives() -> Vec<DriveInfo> {
    let mask = unsafe { sys::GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let w = wide(&root);
        let kind = match unsafe { sys::GetDriveTypeW(w.as_ptr()) } {
            3 => DriveKind::Local,
            2 => DriveKind::Removable,
            4 => DriveKind::Network,
            5 => DriveKind::Optical,
            _ => DriveKind::Other,
        };
        let (mut label, mut total, mut free) = (String::new(), None, None);
        if matches!(kind, DriveKind::Local | DriveKind::Removable) {
            let (mut avail, mut tot, mut tfree) = (0u64, 0u64, 0u64);
            if unsafe { sys::GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut tot, &mut tfree) } != 0 {
                total = Some(tot);
                free = Some(avail);
            }
            let mut name = [0u16; 261];
            let ok = unsafe {
                sys::GetVolumeInformationW(
                    w.as_ptr(),
                    name.as_mut_ptr(),
                    name.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            };
            if ok != 0 {
                let n = name.iter().position(|&c| c == 0).unwrap_or(0);
                label = String::from_utf16_lossy(&name[..n]);
            }
            // 매체가 없는 이동식 드라이브는 목록에서 뺀다.
            if kind == DriveKind::Removable && total.is_none() {
                continue;
            }
        }
        out.push(DriveInfo { root: PathBuf::from(root), label, kind, total, free });
    }
    out
}

#[cfg(not(windows))]
pub fn drives() -> Vec<DriveInfo> {
    crate::panel::drive_roots()
        .into_iter()
        .map(|root| DriveInfo { root, label: String::new(), kind: DriveKind::Local, total: None, free: None })
        .collect()
}
