//! 복사·이동·삭제: 탐색기와 같은 Windows 파일 작업(IFileOperation).
//! 진행창, 남은 시간, 일시 중지, 취소는 Windows가 띄운다. 같은 이름 결정은 앱이 먼저 한다.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// 도는 파일 작업의 진행 숫자와 취소 요청. 화면 쪽과 작업 스레드가 함께 본다.
#[derive(Default, Debug)]
pub struct Control {
    cancel: AtomicBool,
    /// Windows가 알려 주는 전체 일의 양과 끝난 양 (UpdateProgress).
    work_total: AtomicU64,
    work_done: AtomicU64,
    /// 끝난 항목 수 (폴더 안 파일까지 센다).
    items_done: AtomicU64,
}

impl Control {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// (끝난 양, 전체 양, 끝난 항목 수). 전체 양이 0이면 아직 모르는 것이다.
    pub fn progress(&self) -> (u64, u64, u64) {
        (
            self.work_done.load(Ordering::SeqCst),
            self.work_total.load(Ordering::SeqCst),
            self.items_done.load(Ordering::SeqCst),
        )
    }

    /// 진행 퍼센트. 전체를 모르거나 0이면 None, 넘으면 100으로 자른다.
    pub fn percent(&self) -> Option<u64> {
        let (done, total, _) = self.progress();
        (total > 0).then(|| (done.min(total) * 100 / total).min(100))
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn set_work(&self, total: u64, done: u64) {
        // Windows는 전체 양을 도중에 늘리기도 한다. 줄어든 숫자로 거꾸로 가지 않게 한다.
        self.work_total.fetch_max(total, Ordering::SeqCst);
        self.work_done.fetch_max(done, Ordering::SeqCst);
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn item_done(&self) {
        self.items_done.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Move,
    /// 휴지통으로.
    Trash,
    /// 영구 삭제.
    Delete,
}

/// 앱이 이미 결정한 작업이라 Windows 확인창을 다시 띄우지 않는다.
/// 복사·이동은 겹침 계획, 삭제는 앱 확인을 거친 뒤에만 여기로 온다.
pub fn suppresses_confirmation(_kind: Kind) -> bool {
    true
}

/// 파일 작업 하나. (Windows가 아니면 필드를 읽을 일이 없다.)
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct Item {
    pub from: PathBuf,
    /// 넣을 폴더. 삭제에서는 쓰지 않는다.
    pub to_dir: PathBuf,
    /// 새 이름. 없으면 원래 이름 (겹침 결정은 호출 쪽 계획에서 끝낸다).
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub from: PathBuf,
    pub to: Option<PathBuf>,
    /// 있던 것을 덮어썼거나 합쳤다. 되돌리면 원래 것까지 잃으므로 되돌리지 않는다.
    pub replaced: bool,
}

#[derive(Default, Debug)]
pub struct Report {
    pub done: Vec<Done>,
    /// 사용자가 취소했거나 건너뛴 것이 있다.
    pub aborted: bool,
    pub error: Option<String>,
    /// 실패한 항목 전체 목록(경로: 이유). 작업 기록 상세에서 잘리지 않게 보여 준다.
    pub failures: Vec<String>,
}

/// 끝날 때까지 기다린다. 화면 스레드가 아닌 곳에서 부른다. `ui`가 false면 창을 띄우지 않는다.
pub fn run(kind: Kind, items: &[Item], ui: bool) -> Report {
    run_controlled(kind, items, ui, None, None)
}

/// 진행 숫자를 `control`에 적고, 취소 요청이 오면 다음 항목부터 멈춘다.
/// `owner`는 Windows 진행창의 주인 창 핸들이다 (진행창이 뒤에 숨지 않게).
#[cfg(windows)]
pub fn run_controlled(kind: Kind, items: &[Item], ui: bool, control: Option<Arc<Control>>, owner: Option<isize>) -> Report {
    sys::run(kind, items, ui, control, owner)
}

#[cfg(not(windows))]
pub fn run_controlled(_kind: Kind, _items: &[Item], _ui: bool, _control: Option<Arc<Control>>, _owner: Option<isize>) -> Report {
    Report { error: Some("Windows only".to_string()), ..Default::default() }
}

/// 휴지통에 보낸 것을 원래 자리로 되돌린다. 같은 경로가 여러 번이면 가장 나중 것.
pub fn restore(originals: &[PathBuf]) -> Report {
    let all = match trash::os_limited::list() {
        Ok(all) => all,
        Err(e) => return Report { error: Some(e.to_string()), ..Default::default() },
    };
    let lower = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
    let mut report = Report::default();
    for original in originals {
        let want = lower(original);
        let newest = all.iter().filter(|i| lower(&i.original_path()) == want).max_by_key(|i| i.time_deleted);
        let Some(item) = newest else {
            report.failures.push(original.display().to_string());
            report.error.get_or_insert_with(|| original.display().to_string());
            continue;
        };
        match trash::os_limited::restore_all([item.clone()]) {
            Ok(()) => report.done.push(Done { from: original.clone(), to: Some(original.clone()), replaced: false }),
            Err(e) => {
                report.failures.push(format!("{}: {e}", original.display()));
                report.error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    report
}

#[cfg(windows)]
mod sys {
    use super::{suppresses_confirmation, Control, Done, Item, Kind, Report};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use windows::core::{Error, Ref, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{E_ABORT, HWND};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows::Win32::UI::Shell::*;

    /// 사용자가 취소했을 때의 결과 코드.
    const USER_CANCELLED: HRESULT = HRESULT(0x8027_0000_u32 as i32);

    #[derive(Default)]
    struct Seen {
        /// (원본, 새로 생긴 것)
        made: Vec<(PathBuf, PathBuf)>,
        error: Option<String>,
        failures: Vec<String>,
    }

    fn path_of(item: Ref<'_, IShellItem>) -> Option<PathBuf> {
        unsafe {
            let name = item.as_ref()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(name.0 as *const _));
            path
        }
    }

    #[windows_core::implement(IFileOperationProgressSink)]
    struct Sink {
        seen: Arc<Mutex<Seen>>,
        control: Option<Arc<Control>>,
        kind: Kind,
    }

    impl Sink {
        /// 취소 요청이 있으면 E_ABORT로 다음 항목부터 멈춘다.
        /// (Pre*Item에서 오류를 돌려주면 남은 작업이 모두 취소된다.)
        fn check_cancel(&self) -> windows::core::Result<()> {
            if self.control.as_ref().is_some_and(|c| c.cancel_requested()) {
                Err(Error::from_hresult(E_ABORT))
            } else {
                Ok(())
            }
        }

        fn result(&self, hr: HRESULT, from: Ref<'_, IShellItem>, made: Ref<'_, IShellItem>) {
            if hr.is_ok() {
                if let Some(control) = &self.control {
                    control.item_done();
                }
            }
            let Ok(mut seen) = self.seen.lock() else { return };
            if hr.is_err() {
                if hr != USER_CANCELLED {
                    let at = path_of(from).map(|p| p.display().to_string()).unwrap_or_default();
                    let failure = format!("{at}: {}", hr.message());
                    if seen.failures.len() < 500 {
                        seen.failures.push(failure.clone());
                    }
                    seen.error.get_or_insert(failure);
                }
            } else if let (Some(from), Some(made)) = (path_of(from), path_of(made)) {
                seen.made.push((from, made));
            }
        }
    }

    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn StartOperations(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            self.check_cancel()
        }
        fn PostRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreMoveItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            self.check_cancel()
        }
        fn PostMoveItem(&self, _: u32, item: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreCopyItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            self.check_cancel()
        }
        fn PostCopyItem(&self, _: u32, item: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreDeleteItem(&self, flags: u32, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.check_cancel()?;
            // 영구 삭제를 시켰는데 휴지통으로 가려 하면, 조용히 휴지통에 넣지 말고 멈추고 알린다.
            // TSF_DELETE_RECYCLE_IF_POSSIBLE이 켜져 있으면 그 항목은 휴지통으로 간다.
            if self.kind == Kind::Delete && flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
                if let Ok(mut seen) = self.seen.lock() {
                    let failure: String = crate::lang::tx("영구 삭제를 시켰는데 휴지통으로 가려 해서 멈췄습니다").into();
                    if seen.failures.len() < 500 {
                        seen.failures.push(failure.clone());
                    }
                    seen.error.get_or_insert(failure);
                }
                return Err(Error::from_hresult(E_ABORT));
            }
            Ok(())
        }
        fn PostDeleteItem(&self, _: u32, item: Ref<'_, IShellItem>, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            self.check_cancel()
        }
        fn PostNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, total: u32, done: u32) -> windows::core::Result<()> {
            if let Some(control) = &self.control {
                control.set_work(u64::from(total), u64::from(done));
            }
            self.check_cancel()
        }
        fn ResetTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
    }

    fn shell_item(path: &Path) -> windows::core::Result<IShellItem> {
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }
    }

    fn flags(kind: Kind, ui: bool) -> FILEOPERATION_FLAGS {
        let mut flags = FOF_NOCONFIRMMKDIR | FOFX_SHOWELEVATIONPROMPT;
        if suppresses_confirmation(kind) {
            // 겹침·삭제는 앱이 이미 정했다. Windows가 같은 것을 다시 묻지 않게 한다.
            // 관리자 권한 승격과 휴지통 불가 시 영구 삭제 경고는 아래 플래그로 남긴다.
            flags |= FOF_NOCONFIRMATION;
        }
        flags |= match kind {
            Kind::Copy | Kind::Move => FOF_ALLOWUNDO,
            // 휴지통에 못 넣어 영구 삭제가 될 때만 Windows가 다시 묻는다.
            Kind::Trash => FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING,
            Kind::Delete => FILEOPERATION_FLAGS(0),
        };
        if !ui {
            flags |= FOF_NO_UI;
        }
        flags
    }

    fn perform(kind: Kind, items: &[Item], ui: bool, seen: &Arc<Mutex<Seen>>, control: Option<Arc<Control>>, owner: Option<isize>) -> windows::core::Result<bool> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(flags(kind, ui))?;
            // 주인 창을 정해야 Windows 진행창(취소 버튼 포함)이 앱 뒤에 숨지 않는다.
            if let Some(hwnd) = owner.filter(|h| *h != 0) {
                let _ = op.SetOwnerWindow(HWND(hwnd as *mut core::ffi::c_void));
            }
            let sink: IFileOperationProgressSink = Sink { seen: seen.clone(), control, kind }.into();
            let cookie = op.Advise(&sink)?;
            for item in items {
                let queued = shell_item(&item.from).and_then(|from| {
                    let name = item.name.as_ref().map(HSTRING::from);
                    let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
                    match kind {
                        Kind::Copy => op.CopyItem(&from, &shell_item(&item.to_dir)?, name, None),
                        Kind::Move => op.MoveItem(&from, &shell_item(&item.to_dir)?, name, None),
                        Kind::Trash | Kind::Delete => op.DeleteItem(&from, None),
                    }
                });
                if let Err(e) = queued {
                    if let Ok(mut seen) = seen.lock() {
                        let failure = format!("{}: {}", item.from.display(), e.message());
                        if seen.failures.len() < 500 {
                            seen.failures.push(failure.clone());
                        }
                        seen.error.get_or_insert(failure);
                    }
                }
            }
            let performed = op.PerformOperations();
            let aborted = op.GetAnyOperationsAborted().map(|b| b.as_bool()).unwrap_or(false);
            let _ = op.Unadvise(cookie);
            if !aborted {
                performed?;
            }
            Ok(aborted)
        }
    }

    pub fn run(kind: Kind, items: &[Item], ui: bool, control: Option<Arc<Control>>, owner: Option<isize>) -> Report {
        // 겹치는 자리에 이미 있던 것: 덮어썼는지 알아보려고 미리 본다.
        let existed: Vec<PathBuf> = items
            .iter()
            .filter_map(|i| {
                let name = i.name.clone().map(Into::into).or_else(|| i.from.file_name().map(|n| n.to_os_string()))?;
                let target = i.to_dir.join(name);
                target.symlink_metadata().is_ok().then_some(target)
            })
            .collect();
        let there: Vec<bool> = items.iter().map(|i| i.from.symlink_metadata().is_ok()).collect();
        let seen: Arc<Mutex<Seen>> = Default::default();
        let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let result = perform(kind, items, ui, &seen, control, owner);
        if started.is_ok() {
            unsafe { CoUninitialize() };
        }
        let mut seen = seen.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
        let done = match kind {
            // 지운 것은 실제로 없어졌는지로 센다.
            Kind::Trash | Kind::Delete => items
                .iter()
                .zip(&there)
                .filter(|(i, there)| **there && i.from.symlink_metadata().is_err())
                .map(|(i, _)| Done { from: i.from.clone(), to: None, replaced: false })
                .collect(),
            // 폴더를 합칠 때는 안의 항목도 알려 오므로 요청한 것만 남긴다.
            Kind::Copy | Kind::Move => seen
                .made
                .drain(..)
                .filter(|(from, _)| items.iter().any(|i| &i.from == from))
                .map(|(from, to)| Done { from, replaced: existed.contains(&to), to: Some(to) })
                .collect(),
        };
        let (aborted, error) = match result {
            Ok(aborted) => (aborted, seen.error),
            Err(e) => (false, Some(seen.error.unwrap_or_else(|| e.message()))),
        };
        Report { done, aborted, error, failures: seen.failures }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rsalldir-ops-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/folder")).unwrap();
        fs::create_dir_all(dir.join("dest")).unwrap();
        fs::write(dir.join("src/a.txt"), "new").unwrap();
        fs::write(dir.join("src/folder/in.txt"), "inside").unwrap();
        dir
    }

    fn item(dir: &std::path::Path, from: &str) -> Item {
        Item { from: dir.join("src").join(from), to_dir: dir.join("dest"), name: None }
    }

    #[test]
    fn copying_reports_what_was_made() {
        let d = temp("copy");
        let report = run(Kind::Copy, &[item(&d, "a.txt"), item(&d, "folder")], false);
        assert_eq!(report.error, None);
        assert_eq!(report.done.len(), 2, "{report:?}");
        assert_eq!(report.done[0].to, Some(d.join("dest").join("a.txt")));
        assert!(report.done.iter().all(|x| !x.replaced));
        assert_eq!(fs::read_to_string(d.join("dest/folder/in.txt")).unwrap(), "inside");
        assert!(d.join("src/a.txt").exists());
    }

    #[test]
    fn moving_takes_the_source_away() {
        let d = temp("move");
        let report = run(Kind::Move, &[item(&d, "a.txt")], false);
        assert_eq!(report.done, vec![Done { from: d.join("src").join("a.txt"), to: Some(d.join("dest").join("a.txt")), replaced: false }]);
        assert!(!d.join("src/a.txt").exists());
    }

    #[test]
    fn a_new_name_keeps_both_files() {
        let d = temp("both");
        fs::write(d.join("dest/a.txt"), "old").unwrap();
        let mut it = item(&d, "a.txt");
        it.name = Some("a (2).txt".to_string());
        let report = run(Kind::Copy, &[it], false);
        assert_eq!(report.done[0].to, Some(d.join("dest").join("a (2).txt")));
        assert!(!report.done[0].replaced);
        assert_eq!(fs::read_to_string(d.join("dest/a.txt")).unwrap(), "old");
    }

    #[test]
    fn an_overwritten_file_is_marked() {
        let d = temp("over");
        fs::write(d.join("dest/a.txt"), "old").unwrap();
        let report = run(Kind::Copy, &[item(&d, "a.txt")], false);
        assert!(report.done[0].replaced, "{report:?}");
    }

    #[test]
    fn permanent_delete_removes_files_and_folders() {
        let d = temp("delete");
        let report = run(Kind::Delete, &[item(&d, "a.txt"), item(&d, "folder")], false);
        assert_eq!(report.done.len(), 2, "{report:?}");
        assert!(!d.join("src/a.txt").exists() && !d.join("src/folder").exists());
    }

    #[test]
    fn a_missing_source_is_an_error_and_the_rest_still_happens() {
        let d = temp("missing");
        let report = run(Kind::Copy, &[item(&d, "none.txt"), item(&d, "a.txt")], false);
        assert!(report.error.is_some(), "{report:?}");
        assert_eq!(report.done.len(), 1);
    }

    #[test]
    #[ignore = "Windows 진행창이 잠깐 뜰 수 있고 휴지통을 쓴다: 직접 실행"]
    fn with_windows_ui_plain_jobs_finish_without_asking() {
        let d = temp("ui");
        assert_eq!(run(Kind::Copy, &[item(&d, "a.txt")], true).done.len(), 1);
        fs::remove_file(d.join("dest/a.txt")).unwrap();
        assert_eq!(run(Kind::Move, &[item(&d, "a.txt")], true).done.len(), 1);
        let moved = Item { from: d.join("dest").join("a.txt"), to_dir: PathBuf::new(), name: None };
        let report = run(Kind::Trash, &[moved], true);
        assert_eq!((report.done.len(), report.aborted), (1, false), "{report:?}");
    }

    #[test]
    #[ignore = "휴지통을 쓴다: 직접 실행"]
    fn a_trashed_file_comes_back() {
        let d = temp("trash");
        let report = run(Kind::Trash, &[item(&d, "a.txt")], false);
        assert_eq!(report.done.len(), 1, "{report:?}");
        assert!(!d.join("src/a.txt").exists());
        let back = restore(&[d.join("src").join("a.txt")]);
        assert_eq!(back.error, None, "{back:?}");
        assert_eq!(fs::read_to_string(d.join("src/a.txt")).unwrap(), "new");
    }
}

#[cfg(test)]
mod control_tests {
    use super::{suppresses_confirmation, Control, Kind};

    #[test]
    fn percent_is_clamped_and_unknown_without_total() {
        let c = Control::new();
        assert_eq!(c.percent(), None);
        c.set_work(200_000, 100_000);
        assert_eq!(c.percent(), Some(50));
        // 전체가 늘어도 끝난 양이 거꾸로 가지 않는다.
        c.set_work(300_000, 90_000);
        assert_eq!(c.progress(), (100_000, 300_000, 0));
        c.set_work(300_000, 999_999);
        assert_eq!(c.percent(), Some(100));
    }

    #[test]
    fn decided_jobs_do_not_ask_windows_again() {
        for kind in [Kind::Copy, Kind::Move, Kind::Trash, Kind::Delete] {
            assert!(suppresses_confirmation(kind), "{kind:?}");
        }
    }

    #[test]
    fn cancel_flag_sticks() {
        let c = Control::new();
        assert!(!c.cancel_requested());
        c.request_cancel();
        assert!(c.cancel_requested());
    }
}
