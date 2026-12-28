//! "내 PC": 알려진 폴더와 드라이브를 한 화면에 모은 가상 위치.
//! 탭의 경로가 `SENTINEL`이면 이 화면이다. 0.17.1도 같은 값을 썼다.

use crate::lang::tx;
use std::path::{Path, PathBuf};

pub const SENTINEL: &str = "::mypc::";

pub fn path() -> PathBuf {
    PathBuf::from(SENTINEL)
}

pub fn is(path: &Path) -> bool {
    path.as_os_str() == SENTINEL
}

/// 드라이브 종류. 내 PC에서 종류별 벡터 아이콘으로 그린다.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Folder,
    Ssd,
    Hdd,
    Usb,
    Virtual,
    Network,
    Optical,
    Ram,
    Unknown,
}

/// 목록 한 줄의 표시 정보. 드라이브가 아니거나 알 수 없는 값은 0이다.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub kind: String,
    pub total: u64,
    pub free: u64,
    /// 묶음: 0 알려진 폴더, 1 장치 및 드라이브, 2 네트워크 위치.
    pub group: u8,
    pub drive: DriveKind,
}

/// 버스 종류·탐색 지연·제품명으로 드라이브 종류를 정한다.
/// bus: STORAGE_BUS_TYPE (7 USB, 12 SD, 13 MMC, 14/15 가상, 17 NVMe).
/// seek: 탐색 지연이 있으면 회전 디스크(HDD), 없으면 SSD. 모르면 None.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn classify(bus: Option<u32>, seek: Option<bool>, product: &str, removable: bool) -> DriveKind {
    let name = product.to_ascii_lowercase();
    if matches!(bus, Some(14 | 15))
        || ["virtual", "vhd", "vmware", "vbox", "qemu", "hyper-v"].iter().any(|k| name.contains(k))
    {
        return DriveKind::Virtual;
    }
    if matches!(bus, Some(7 | 12 | 13)) || removable {
        return DriveKind::Usb;
    }
    match seek {
        Some(true) => DriveKind::Hdd,
        Some(false) => DriveKind::Ssd,
        // NVMe(17)·SCM(18)·UFS(19)는 회전 디스크가 아니다.
        None if matches!(bus, Some(17 | 18 | 19)) => DriveKind::Ssd,
        None => DriveKind::Unknown,
    }
}

/// 줄 하나가 드라이브(`C:\` 같은 뿌리)인지. (시험에서만 쓴다.)
#[cfg(test)]
pub fn is_drive(path: &Path) -> bool {
    path.parent().is_none() && path.is_absolute()
}

/// 내 PC에 보이는 알려진 폴더: (표시 이름, 계정 폴더 아래 실제 이름).
const KNOWN_FOLDERS: &[(&str, &str)] = &[
    ("문서", "Documents"),
    ("다운로드", "Downloads"),
    ("동영상", "Videos"),
    ("바탕 화면", "Desktop"),
    ("사진", "Pictures"),
    ("음악", "Music"),
];

/// 계정 폴더 바로 아래의 알려진 폴더인지. 여기서 위로 가면 계정 폴더가 아니라
/// 내 PC로 돌아간다(내 PC에서 들어온 자리로).
pub fn is_known_folder(path: &Path) -> bool {
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    is_known_folder_in(path, &home)
}

fn is_known_folder_in(path: &Path, home: &Path) -> bool {
    if home.as_os_str().is_empty() {
        return false;
    }
    // 윈도우 경로는 대소문자와 끝 구분자를 가리지 않는다.
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let Some(parent) = path.parent() else { return false };
    norm(parent) == norm(home)
        && path
            .file_name()
            .is_some_and(|name| KNOWN_FOLDERS.iter().any(|(_, dir)| name.to_string_lossy().eq_ignore_ascii_case(dir)))
}

/// 알려진 폴더, 드라이브 순서. 각 항목의 이름은 전체 경로라 `내 PC` 경로에 붙여도 그 경로가 된다.
pub fn items() -> Vec<(PathBuf, Item)> {
    let mut out = Vec::new();
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    for (label, dir) in KNOWN_FOLDERS {
        let path = home.join(dir);
        if path.is_dir() {
            out.push((path, Item { label: tx(label).into(), kind: tx("시스템 폴더").into(), total: 0, free: 0, group: 0, drive: DriveKind::Folder }));
        }
    }
    out.extend(drives());
    out
}

/// 지금 연결된 드라이브 뿌리(`C:\`). 드라이브에 묻지 않고 Windows의 목록만 본다.
/// 끊어진 네트워크 드라이브에 `exists()`를 부르면 화면이 몇 초씩 멈추므로 이것을 쓴다.
pub fn drive_roots() -> Vec<String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLogicalDrives() -> u32;
        }
        // SAFETY: 인자 없는 조회다.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| format!("{}:\\", (b'A' + i as u8) as char)).collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".to_string()]
    }
}

/// 경로가 있는 드라이브 종류. 검사 일꾼 수를 정할 때 쓴다.
/// 네트워크 경로나 알 수 없으면 Unknown이다.
pub fn drive_kind_of(path: &Path) -> DriveKind {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
                let (bus, seek, product) = probe(letter);
                classify(bus, seek, &product, false)
            }
            _ => DriveKind::Unknown,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        DriveKind::Unknown
    }
}

/// 모든 고정 드라이브 뿌리. 네트워크·이동식·광학 드라이브는 전체 검사에 넣지 않는다.
pub fn fixed_drive_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLogicalDrives() -> u32;
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        // SAFETY: 인자 없는 조회와 0으로 끝나는 뿌리 문자열 조회뿐이다.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u32)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let letter = (b'A' + i as u8) as char;
                let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
                // SAFETY: 0으로 끝나는 문자열이다. 3이 고정 드라이브다.
                (unsafe { GetDriveTypeW(root.as_ptr()) } == 3)
                    .then(|| PathBuf::from(format!("{letter}:\\")))
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

/// 이 PC에 꽂힌 드라이브의 경로인지(네트워크 드라이브와 `\\서버` 경로는 아니다).
pub fn is_local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let text = path.to_string_lossy();
        let mut chars = text.chars();
        let (Some(letter), Some(':')) = (chars.next(), chars.next()) else { return false };
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        // SAFETY: 0으로 끝나는 문자열이다. 2 이동식, 3 고정, 6 램 디스크.
        matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6)
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

/// 네트워크 드라이브 문자 아래 경로인지. 묻지 않고 종류만 본다.
pub fn is_network_drive(path: &Path) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let text = path.to_string_lossy();
        let mut chars = text.chars();
        let (Some(letter), Some(':')) = (chars.next(), chars.next()) else { return false };
        if !letter.is_ascii_alphabetic() {
            return false;
        }
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        // SAFETY: 0으로 끝나는 문자열이다. 4가 네트워크 드라이브다.
        unsafe { GetDriveTypeW(root.as_ptr()) == 4 }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// 그 경로가 있는 로컬 드라이브의 남은 용량. 네트워크는 묻다가 멈출 수 있어 None.
pub fn free_space(path: &Path) -> Option<u64> {
    if !is_local(path) {
        return None;
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(root: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        }
        let root: Vec<u16> = format!("{}\\", path.to_string_lossy().chars().take(2).collect::<String>()).encode_utf16().chain([0]).collect();
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        // SAFETY: 세 출력 자리는 모두 u64다.
        (unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) } != 0).then_some(avail)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn drives() -> Vec<(PathBuf, Item)> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn SetErrorMode(mode: u32) -> u32;
        fn GetDiskFreeSpaceExW(root: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fs_len: u32,
        ) -> i32;
    }
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    // 빈 카드 판독기에 "디스크를 넣으세요" 창이 뜨지 않게 한다.
    const SEM_FAILCRITICALERRORS: u32 = 1;
    // SAFETY: 인자 없는 조회와 오류 창 끄기뿐이다.
    let mask = unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS);
        GetLogicalDrives()
    };
    let mut local = Vec::new();
    let mut network = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        // SAFETY: 0으로 끝나는 문자열이다.
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        // 종류를 먼저 가려 아이콘과 종류 글자를 정한다. 네트워크·광학은 묻지 않는다.
        let drive = match kind {
            DRIVE_REMOTE => DriveKind::Network,
            DRIVE_CDROM => DriveKind::Optical,
            6 => DriveKind::Ram,
            DRIVE_FIXED | DRIVE_REMOVABLE => {
                let (bus, seek, product) = probe(letter);
                classify(bus, seek, &product, kind == DRIVE_REMOVABLE)
            }
            _ => DriveKind::Unknown,
        };
        let (kind_text, name) = match drive {
            DriveKind::Ssd => (tx("SSD"), tx("로컬 디스크")),
            DriveKind::Hdd => (tx("HDD"), tx("로컬 디스크")),
            DriveKind::Usb => (tx("USB 드라이브"), tx("이동식 디스크")),
            DriveKind::Virtual => (tx("가상 드라이브"), tx("로컬 디스크")),
            DriveKind::Network => (tx("네트워크 드라이브"), tx("네트워크 드라이브")),
            DriveKind::Optical => (tx("CD/DVD 드라이브"), tx("CD/DVD 드라이브")),
            DriveKind::Ram => (tx("RAM 드라이브"), tx("로컬 디스크")),
            _ if kind == DRIVE_REMOVABLE => (tx("이동식 디스크"), tx("이동식 디스크")),
            _ => (tx("로컬 디스크"), tx("로컬 디스크")),
        };
        let (mut label, mut total, mut free) = (String::new(), 0u64, 0u64);
        // 끊어진 네트워크 드라이브와 광학 드라이브는 묻다가 오래 멈출 수 있어 묻지 않는다.
        if kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE {
            let mut buf = [0u16; 261];
            // SAFETY: 버퍼 길이를 함께 넘기고, 쓰지 않는 값은 null이다.
            let ok = unsafe {
                GetVolumeInformationW(root.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
            };
            if ok != 0 {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
                label = String::from_utf16_lossy(&buf[..len]);
            }
            let (mut avail, mut t, mut f) = (0u64, 0u64, 0u64);
            // SAFETY: 세 출력 자리는 모두 u64다.
            if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut t, &mut f) } != 0 {
                total = t;
                free = avail;
            }
        }
        let shown = if label.is_empty() { name.to_string() } else { label };
        let item = (
            PathBuf::from(format!("{letter}:\\")),
            Item { label: format!("{shown} ({letter}:)"), kind: kind_text.into(), total, free, group: if kind == DRIVE_REMOTE { 2 } else { 1 }, drive },
        );
        if kind == DRIVE_REMOTE { network.push(item) } else { local.push(item) }
    }
    local.extend(network);
    local
}


/// 로컬 드라이브의 버스 종류·탐색 지연·제품명을 묻는다. 못 물으면 전부 None/빈 값.
/// 네트워크·광학 드라이브에는 부르지 않는다(묻다가 멈출 수 있다).
#[cfg(windows)]
fn probe(letter: char) -> (Option<u32>, Option<bool>, String) {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sec: *mut std::ffi::c_void, disp: u32, flags: u32, template: *mut std::ffi::c_void) -> isize;
        fn DeviceIoControl(h: isize, code: u32, input: *const u8, in_len: u32, output: *mut u8, out_len: u32, returned: *mut u32, overlapped: *mut std::ffi::c_void) -> i32;
        fn CloseHandle(h: isize) -> i32;
        fn QueryDosDeviceW(name: *const u16, target: *mut u16, len: u32) -> u32;
    }
    // subst·가상 드라이브: DOS 장치 대상이 실제 장치가 아니면 가상이다.
    let dos: Vec<u16> = format!("{letter}:").encode_utf16().chain([0]).collect();
    let mut target = [0u16; 512];
    // SAFETY: 버퍼 길이를 함께 넘긴다.
    let n = unsafe { QueryDosDeviceW(dos.as_ptr(), target.as_mut_ptr(), target.len() as u32) };
    if n > 0 {
        let text = String::from_utf16_lossy(&target[..n as usize]).to_lowercase();
        if text.starts_with("\\??\\") || text.contains("vhd") || text.contains("virtual") {
            return (Some(14), None, String::new());
        }
    }
    // 볼륨 핸들로 먼저 묻고, 답이 비면 실제 디스크(PhysicalDrive) 핸들로 다시 묻는다.
    // 외장 SSD처럼 볼륨 쪽 조회가 막히는 장치가 있어 두 길을 모두 본다.
    let open = |name: &str| -> isize {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: 접근 권한 0(조회 전용), 공유 읽기/쓰기, 기존 장치만 연다.
        unsafe { CreateFileW(wide.as_ptr(), 0, 3, std::ptr::null_mut(), 3, 0, std::ptr::null_mut()) }
    };
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x2D_1400;
    // 핸들 하나로 버스 종류·탐색 지연·제품명·이동식 여부를 묻는다.
    let ask = |h: isize| -> (Option<u32>, Option<bool>, String, bool) {
        let query = |property: u32, out: &mut [u8]| -> bool {
            // STORAGE_PROPERTY_QUERY는 AdditionalParameters까지 12바이트다.
            // 8바이트만 넘기면 드라이버가 입력이 짧다고 거절해 전부 알 수 없음이 된다.
            let input = [property, 0u32, 0u32]; // PropertyId, QueryType(표준), 여유
            let mut returned = 0u32;
            // SAFETY: 입력 12바이트, 출력 버퍼와 길이를 함께 넘긴다.
            unsafe {
                DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, input.as_ptr().cast(), 12, out.as_mut_ptr(), out.len() as u32, &mut returned, std::ptr::null_mut()) != 0
            }
        };
        let mut desc = [0u8; 1024];
        let (mut bus, mut product, mut removable) = (None, String::new(), false);
        if query(0, &mut desc) {
            // STORAGE_DEVICE_DESCRIPTOR: RemovableMedia 10, ProductIdOffset 16, BusType 28.
            let at = |off: usize| u32::from_le_bytes(desc[off..off + 4].try_into().unwrap());
            removable = desc[10] != 0;
            bus = Some(at(28));
            let po = at(16) as usize;
            if po > 0 && po < desc.len() {
                let end = desc[po..].iter().position(|&c| c == 0).map_or(desc.len(), |e| po + e);
                product = String::from_utf8_lossy(&desc[po..end]).into_owned();
            }
        }
        let mut seek_desc = [0u8; 16];
        // StorageDeviceSeekPenaltyProperty(7): 8바이트 뒤 IncursSeekPenalty.
        let mut seek = query(7, &mut seek_desc).then(|| seek_desc[8] != 0);
        if seek.is_none() {
            // StorageDeviceTrimProperty(8): TRIM이 켜져 있으면 SSD로 본다.
            let mut trim_desc = [0u8; 16];
            if query(8, &mut trim_desc) && trim_desc[8] != 0 {
                seek = Some(false);
            }
        }
        (bus, seek, product, removable)
    };

    let volume = open(&format!("\\\\.\\{letter}:"));
    if volume == -1 {
        return (None, None, String::new());
    }
    let (mut bus, mut seek, mut product, mut removable) = ask(volume);
    if bus.is_none() || seek.is_none() {
        // IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS(0x560000): 볼륨이 얹힌 디스크 번호.
        let mut extents = [0u8; 64];
        let mut returned = 0u32;
        // SAFETY: 출력 버퍼와 길이를 함께 넘긴다.
        let ok = unsafe {
            DeviceIoControl(volume, 0x56_0000, std::ptr::null(), 0, extents.as_mut_ptr(), extents.len() as u32, &mut returned, std::ptr::null_mut()) != 0
        };
        if ok {
            // VOLUME_DISK_EXTENTS: 개수 0, 첫 DISK_EXTENT의 DiskNumber는 8.
            let disk = u32::from_le_bytes(extents[8..12].try_into().unwrap());
            let physical = open(&format!("\\\\.\\PhysicalDrive{disk}"));
            if physical != -1 {
                let (b, s, p, r) = ask(physical);
                bus = bus.or(b);
                seek = seek.or(s);
                if product.is_empty() {
                    product = p;
                }
                removable |= r;
                // SAFETY: 방금 연 핸들이다.
                unsafe { CloseHandle(physical) };
            }
        }
    }
    // SAFETY: 방금 연 핸들이다.
    unsafe { CloseHandle(volume) };
    // 이동식 매체로 보고되면 버스 종류를 몰라도 USB 쪽으로 본다.
    if removable && bus.is_none() {
        bus = Some(7);
    }
    (bus, seek, product)
}

#[cfg(not(windows))]
fn drives() -> Vec<(PathBuf, Item)> {
    vec![(PathBuf::from("/"), Item { label: "/".into(), kind: "drive".into(), total: 0, free: 0, group: 1, drive: DriveKind::Unknown })]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentinel_is_recognised_and_other_paths_are_not() {
        assert!(is(&path()));
        assert!(!is(Path::new("C:\\")));
        assert!(!is(Path::new("")));
    }

    #[test]
    fn joining_an_absolute_item_name_gives_that_item() {
        let drive = Path::new("C:\\");
        #[cfg(windows)]
        assert_eq!(path().join(drive), PathBuf::from("C:\\"));
        assert!(is_drive(drive) || !cfg!(windows));
    }

    #[test]
    fn known_folders_are_only_the_ones_under_home() {
        let home = PathBuf::from("home").join("kim");
        for (_, dir) in KNOWN_FOLDERS {
            assert!(is_known_folder_in(&home.join(dir), &home), "{dir}");
        }
        // 대소문자가 달라도 같은 폴더다.
        assert!(is_known_folder_in(&home.join("documents"), &home));
        // 하위 폴더·계정 폴더 자체·다른 곳의 같은 이름은 아니다.
        assert!(!is_known_folder_in(&home.join("Documents").join("sub"), &home));
        assert!(!is_known_folder_in(&home, &home));
        assert!(!is_known_folder_in(&PathBuf::from("elsewhere").join("Documents"), &home));
        assert!(!is_known_folder_in(&home.join("AppData"), &home));
        // 계정 폴더를 모르면 상대 경로를 알려진 폴더로 보지 않는다.
        assert!(!is_known_folder_in(Path::new("Documents"), Path::new("")));
    }

    #[test]
    fn classify_picks_ssd_hdd_usb_virtual() {
        assert_eq!(classify(Some(17), None, "", false), DriveKind::Ssd); // NVMe
        assert_eq!(classify(Some(19), None, "", false), DriveKind::Ssd); // UFS
        assert_eq!(classify(Some(11), Some(false), "", false), DriveKind::Ssd);
        assert_eq!(classify(Some(11), Some(true), "", false), DriveKind::Hdd);
        assert_eq!(classify(Some(7), Some(true), "", false), DriveKind::Usb); // USB HDD도 USB로
        assert_eq!(classify(None, None, "", true), DriveKind::Usb);
        assert_eq!(classify(Some(15), None, "", false), DriveKind::Virtual);
        assert_eq!(classify(Some(11), Some(false), "VMware Virtual disk", false), DriveKind::Virtual);
        assert_eq!(classify(None, None, "", false), DriveKind::Unknown);
    }

    #[cfg(windows)]
    #[test]
    fn lists_at_least_the_system_drive() {
        let all = items();
        assert!(all.iter().any(|(p, i)| is_drive(p) && i.total > 0), "{all:?}");
    }
}
