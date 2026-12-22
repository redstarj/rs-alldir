//! 큰 작업(문서 내용 검색 등)이 끝난 뒤 메모리를 윈도우에 돌려준다.
//!
//! 후보 수천 개의 경로와 추출한 문서 글을 읽고 버려도, 힙은 그만큼을
//! 붙잡고 있어 작업 관리자 숫자가 내려가지 않는다. 검색을 닫거나 끌 때
//! 힙을 다듬고 작업 집합(지금 실제로 잡고 있는 물리 메모리)을 비워
//! 숫자가 실제로 내려가게 한다. 다시 쓰면 필요한 만큼만 다시 잡는다.

/// 힙 다듬기 + 작업 집합 반환. 자주 부르면 페이지 폴트만 늘어나므로
/// 검색 종료·끄기 같은 큰 전환에서만 부른다.
pub fn trim() {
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
}
