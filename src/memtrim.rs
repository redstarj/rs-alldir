//! 큰 작업(문서 내용 검색 등)이 끝난 뒤 메모리를 윈도우에 돌려준다.
//!
//! 후보 수천 개의 경로와 추출한 문서 글을 읽고 버려도, 힙은 그만큼을
//! 붙잡고 있어 작업 관리자 숫자가 내려가지 않는다. 검색을 닫거나 끌 때
//! 힙을 다듬고 작업 집합(지금 실제로 잡고 있는 물리 메모리)을 비워
//! 숫자가 실제로 내려가게 한다. 다시 쓰면 필요한 만큼만 다시 잡는다.
//!
//! 설정 → 정보 및 업데이트의 "메모리 진단 로그"를 켜면 반환할 때마다
//! 설정 폴더 `memory-log.txt`에 전후 사용량을 한 줄씩 남긴다 (개발·진단용).

use std::sync::atomic::{AtomicBool, Ordering};

static LOG_ON: AtomicBool = AtomicBool::new(false);

pub fn set_log(on: bool) {
    LOG_ON.store(on, Ordering::Relaxed);
}

/// (작업 집합, 전용 메모리) 바이트. 작업 관리자의 "메모리"가 작업 집합이다.
pub fn usage() -> Option<(u64, u64)> {
    #[cfg(windows)]
    unsafe {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
            return Some((c.working_set_size as u64, c.pagefile_usage as u64));
        }
        None
    }
    #[cfg(not(windows))]
    None
}

fn log_line(label: &str, before: Option<(u64, u64)>, after: Option<(u64, u64)>) {
    if !LOG_ON.load(Ordering::Relaxed) {
        return;
    }
    let mb = |v: Option<(u64, u64)>, i: usize| match v {
        Some(t) => format!("{:.1}", [t.0, t.1][i] as f64 / 1_048_576.0),
        None => "?".into(),
    };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!(
        "{secs} {label} working {} -> {} MB, private {} -> {} MB\n",
        mb(before, 0),
        mb(after, 0),
        mb(before, 1),
        mb(after, 1)
    );
    let path = crate::settings::settings_path().with_file_name("memory-log.txt");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // 로그가 무한히 자라지 않게 256KB를 넘으면 새로 시작한다.
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::write(&path, &line);
        return;
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// 힙 다듬기 + 작업 집합 반환. 자주 부르면 페이지 폴트만 늘어나므로
/// 검색 종료·끄기 같은 큰 전환에서만 부른다. `label`은 진단 로그용이다.
pub fn trim(label: &str) {
    let before = usage();
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Memory::{GetProcessHeap, HeapCompact, HEAP_FLAGS};
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        if let Ok(heap) = GetProcessHeap() {
            let _ = HeapCompact(heap, HEAP_FLAGS(0));
        }
        // (usize::MAX, usize::MAX)는 "작업 집합을 비워라"라는 윈도우 약속이다.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
    log_line(label, before, usage());
}
