//! Windows 시스템 클립보드의 파일 목록.
//!
//! 탐색기와 같은 형식(CF_HDROP + "Preferred DropEffect")을 쓰므로 여기서 복사한 것을
//! 탐색기에 붙여넣을 수 있고, 그 반대도 된다. 0.17 `clipboard.rs`에서 가져와
//! 파일 전용 API로 단순화했다 (글자 동시 기록·시험용 가짜·순번 조회는 제외).
//! 비Windows에서는 `write`가 Err, `read`가 Ok(None)인 스텁이다.

use std::path::PathBuf;

/// 클립보드에 담긴 파일들.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub paths: Vec<PathBuf>,
    /// 잘라내기(옮기기)인지. false면 복사.
    pub cut: bool,
}

/// 파일 목록을 시스템 클립보드에 쓴다. 경로가 비어 있으면 Err.
#[cfg(windows)]
pub fn write(files: &Files) -> Result<(), String> {
    real::write(files)
}

/// 시스템 클립보드의 파일 목록. 파일이 아닌 것이 담겨 있으면 `None`.
#[cfg(windows)]
pub fn read() -> Result<Option<Files>, String> {
    real::read()
}

/// 시스템 클립보드에 파일이 들어 있는지. 열지 않고 형식만 보므로
/// 메뉴·단추를 그릴 때마다 불러도 가볍다.
#[cfg(windows)]
pub fn has_files() -> bool {
    real::has_files()
}

#[cfg(not(windows))]
pub fn has_files() -> bool {
    false
}

/// 시스템 클립보드를 비운다. 잘라내기 붙여넣기가 끝난 뒤에 쓴다.
#[cfg(windows)]
pub fn clear() -> Result<(), String> {
    real::clear()
}

#[cfg(not(windows))]
pub fn write(_files: &Files) -> Result<(), String> {
    Err(crate::lang::tx("파일 클립보드는 Windows에서만 지원합니다").to_string())
}

#[cfg(not(windows))]
pub fn read() -> Result<Option<Files>, String> {
    Ok(None)
}

#[cfg(not(windows))]
pub fn clear() -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
mod real {
    use super::Files;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::PathBuf;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT};
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE};

    /// 메시지 전용 창의 부모 (HWND_MESSAGE).
    const HWND_MESSAGE: HWND = HWND(-3isize as *mut core::ffi::c_void);

    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const DROPEFFECT_LINK: u32 = 4;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn drop_effect_format() -> u32 {
        let name = wide("Preferred DropEffect");
        // SAFETY: 0으로 끝나는 상수 문자열.
        unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
    }

    /// 열린 클립보드. 버리면 닫고 소유 창도 없앤다.
    struct Open(Option<HWND>);

    impl Open {
        fn new(owner: Option<HWND>) -> Result<Open, String> {
            // 다른 프로그램이 잠깐 붙잡고 있을 수 있어 몇 번 다시 시도한다.
            for attempt in 0..5 {
                // SAFETY: 닫기는 Drop이 한다.
                if unsafe { OpenClipboard(owner) }.is_ok() {
                    return Ok(Open(owner));
                }
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            Err(crate::lang::tx("클립보드를 열 수 없습니다 (다른 프로그램이 사용 중)").to_string())
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: new에서 연 클립보드와 만든 창.
            unsafe {
                let _ = CloseClipboard();
                if let Some(window) = self.0 {
                    let _ = DestroyWindow(window);
                }
            }
        }
    }

    /// `bytes`를 전역 메모리에 담아 클립보드에 넘긴다.
    /// 넘기기에 성공하면 메모리의 소유권은 시스템으로 넘어간다.
    fn put(format: u32, bytes: &[u8]) -> Result<(), String> {
        // SAFETY: 할당한 크기만큼만 쓴다.
        unsafe {
            let memory: HGLOBAL =
                GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len()).map_err(|e| tf!("클립보드 메모리 할당 실패: {e}"; e))?;
            let target = GlobalLock(memory);
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(crate::lang::tx("클립보드 메모리를 잠글 수 없습니다").to_string());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if let Err(e) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(tf!("클립보드에 쓸 수 없습니다: {e}"; e));
            }
        }
        Ok(())
    }

    fn wide_bytes(units: impl IntoIterator<Item = u16>) -> Vec<u8> {
        units.into_iter().flat_map(u16::to_le_bytes).collect()
    }

    /// CF_HDROP의 내용: DROPFILES 머리말 다음에 0으로 끝나는 경로들, 마지막에 0 하나 더.
    fn drop_files(files: &Files) -> Vec<u8> {
        let header = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
        // SAFETY: 평범한 값만 담은 구조체를 바이트로 본다.
        let mut bytes =
            unsafe { std::slice::from_raw_parts((&header as *const DROPFILES).cast::<u8>(), std::mem::size_of::<DROPFILES>()) }.to_vec();
        for path in &files.paths {
            bytes.extend(wide_bytes(path.as_os_str().encode_wide().chain([0])));
        }
        bytes.extend([0, 0]);
        bytes
    }

    /// 메시지 전용 소유 창을 만들어 클립보드를 연다. 닫기는 Open의 Drop이 한다.
    fn open_owned() -> Result<Open, String> {
        let class = wide("STATIC");
        // SAFETY: 메시지 전용 창 하나를 만든다.
        let owner = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .map_err(|_| crate::lang::tx("클립보드 소유 창을 만들 수 없습니다").to_string())?;
        Open::new(Some(owner)).inspect_err(|_| {
            // SAFETY: 위에서 만든 창 (Open이 못 열렸으니 여기서 없앤다).
            let _ = unsafe { DestroyWindow(owner) };
        })
    }

    pub fn clear() -> Result<(), String> {
        let _open = open_owned()?;
        // SAFETY: 열린 클립보드를 비운다.
        unsafe { EmptyClipboard() }.map_err(|e| tf!("클립보드를 비울 수 없습니다: {e}"; e))
    }

    pub fn write(files: &Files) -> Result<(), String> {
        if files.paths.is_empty() {
            return Err(crate::lang::tx("복사할 파일이 없습니다").to_string());
        }
        // EmptyClipboard 뒤에 SetClipboardData가 되려면 소유 창이 있어야 한다.
        let _open = open_owned()?;
        // SAFETY: 열린 클립보드를 비운다.
        unsafe { EmptyClipboard() }.map_err(|e| tf!("클립보드를 비울 수 없습니다: {e}"; e))?;
        put(CF_HDROP.0 as u32, &drop_files(files))?;
        // 탐색기가 쓰는 값: 잘라내기면 MOVE, 복사면 COPY|LINK.
        let effect = if files.cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
        put(drop_effect_format(), &effect.to_le_bytes())?;
        Ok(())
    }

    /// # Safety
    /// `drop`은 CF_HDROP 내용을 담은 살아 있는 전역 메모리여야 한다.
    unsafe fn paths_of(drop: HDROP) -> Vec<PathBuf> {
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

    pub fn has_files() -> bool {
        // SAFETY: 형식이 있는지만 본다. 클립보드를 열지 않는다.
        unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok()
    }

    pub fn read() -> Result<Option<Files>, String> {
        // SAFETY: 형식이 있는지만 본다.
        if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
            return Ok(None);
        }
        let _open = Open::new(None)?;
        // SAFETY: 클립보드가 열린 동안만 핸들을 읽는다.
        unsafe {
            let handle = GetClipboardData(CF_HDROP.0 as u32).map_err(|e| tf!("클립보드를 읽을 수 없습니다: {e}"; e))?;
            let paths = paths_of(HDROP(handle.0));
            if paths.is_empty() {
                return Ok(None);
            }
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
