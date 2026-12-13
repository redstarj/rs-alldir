//! Windows 클립보드의 파일 목록. 탐색기와 같은 형식(CF_HDROP + "Preferred DropEffect")을
//! 쓰므로 여기서 복사한 것을 탐색기에 붙여넣을 수 있고, 그 반대도 된다.

// 시험은 사용자의 진짜 클립보드를 건드리지 않고 가짜를 쓴다.
#![cfg_attr(test, allow(dead_code))]

use std::path::PathBuf;

/// 클립보드에 담긴 파일들.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub paths: Vec<PathBuf>,
    /// 잘라내기(옮기기)인지.
    pub cut: bool,
}

/// 클립보드를 잠깐 열지 못했다 (다른 프로그램이 쓰는 중).
#[derive(Debug)]
pub struct Busy;

#[cfg(test)]
pub use fake::{external_copy, make_unreadable, read, sequence, write};
#[cfg(not(test))]
pub use real::{read, sequence, write};

/// 끌어 놓기 데이터에서 파일 경로를 읽는다.
///
/// # Safety
/// `memory`는 CF_HDROP 내용을 담은 살아 있는 전역 메모리여야 한다.
#[cfg(all(test, windows))]
pub unsafe fn paths_in_hdrop(memory: *mut core::ffi::c_void) -> Vec<PathBuf> {
    // SAFETY: 호출하는 쪽이 보장한다.
    unsafe { real::paths_of(windows::Win32::UI::Shell::HDROP(memory)) }
}

#[cfg(test)]
mod fake {
    use super::{Busy, Files};
    use std::cell::RefCell;

    thread_local! {
        static BOARD: RefCell<(u32, Option<Files>)> = const { RefCell::new((0, None)) };
        static UNREADABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub fn sequence() -> u32 {
        BOARD.with(|b| b.borrow().0)
    }

    pub fn read() -> Result<Option<Files>, Busy> {
        if UNREADABLE.with(|u| u.get()) {
            return Err(Busy);
        }
        Ok(BOARD.with(|b| b.borrow().1.clone()))
    }

    /// 다른 프로그램이 클립보드를 붙잡고 있는 것처럼 만든다.
    pub fn make_unreadable() {
        UNREADABLE.with(|u| u.set(true));
    }

    pub fn write(files: Option<&Files>, _text: &str) -> Result<(), Busy> {
        external_copy(files.cloned());
        Ok(())
    }

    /// 다른 프로그램이 클립보드를 바꾼 것처럼 만든다.
    pub fn external_copy(files: Option<Files>) {
        BOARD.with(|b| {
            let mut board = b.borrow_mut();
            *board = (board.0 + 1, files);
        });
    }
}

#[cfg(windows)]
mod real {
    use super::{Busy, Files};
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
    use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
    use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE};
    use windows_core::w;

    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const DROPEFFECT_LINK: u32 = 4;

    /// 클립보드가 바뀔 때마다 늘어나는 번호.
    pub fn sequence() -> u32 {
        // SAFETY: 인자가 없는 조회.
        unsafe { GetClipboardSequenceNumber() }
    }

    fn drop_effect_format() -> u32 {
        // SAFETY: 상수 문자열.
        unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
    }

    /// 열린 클립보드. 버리면 닫는다.
    struct Open(Option<HWND>);

    impl Open {
        fn new(owner: Option<HWND>) -> Result<Open, Busy> {
            for attempt in 0..5 {
                // SAFETY: 닫기는 Drop이 한다.
                if unsafe { OpenClipboard(owner) }.is_ok() {
                    return Ok(Open(owner));
                }
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            Err(Busy)
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: new에서 연 클립보드.
            unsafe {
                let _ = CloseClipboard();
                if let Some(window) = self.0 {
                    let _ = DestroyWindow(window);
                }
            }
        }
    }

    /// `bytes`를 클립보드에 넘긴다.
    fn put(format: u32, bytes: &[u8]) -> Result<(), Busy> {
        // SAFETY: 할당한 크기만큼만 쓴다. 넘기기에 성공하면 메모리는 시스템의 것이다.
        unsafe {
            let memory: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len()).map_err(|_| Busy)?;
            let target = GlobalLock(memory);
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(Busy);
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
                return Err(Busy);
            }
        }
        Ok(())
    }

    fn wide_bytes(units: impl IntoIterator<Item = u16>) -> Vec<u8> {
        units.into_iter().flat_map(u16::to_le_bytes).collect()
    }

    /// CF_HDROP의 내용: 머리말 다음에 0으로 끝나는 경로들, 마지막에 0 하나 더.
    fn drop_files(files: &Files) -> Vec<u8> {
        let header = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
        // SAFETY: 평범한 값만 담은 구조체를 바이트로 본다.
        let mut bytes = unsafe { std::slice::from_raw_parts((&header as *const DROPFILES).cast::<u8>(), std::mem::size_of::<DROPFILES>()) }.to_vec();
        for path in &files.paths {
            bytes.extend(wide_bytes(path.as_os_str().encode_wide().chain([0])));
        }
        bytes.extend([0, 0]);
        bytes
    }

    /// 클립보드를 새로 채운다. `files`가 없으면 글자만 넣는다.
    pub fn write(files: Option<&Files>, text: &str) -> Result<(), Busy> {
        // EmptyClipboard 뒤에 넣으려면 소유 창이 있어야 한다. 다 넣으면 없앤다.
        // SAFETY: 메시지 전용 창 하나를 만든다.
        let owner = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) }.map_err(|_| Busy)?;
        let _open = Open::new(Some(owner)).inspect_err(|_| {
            // SAFETY: 위에서 만든 창.
            let _ = unsafe { DestroyWindow(owner) };
        })?;
        // SAFETY: 열린 클립보드를 비운다.
        unsafe { EmptyClipboard() }.map_err(|_| Busy)?;
        if let Some(files) = files {
            put(CF_HDROP.0 as u32, &drop_files(files))?;
            let effect = if files.cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
            put(drop_effect_format(), &effect.to_le_bytes())?;
        }
        if !text.is_empty() {
            put(CF_UNICODETEXT.0 as u32, &wide_bytes(text.encode_utf16().chain([0])))?;
        }
        Ok(())
    }

    /// # Safety
    /// `drop`은 CF_HDROP 내용을 담은 살아 있는 전역 메모리여야 한다.
    pub unsafe fn paths_of(drop: HDROP) -> Vec<std::path::PathBuf> {
        // SAFETY: 호출하는 쪽이 보장한다.
        unsafe {
            (0..DragQueryFileW(drop, u32::MAX, None))
                .map(|i| {
                    let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                    let len = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                    OsString::from_wide(&name[..len]).into()
                })
                .collect()
        }
    }

    /// 시험용: CF_HDROP 내용을 만들어 Windows가 읽는 경로를 돌려준다. 클립보드는 쓰지 않는다.
    #[cfg(test)]
    pub fn drop_files_round_trip(files: &Files) -> Vec<std::path::PathBuf> {
        let bytes = drop_files(files);
        // SAFETY: 할당한 크기만큼 쓰고, 읽은 뒤 풀어 준다.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory).cast::<u8>(), bytes.len());
            let paths = paths_of(HDROP(memory.0));
            let _ = GlobalUnlock(memory);
            let _ = GlobalFree(Some(memory));
            paths
        }
    }

    /// 클립보드의 파일들. 파일이 아닌 것이 담겨 있으면 `None`.
    pub fn read() -> Result<Option<Files>, Busy> {
        // SAFETY: 형식이 있는지만 본다.
        if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
            return Ok(None);
        }
        let _open = Open::new(None)?;
        // SAFETY: 클립보드가 열린 동안만 핸들을 읽는다.
        unsafe {
            let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32).map_err(|_| Busy)?.0);
            let paths = paths_of(drop);
            let mut cut = false;
            if let Ok(handle) = GetClipboardData(drop_effect_format()) {
                let memory = HGLOBAL(handle.0);
                let value = GlobalLock(memory);
                if !value.is_null() {
                    if GlobalSize(memory) >= 4 {
                        cut = value.cast::<u32>().read_unaligned() & DROPEFFECT_MOVE != 0;
                    }
                    let _ = GlobalUnlock(memory);
                }
            }
            Ok(Some(Files { paths, cut }))
        }
    }
}

#[cfg(not(windows))]
mod real {
    use super::{Busy, Files};

    pub fn sequence() -> u32 {
        0
    }
    pub fn read() -> Result<Option<Files>, Busy> {
        Ok(None)
    }
    pub fn write(_: Option<&Files>, _: &str) -> Result<(), Busy> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::{real, Files};

    fn powershell(script: &str) -> String {
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Sta", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}")])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().replace('\r', "")
    }

    #[test]
    fn windows_reads_back_the_file_list_we_build() {
        let paths = vec![r"C:\a b\첫 파일.txt".into(), r"D:\둘".into()];
        assert_eq!(real::drop_files_round_trip(&Files { paths: paths.clone(), cut: false }), paths);
    }

    /// .NET의 클립보드(탐색기와 같은 형식)와 서로 읽고 쓸 수 있는지.
    #[test]
    #[ignore = "Windows 클립보드를 덮어쓴다: 직접 실행"]
    fn the_real_clipboard_exchanges_files_with_other_programs() {
        let dir = std::env::temp_dir().join(format!("rsalldir_clip_한글 {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("첫 파일.txt"), dir.join("둘.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let effect = "Add-Type -AssemblyName System.Windows.Forms; $s=[Windows.Forms.Clipboard]::GetData('Preferred DropEffect'); $s.ReadByte()";

        for cut in [false, true] {
            let files = Files { paths: vec![a.clone(), b.clone()], cut };
            let before = real::sequence();
            real::write(Some(&files), "글자").unwrap();
            assert_ne!(real::sequence(), before);
            assert_eq!(real::read().unwrap(), Some(files));
            assert_eq!(powershell("(Get-Clipboard -Format FileDropList).FullName"), format!("{}\n{}", a.display(), b.display()));
            assert_eq!(powershell(effect), if cut { "2" } else { "5" });
            assert_eq!(powershell("Get-Clipboard -Format Text -Raw"), "글자");
        }

        powershell(&format!("Set-Clipboard -LiteralPath '{}'", b.display()));
        assert_eq!(real::read().unwrap(), Some(Files { paths: vec![b.clone()], cut: false }));
        powershell("Set-Clipboard -Value 'plain'");
        assert_eq!(real::read().unwrap(), None);
        real::write(None, "").unwrap();
        assert_eq!(powershell("Get-Clipboard -Raw"), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
