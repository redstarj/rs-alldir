//! 복사·이동·삭제: 탐색기와 같은 Windows 파일 작업(IFileOperation).
//! 진행창, 남은 시간, 일시 중지, 취소, 같은 이름 확인은 Windows가 띄운다.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Move,
    /// 휴지통으로.
    Trash,
    /// 영구 삭제.
    Delete,
}

/// 파일 작업 하나. (Windows가 아니면 필드를 읽을 일이 없다.)
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct Item {
    pub from: PathBuf,
    /// 넣을 폴더. 삭제에서는 쓰지 않는다.
    pub to_dir: PathBuf,
    /// 새 이름. 없으면 원래 이름 (겹치면 Windows가 묻는다).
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
}

/// 끝날 때까지 기다린다. 화면 스레드가 아닌 곳에서 부른다. `ui`가 false면 창을 띄우지 않는다.
#[cfg(windows)]
pub fn run(kind: Kind, items: &[Item], ui: bool) -> Report {
    sys::run(kind, items, ui)
}

#[cfg(not(windows))]
pub fn run(_kind: Kind, _items: &[Item], _ui: bool) -> Report {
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
            report.error.get_or_insert_with(|| original.display().to_string());
            continue;
        };
        match trash::os_limited::restore_all([item.clone()]) {
            Ok(()) => report.done.push(Done { from: original.clone(), to: Some(original.clone()), replaced: false }),
            Err(e) => {
                report.error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    report
}

#[cfg(windows)]
mod sys {
    use super::{Done, Item, Kind, Report};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use windows::core::{Ref, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows::Win32::UI::Shell::*;

    /// 사용자가 취소했을 때의 결과 코드.
    const USER_CANCELLED: HRESULT = HRESULT(0x8027_0000_u32 as i32);

    #[derive(Default)]
    struct Seen {
        /// (원본, 새로 생긴 것)
        made: Vec<(PathBuf, PathBuf)>,
        error: Option<String>,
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
    struct Sink(Arc<Mutex<Seen>>);

    impl Sink {
        fn result(&self, hr: HRESULT, from: Ref<'_, IShellItem>, made: Ref<'_, IShellItem>) {
            let Ok(mut seen) = self.0.lock() else { return };
            if hr.is_err() {
                if hr != USER_CANCELLED {
                    let at = path_of(from).map(|p| p.display().to_string()).unwrap_or_default();
                    seen.error.get_or_insert(format!("{at}: {}", hr.message()));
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
            Ok(())
        }
        fn PostRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreMoveItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostMoveItem(&self, _: u32, item: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreCopyItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostCopyItem(&self, _: u32, item: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreDeleteItem(&self, _: u32, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostDeleteItem(&self, _: u32, item: Ref<'_, IShellItem>, hr: HRESULT, made: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            self.result(hr, item, made);
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<'_, IShellItem>) -> windows::core::Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
            Ok(())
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
        flags |= match kind {
            Kind::Copy | Kind::Move => FOF_ALLOWUNDO,
            // 앱이 이미 확인했다. 휴지통에 못 넣어 영구 삭제가 될 때만 Windows가 다시 묻는다.
            Kind::Trash => FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING,
            Kind::Delete => FOF_NOCONFIRMATION,
        };
        if !ui {
            flags |= FOF_NO_UI;
        }
        flags
    }

    fn perform(kind: Kind, items: &[Item], ui: bool, seen: &Arc<Mutex<Seen>>) -> windows::core::Result<bool> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(flags(kind, ui))?;
            let sink: IFileOperationProgressSink = Sink(seen.clone()).into();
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
                        seen.error.get_or_insert(format!("{}: {}", item.from.display(), e.message()));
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

    pub fn run(kind: Kind, items: &[Item], ui: bool) -> Report {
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
        let result = perform(kind, items, ui, &seen);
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
        Report { done, aborted, error }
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
