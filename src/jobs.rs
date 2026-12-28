//! 오래 걸리는 파일 작업은 화면 스레드 밖에서 한 번에 하나씩 돌린다.
use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};

/// 작업 중에는 창을 닫거나 끝내지 않는다 (중간에 끊기면 파일이 반만 옮겨진다).
pub static BUSY: AtomicBool = AtomicBool::new(false);

pub struct JobDone {
    pub status: String,
    pub undo: Option<undo::UndoEntry>,
    /// 전부 성공했는지. 잘라내기 클립보드는 성공한 뒤에만 비운다.
    pub ok: bool,
}

impl JobDone {
    pub(crate) fn status(status: impl Into<String>) -> Self {
        JobDone { status: status.into(), undo: None, ok: true }
    }

    pub(crate) fn failed(status: impl Into<String>) -> Self {
        JobDone { status: status.into(), undo: None, ok: false }
    }
}

fn password(path: &Path) -> Option<String> {
    crate::archive_password(path)
}

/// Windows 파일 작업을 돌리고, 되돌릴 수 있는 것만 기록한다.
fn run_ops(kind: ops::Kind, items: &[ops::Item], verb: &str, control: Option<std::sync::Arc<ops::Control>>, owner: Option<isize>) -> JobDone {
    let report = ops::run_controlled(kind, items, true, control, owner);
    let count = report.done.len();
    // 덮어쓰거나 합친 것은 되돌리면 원래 있던 것까지 잃으므로 기록하지 않는다.
    let kept = report.done.iter().filter(|d| !d.replaced);
    let undo = match kind {
        ops::Kind::Copy => Some(undo::UndoEntry::Copy(kept.filter_map(|d| d.to.clone()).collect())),
        ops::Kind::Move => Some(undo::UndoEntry::Move(kept.filter_map(|d| Some((d.from.clone(), d.to.clone()?))).collect())),
        ops::Kind::Trash => Some(undo::UndoEntry::Trash(kept.map(|d| d.from.clone()).collect())),
        ops::Kind::Delete => None,
    }
    .filter(|entry| !entry.is_empty());
    let mut status = tf!("{count}개 {verb} 완료"; count, verb);
    if report.aborted {
        status.push_str(crate::lang::tx(" · 취소했거나 건너뛴 것이 있습니다"));
    }
    let ok = !report.aborted && report.error.is_none() && count == items.len();
    if let Some(error) = report.error {
        status.push_str(&tf!(" · 오류: {error}"; error));
    }
    JobDone { status, undo, ok }
}

fn extract_one(path: &Path, dest: &Path, flat: bool, pw: Option<&str>, conflict: fs_ops::Conflict, style: fs_ops::NameStyle, control: Option<std::sync::Arc<ops::Control>>, owner: Option<isize>) -> Result<(), String> {
    if !flat {
        return archive::extract_to_pw(path, "", dest, pw).map(|_| ());
    }
    // 먼저 빈 임시 폴더에 풀고, 일반 이동과 같은 겹침 계획으로 옮긴다.
    // 결정은 설정·자체 확인 창에서 이미 끝났으므로 Windows 확인창은 다시 뜨지 않는다.
    let temp = fs_ops::unique_dest(dest, ".rsalldir-extract");
    let result = archive::extract_to_pw(path, "", &temp, pw).and_then(|made| {
        let mut children: Vec<PathBuf> = std::fs::read_dir(&made)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .collect();
        children.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
        let items = fs_ops::plan_transfer(&children, dest, conflict, true, style)?;
        if items.is_empty() {
            return Ok(());
        }
        let report = ops::run_controlled(ops::Kind::Move, &items, true, control, owner);
        if let Some(error) = report.error {
            return Err(error);
        }
        // 취소·건너뛰기를 완료로 보고하지 않는다. 안 옮겨진 것은 임시 폴더와 함께 지워진다.
        if report.aborted {
            return Err(crate::lang::tx("취소했거나 건너뛴 것이 있습니다").into());
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&temp);
    result
}

/// 폴더 없이 풀 때 겹치는 맨 위 이름들. 대상에 이미 있거나, 여러 압축 파일끼리 겹치는 경우다.
fn flat_extract_overlap(archives: &[PathBuf], dest: &Path) -> Result<Vec<String>, String> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut overlap = Vec::new();
    for archive in archives {
        for item in archive::list_pw(archive, "", password(archive).as_deref())? {
            let key = item.name.to_lowercase();
            if (dest.join(&item.name).symlink_metadata().is_ok() || seen.contains(&key)) && !overlap.contains(&item.name) {
                overlap.push(item.name.clone());
            }
            seen.insert(key);
        }
    }
    Ok(overlap)
}

/// `names` 가운데 `dest`에 이미 있는 것.
fn existing_names(names: &[String], dest: &Path) -> Vec<String> {
    names.iter().filter(|n| dest.join(n).symlink_metadata().is_ok()).cloned().collect()
}

/// 고른 항목을 `dest`에 바로 푼다. 겹치면 새 이름이 붙는다. (푼 개수, 첫 오류).
fn extract_names(drag: &ArchiveDrag, dest: &Path) -> (usize, Option<String>) {
    // 고른 항목 이름은 서로 달라 풀릴 자리가 겹치지 않는다.
    let results = crate::parallel::map_ordered(&drag.names, |name| {
        let inner_path = if drag.inner.is_empty() { name.clone() } else { format!("{}/{name}", drag.inner) };
        archive::extract_to_pw(&drag.zip, &inner_path, dest, drag.pw.as_deref()).map(|_| ())
    });
    let done = results.iter().filter(|r| r.is_ok()).count();
    (done, results.into_iter().find_map(Result::err))
}

/// 덮어쓰기·건너뛰기: 먼저 빈 임시 폴더에 풀고, 일반 복사와 같은 규칙으로 옮긴다.
fn extract_merging(drag: &ArchiveDrag, dest: &Path, conflict: fs_ops::Conflict, style: fs_ops::NameStyle, control: Option<std::sync::Arc<ops::Control>>, owner: Option<isize>) -> Result<usize, String> {
    let temp = fs_ops::unique_dest(dest, ".rsalldir-extract");
    let result = (|| {
        std::fs::create_dir_all(&temp).map_err(|e| tf!("폴더 만들기 실패: {e}"; e))?;
        let made = drag.extract_to(&temp)?;
        let items = fs_ops::plan_transfer(&made, dest, conflict, true, style)?;
        if items.is_empty() {
            return Ok(0);
        }
        let report = ops::run_controlled(ops::Kind::Move, &items, true, control, owner);
        if let Some(error) = report.error {
            return Err(error);
        }
        if report.aborted {
            return Err(crate::lang::tx("취소했거나 건너뛴 것이 있습니다").into());
        }
        Ok(items.len())
    })();
    let _ = std::fs::remove_dir_all(&temp);
    result
}

impl App {
    pub(crate) fn run_job(&mut self, label: &str, work: impl FnOnce() -> JobDone + Send + 'static) -> bool {
        self.run_job_controlled(label, None, work)
    }

    /// 복사·이동·삭제처럼 진행 숫자와 취소를 화면에 보여 줄 작업.
    pub(crate) fn run_job_controlled(&mut self, label: &str, control: Option<std::sync::Arc<ops::Control>>, work: impl FnOnce() -> JobDone + Send + 'static) -> bool {
        if BUSY.swap(true, Ordering::SeqCst) {
            // 무엇이 돌고 있는지 같이 알려 준다. 그냥 "다른 작업"만으로는 멈춘 줄 안다.
            self.status = if self.job_label.is_empty() {
                crate::lang::tx("다른 작업이 끝난 뒤에 다시 하세요").into()
            } else {
                format!("{} ({})", crate::lang::tx("다른 작업이 끝난 뒤에 다시 하세요"), self.job_label)
            };
            return false;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        self.job_rx = Some(rx);
        self.job_control = control;
        self.job_label = label.into();
        self.job_started = Some(std::time::Instant::now());
        self.status = label.into();
        true
    }

    /// 상태 줄 취소 버튼. 다음 항목부터 멈추고, 이미 끝난 것은 그대로 둔다.
    pub(crate) fn cancel_job(&mut self) {
        if let Some(control) = &self.job_control {
            control.request_cancel();
            self.status = crate::lang::tx("취소 요청됨 · 멈추는 중…").into();
        }
    }

    /// 도는 작업의 진행 글. 숫자가 없으면 지난 시간만이라도 보여 준다.
    fn job_progress_text(&self) -> Option<String> {
        let started = self.job_started?;
        let elapsed = crate::format::fmt_elapsed(started.elapsed().as_secs());
        let Some(control) = &self.job_control else {
            return Some(format!("{} · {elapsed}", self.job_label));
        };
        if control.cancel_requested() {
            return Some(format!("{} · {elapsed}", crate::lang::tx("취소 요청됨 · 멈추는 중…")));
        }
        let (done, total, items) = control.progress();
        Some(match control.percent() {
            Some(percent) => format!(
                "{} · {} / {} ({percent}%) · {elapsed}",
                self.job_label,
                crate::format::fmt_count(done.min(total)),
                crate::format::fmt_count(total)
            ),
            None if items > 0 => format!("{} · {} · {elapsed}", self.job_label, tf!("{}개 처리", crate::format::fmt_count(items))),
            None => format!("{} · {elapsed}", self.job_label),
        })
    }

    pub(crate) fn poll_job(&mut self) -> bool {
        let Some(rx) = &self.job_rx else { return false };
        match rx.try_recv() {
            Ok(done) => {
                self.status = done.status;
                if let Some(entry) = done.undo {
                    self.undo.push(entry);
                }
                // 잘라내기 붙여넣기는 성공한 뒤에만 클립보드에서 지운다.
                // 그 사이 다른 것을 복사했으면 그건 건드리지 않는다.
                if let Some(paths) = self.pending_basket_clear.take() {
                    if done.ok {
                        self.settings.basket.retain(|item| !paths.contains(&item.path));
                        self.save_settings();
                    }
                }
                if let Some(paths) = self.pending_cut.take() {
                    if done.ok {
                        if self.clipboard == paths {
                            self.clipboard.clear();
                            self.clipboard_cut = false;
                        }
                        if matches!(clipboard::read(), Ok(Some(files)) if files.cut && files.paths == paths) {
                            let _ = clipboard::clear();
                        }
                    }
                }
            }
            Err(TryRecvError::Empty) => {
                // 진행 숫자·지난 시간을 상태 줄에 계속 새로 적는다.
                if let Some(text) = self.job_progress_text() {
                    if text != self.status {
                        self.status = text;
                        return true;
                    }
                }
                return false;
            }
            Err(TryRecvError::Disconnected) => self.status = crate::lang::tx("작업이 중단되었습니다").into(),
        }
        self.job_rx = None;
        self.job_control = None;
        self.job_label.clear();
        self.job_started = None;
        BUSY.store(false, Ordering::SeqCst);
        self.refresh_all();
        true
    }

    /// 복사 또는 이동. 붙여넣기·반대 패널·끌어다 놓기가 모두 여기로 온다.
    pub(crate) fn transfer(&mut self, srcs: Vec<PathBuf>, dest: PathBuf, moving: bool) -> bool {
        self.transfer_with(srcs, dest, moving, None)
    }

    pub(crate) fn transfer_with(&mut self, srcs: Vec<PathBuf>, dest: PathBuf, moving: bool, chosen: Option<fs_ops::Conflict>) -> bool {
        if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
            self.status = crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into();
            return false;
        }
        let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
        if conflict == fs_ops::Conflict::Ask {
            let names = fs_ops::conflict_names(&srcs, &dest);
            if !names.is_empty() {
                self.pending_conflict = Some((srcs, dest, moving, names));
                return true;
            }
        }
        let items = match fs_ops::plan_transfer(&srcs, &dest, conflict, moving, fs_ops::NameStyle::parse(&self.settings.copy_name)) {
            Ok(items) => items,
            Err(e) => {
                self.status = e;
                return false;
            }
        };
        if items.is_empty() {
            self.status = crate::lang::tx("복사하거나 옮길 것이 없습니다").into();
            return false;
        }
        let (kind, verb) = if moving { (ops::Kind::Move, crate::lang::tx("이동")) } else { (ops::Kind::Copy, crate::lang::tx("복사")) };
        let control = ops::Control::new();
        let owner = tray::main_window();
        let job_control = control.clone();
        self.run_job_controlled(&tf!("{verb}하는 중…"; verb), Some(control), move || run_ops(kind, &items, verb, Some(job_control), owner))
    }

    pub(crate) fn delete(&mut self, paths: Vec<PathBuf>, permanent: bool) {
        let items: Vec<ops::Item> = paths.into_iter().map(|from| ops::Item { from: fs_ops::native(&from), to_dir: PathBuf::new(), name: None }).collect();
        if items.is_empty() {
            return;
        }
        let (kind, verb) = if permanent { (ops::Kind::Delete, crate::lang::tx("영구 삭제")) } else { (ops::Kind::Trash, crate::lang::tx("휴지통 이동")) };
        let control = ops::Control::new();
        let owner = tray::main_window();
        let job_control = control.clone();
        self.run_job_controlled(&tf!("{verb} 중…"; verb), Some(control), move || run_ops(kind, &items, verb, Some(job_control), owner));
    }

    pub(crate) fn undo_last(&mut self) {
        if BUSY.load(Ordering::SeqCst) {
            self.status = crate::lang::tx("다른 작업이 끝난 뒤에 다시 하세요").into();
            return;
        }
        let Some(entry) = self.undo.pop() else {
            self.status = crate::lang::tx("되돌릴 것이 없습니다").into();
            return;
        };
        self.run_job(crate::lang::tx("되돌리는 중…"), move || match entry {
            undo::UndoEntry::Trash(originals) => {
                let report = ops::restore(&originals);
                JobDone::status(match report.error {
                    Some(e) => tf!("되돌리기: {}개 복원, 실패: {e}", report.done.len(); e),
                    None => tf!("되돌리기: {}개 복원", report.done.len()),
                })
            }
            entry => {
                let mut one = undo::UndoStack::new(1);
                one.push(entry);
                let report = one.undo_with(|p| {
                    let item = ops::Item { from: p.to_path_buf(), to_dir: PathBuf::new(), name: None };
                    ops::run(ops::Kind::Trash, &[item], true).error.map_or(Ok(()), Err)
                });
                JobDone::status(match report.failed.first() {
                    Some(e) => tf!("되돌리기: {}개 완료, {}개 실패 · {e}", report.done, report.failed.len(); e),
                    None => tf!("되돌리기: {}개 완료", report.done),
                })
            }
        });
    }

    /// 고른 압축 파일들을 푼다. `flat`이면 폴더 없이 바로, 아니면 압축 파일 이름 폴더에.
    pub(crate) fn extract_selected(&mut self, dest: PathBuf, flat: bool) {
        let a = self.active;
        let archives: Vec<PathBuf> = self.panels[a].selected_paths().into_iter().filter(|p| p.is_file() && archive::is_archive(p)).collect();
        self.extract_archives(dest, flat, archives, None);
    }

    pub(crate) fn extract_archives(&mut self, dest: PathBuf, flat: bool, archives: Vec<PathBuf>, chosen: Option<fs_ops::Conflict>) {
        if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
            self.status = crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into();
            return;
        }
        if archives.is_empty() {
            self.status = crate::lang::tx("압축 파일을 선택하세요").into();
            return;
        }
        if let Some(locked) = archives.iter().find(|p| password(p).is_none() && archive::needs_password(p)) {
            self.pending_archive = Some(locked.clone());
            self.input.clear();
            self.input_mode = InputMode::Password;
            self.status = crate::lang::tx("암호를 넣은 뒤 압축 풀기를 다시 하세요").into();
            return;
        }
        let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
        if flat && chosen.is_none() && matches!(conflict, fs_ops::Conflict::Ask | fs_ops::Conflict::Newer) {
            // 풀린 파일 시각은 "지금"이라 Newer도 가릴 수 없어 자체 창에서 묻는다.
            match flat_extract_overlap(&archives, &dest) {
                Ok(overlap) if !overlap.is_empty() => {
                    self.pending_conflict = Some((Vec::new(), dest, false, overlap));
                    self.pending_flat_extract = Some(archives);
                    return;
                }
                Ok(_) => {}
                Err(e) => {
                    self.status = e;
                    return;
                }
            }
        }
        let style = fs_ops::NameStyle::parse(&self.settings.copy_name);
        let control = ops::Control::new();
        let owner = tray::main_window();
        let job_control = control.clone();
        self.run_job_controlled(crate::lang::tx("압축 푸는 중…"), flat.then_some(control), move || {
            // 병렬처리: 폴더 없이 풀기(flat)는 겹침 계획을 차례로 세워야 해서 차례로 하고,
            // 압축 파일마다 자기 폴더에 푸는 경우만 나눠 돌린다. 폴더 이름이 겹치면 차례로.
            let stems: std::collections::HashSet<String> = archives.iter().map(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()).collect();
            let results = if !flat && stems.len() == archives.len() {
                crate::parallel::map_ordered(&archives, |path| extract_one(path, &dest, flat, password(path).as_deref(), conflict, style, None, None))
            } else {
                archives.iter().map(|path| extract_one(path, &dest, flat, password(path).as_deref(), conflict, style, Some(job_control.clone()), owner)).collect()
            };
            let mut done = 0;
            let mut error = None;
            for result in results {
                match result {
                    Ok(()) => done += 1,
                    Err(e) => error = error.or(Some(e)),
                }
            }
            JobDone::status(match error {
                Some(e) => tf!("{done}개 압축 풀기 완료 · 오류: {e}"; done, e),
                None => tf!("{done}개 압축 풀기 완료"; done),
            })
        });
    }

    /// 압축 안에서 고른 항목을 `dest`에 푼다.
    pub(crate) fn extract_entries(&mut self, dest: PathBuf) {
        let a = self.active;
        let zip = self.panels[a].path().clone();
        let inner = self.panels[a].archive_inner().unwrap_or("").to_string();
        let names = self.panels[a].selected_names();
        let pw = password(&zip);
        self.extract_drag_to(ArchiveDrag { zip, inner, names, pw }, dest);
    }

    /// 압축 안에서 끌던 항목을 `dest`에 푼다 (다른 패널·폴더에 놓았을 때).
    pub(crate) fn extract_drag_to(&mut self, drag: ArchiveDrag, dest: PathBuf) {
        self.extract_archive(drag, dest, None);
    }

    /// 압축 풀기도 일반 복사처럼 겹침 설정을 따른다. `chosen`은 겹침 확인 창에서 고른 것.
    pub(crate) fn extract_archive(&mut self, drag: ArchiveDrag, dest: PathBuf, chosen: Option<fs_ops::Conflict>) {
        if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
            self.status = crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into();
            return;
        }
        if drag.names.is_empty() {
            self.status = crate::lang::tx("파일을 먼저 선택하세요").into();
            return;
        }
        if drag.pw.is_none() && self.ask_archive_password(&drag.zip) {
            return;
        }
        let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
        let overlap = existing_names(&drag.names, &dest);
        // 풀린 파일의 시각은 모두 "지금"이라 "더 새 것만"은 가를 수 없어 묻는다.
        if chosen.is_none() && !overlap.is_empty() && matches!(conflict, fs_ops::Conflict::Ask | fs_ops::Conflict::Newer) {
            self.pending_conflict = Some((Vec::new(), dest, false, overlap));
            self.pending_archive_copy = Some(drag);
            return;
        }
        let style = fs_ops::NameStyle::parse(&self.settings.copy_name);
        // 겹치지 않거나 둘 다 남길 때는 바로 푼다 (겹치면 새 이름이 붙는다).
        let direct = overlap.is_empty() || conflict == fs_ops::Conflict::KeepBoth;
        // Windows 진행 창이 앱 뒤에 숨지 않게 주인 창을 넘긴다.
        let control = ops::Control::new();
        let owner = tray::main_window();
        let job_control = control.clone();
        self.run_job_controlled(crate::lang::tx("압축 푸는 중…"), (!direct).then_some(control), move || {
            let (done, error) = if direct {
                extract_names(&drag, &dest)
            } else {
                match extract_merging(&drag, &dest, conflict, style, Some(job_control), owner) {
                    Ok(done) => (done, None),
                    Err(e) => (0, Some(e)),
                }
            };
            match error {
                None => JobDone::status(format!("{} → {}", tf!("{done}개 압축 풀기 완료"; done), dest.display())),
                Some(e) if done > 0 => JobDone::failed(tf!("{done}개 압축 풀기 완료 · 오류: {e}"; done, e)),
                Some(e) => JobDone::failed(tf!("압축 해제 실패: {e}"; e)),
            }
        });
    }

    /// 암호가 필요한데 아직 모르면 묻고 true.
    fn ask_archive_password(&mut self, zip: &Path) -> bool {
        if password(zip).is_some() || !archive::needs_password(zip) {
            return false;
        }
        self.pending_archive = Some(zip.to_path_buf());
        self.input.clear();
        self.input_mode = InputMode::Password;
        self.status = crate::lang::tx("암호를 넣은 뒤 압축 풀기를 다시 하세요").into();
        true
    }

    /// 압축 안 항목 복사: 임시 폴더에 풀어 그 파일들을 시스템 클립보드에 올린다.
    /// 붙여넣기는 일반 파일과 똑같이 되고, Windows 탐색기에도 붙는다.
    pub(crate) fn copy_from_archive(&mut self) {
        let a = self.active;
        let zip = self.panels[a].path().clone();
        let inner = self.panels[a].archive_inner().unwrap_or("").to_string();
        let names = self.panels[a].selected_names();
        if names.is_empty() {
            self.status = crate::lang::tx("파일을 먼저 선택하세요").into();
            return;
        }
        if self.ask_archive_password(&zip) {
            return;
        }
        let pw = password(&zip);
        let drag = ArchiveDrag { zip, inner, names, pw };
        let started = self.run_job(crate::lang::tx("압축 푸는 중…"), move || {
            let made = drag.extract_temp().and_then(|paths| {
                let count = paths.len();
                clipboard::write(&clipboard::Files { paths, cut: false }).map(|_| count).map_err(|e| e.to_string())
            });
            match made {
                Ok(count) => JobDone::status(tf!("{}개 {} {}", count, crate::lang::tx("복사"), crate::lang::tx("(시스템 클립보드)"))),
                Err(e) => JobDone::failed(tf!("압축 해제 실패: {e}"; e)),
            }
        });
        // 푸는 동안 붙여넣으면 전에 복사한 것이 붙지 않게 비운다.
        if started {
            self.clipboard.clear();
            self.clipboard_cut = false;
            self.pending_cut = None;
            let _ = clipboard::clear();
        }
    }

    pub(crate) fn archive_create(&mut self, sources: Vec<PathBuf>, dest: PathBuf, options: archive::CreateOptions) {
        self.run_job(crate::lang::tx("압축하는 중…"), move || match archive::create_archive(&sources, &dest, &options) {
            Ok(parts) if parts.len() > 1 => JobDone::status(tf!("압축 완료: {} ({}개로 나눔)", parts[0].display(), parts.len())),
            Ok(_) => JobDone::status(tf!("압축 완료: {}", dest.display())),
            Err(e) => JobDone::failed(tf!("압축 실패: {e}"; e)),
        });
    }

    /// 파일 고르기 창을 띄우고, 고른 뒤에 `then`을 부른다.
    pub(crate) fn pick(&mut self, directories: bool, prompt: &'static str, cx: &mut Context<Self>, then: impl FnOnce(&mut App, PathBuf) + 'static) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| {
                        then(this, path);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(crate) fn add_selected_to_zip(&mut self, cx: &mut Context<Self>) {
        let selected = self.panels[self.active].selected_paths();
        if selected.is_empty() {
            self.status = crate::lang::tx("압축 파일에 넣을 파일이나 폴더를 선택하세요").into();
            return;
        }
        // zip 하나를 같이 골랐으면 그 zip이 넣을 곳이다.
        let zips: Vec<PathBuf> = selected.iter().filter(|p| archive::is_zip(p)).cloned().collect();
        if zips.len() == 1 {
            let zip = zips.into_iter().next().unwrap();
            let files: Vec<PathBuf> = selected.into_iter().filter(|p| *p != zip).collect();
            if !files.is_empty() {
                self.add_to_archive(files, zip, String::new(), false);
                return;
            }
            // zip만 골랐으면 넣을 파일을 고른다.
            self.pick(false, crate::lang::tx("이 zip에 넣을 파일 고르기"), cx, move |this, file| {
                this.add_to_archive(vec![file], zip, String::new(), false);
            });
            return;
        }
        self.pick(false, crate::lang::tx("파일을 넣을 zip 고르기"), cx, move |this, zip| {
            this.add_to_archive(selected, zip, String::new(), false);
        });
    }

    /// 파일·폴더를 zip 안 `inner` 폴더에 넣는다. 끌어다 놓기·붙여넣기·반대 패널 복사가 여기로 온다.
    /// `moving`이면 넣은 뒤 원본을 휴지통으로 보낸다 (잘라내기 붙여넣기·반대 패널 이동).
    pub(crate) fn add_to_archive(&mut self, files: Vec<PathBuf>, zip: PathBuf, inner: String, moving: bool) -> bool {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return false;
        }
        if files.is_empty() {
            self.status = crate::lang::tx("넣을 파일이 없습니다").into();
            return false;
        }
        // 압축 파일 자신(이나 그것을 든 폴더)을 그 안에 넣으면 이상한 중첩 파일이 생긴다.
        if files.iter().any(|f| zip.starts_with(f)) {
            self.status = crate::lang::tx("압축 파일이 든 폴더는 그 안으로 옮길 수 없습니다").into();
            return false;
        }
        self.run_job(crate::lang::tx("압축 파일에 넣는 중…"), move || match archive::add_to_zip_at(&zip, &inner, &files) {
            Ok(n) => {
                let mut status = tf!("{n}개를 {}에 넣었습니다", zip.display(); n);
                let mut ok = true;
                if moving {
                    let items: Vec<ops::Item> = files
                        .iter()
                        .filter(|f| *f != &zip)
                        .map(|from| ops::Item { from: fs_ops::native(from), to_dir: PathBuf::new(), name: None })
                        .collect();
                    let report = ops::run(ops::Kind::Trash, &items, true);
                    if report.aborted || report.error.is_some() {
                        ok = false;
                    }
                    if let Some(error) = report.error {
                        status.push_str(&tf!(" · 원본을 휴지통으로 보내지 못했습니다: {error}"; error));
                    }
                }
                if ok { JobDone::status(status) } else { JobDone::failed(status) }
            }
            Err(e) => JobDone::failed(e),
        })
    }

    /// zip 안 항목들을 지운다. 되돌릴 수 없어 화면 쪽에서 먼저 묻고 온다.
    pub(crate) fn delete_from_archive(&mut self, zip: PathBuf, inners: Vec<String>) {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return;
        }
        self.run_job(crate::lang::tx("압축 파일 고치는 중…"), move || match archive::delete_from_zip(&zip, &inners) {
            Ok(n) => JobDone::status(tf!("{}개를 압축 파일에서 삭제했습니다", n)),
            Err(e) => JobDone::status(e),
        });
    }

    pub(crate) fn rename_in_archive(&mut self, zip: PathBuf, inner: String, new_name: String) {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return;
        }
        self.run_job(crate::lang::tx("압축 파일 고치는 중…"), move || match archive::rename_in_zip(&zip, &inner, &new_name) {
            Ok(()) => JobDone::status(tf!("이름 변경: {text}"; text = new_name)),
            Err(e) => JobDone::status(e),
        });
    }

    pub(crate) fn new_folder_in_archive(&mut self, zip: PathBuf, inner: String, name: String) {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return;
        }
        self.run_job(crate::lang::tx("압축 파일 고치는 중…"), move || match archive::new_folder_in_zip(&zip, &inner, &name) {
            Ok(actual) => JobDone::status(tf!("폴더 생성: {}", actual)),
            Err(e) => JobDone::status(e),
        });
    }
}

#[cfg(test)]
mod archive_copy_tests {
    use super::{existing_names, extract_merging, ArchiveDrag};
    use crate::fs_ops;
    use std::path::PathBuf;
    use std::io::Write;

    fn sample(tag: &str) -> (PathBuf, ArchiveDrag) {
        let root = std::env::temp_dir().join(format!("rsad-arccopy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dest/A")).unwrap();
        std::fs::write(root.join("dest/A/keep.txt"), "old").unwrap();
        let zip = root.join("t.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        for name in ["A/new.txt", "B/c.txt"] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
        }
        z.finish().unwrap();
        (root, ArchiveDrag { zip, inner: String::new(), names: vec!["A".into(), "B".into()], pw: None })
    }

    #[test]
    fn only_names_already_in_the_folder_count_as_overlap() {
        let (root, drag) = sample("overlap");
        assert_eq!(existing_names(&drag.names, &root.join("dest")), vec!["A"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn overwrite_merges_into_the_existing_folder() {
        let (root, drag) = sample("merge");
        let dest = root.join("dest");
        extract_merging(&drag, &dest, fs_ops::Conflict::Replace, fs_ops::NameStyle::Number, None, None).unwrap();
        assert!(dest.join("A/new.txt").is_file() && dest.join("A/keep.txt").is_file() && dest.join("B/c.txt").is_file());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 2, "임시 폴더가 남았다");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn skip_leaves_the_existing_folder_alone() {
        let (root, drag) = sample("skip");
        let dest = root.join("dest");
        extract_merging(&drag, &dest, fs_ops::Conflict::Skip, fs_ops::NameStyle::Number, None, None).unwrap();
        assert!(!dest.join("A/new.txt").exists() && dest.join("B/c.txt").is_file());
        let _ = std::fs::remove_dir_all(root);
    }
}
