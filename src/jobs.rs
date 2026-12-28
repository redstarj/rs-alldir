//! 오래 걸리는 파일 작업은 화면 스레드 밖에서 한 번에 하나씩 돌린다.
use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};

/// 작업 중에는 창을 닫거나 끝내지 않는다 (중간에 끊기면 파일이 반만 옮겨진다).
pub static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobOutcome { Success, Failed, Cancelled, Partial }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState { Queued, Waiting, Running, Success, Failed, Cancelled, Partial }

impl JobState {
    pub fn label(self) -> &'static str {
        match self {
            JobState::Queued => "대기 중",
            JobState::Waiting => "결정 필요",
            JobState::Running => "진행 중",
            JobState::Success => "성공",
            JobState::Failed => "실패",
            JobState::Cancelled => "취소",
            JobState::Partial => "일부 완료",
        }
    }
}

/// 다시 시도할 수 있게 남기는 작업 내용. 암호는 넣지 않는다.
#[derive(Clone)]
pub enum JobSpec {
    Transfer { srcs: Vec<PathBuf>, dest: PathBuf, moving: bool, chosen: Option<fs_ops::Conflict> },
    Delete { paths: Vec<PathBuf>, permanent: bool },
    ExtractArchives { dest: PathBuf, flat: bool, archives: Vec<PathBuf>, chosen: Option<fs_ops::Conflict> },
    ExtractArchive { drag: ArchiveDrag, dest: PathBuf, chosen: Option<fs_ops::Conflict> },
    ArchiveCreate { sources: Vec<PathBuf>, dest: PathBuf, options: archive::CreateOptions },
    Undo(undo::UndoEntry),
    Redo(undo::UndoEntry),
    RedoChosen { entry: undo::UndoEntry, chosen: fs_ops::Conflict },
}

impl JobSpec {
    fn sanitized(&self) -> (Option<JobSpec>, Option<&'static str>) {
        match self {
            JobSpec::ArchiveCreate { options, .. } if options.password.as_deref().is_some_and(|p| !p.is_empty()) => {
                (None, Some("암호를 기록에 남기지 않아 다시 시도할 수 없습니다. 압축을 다시 설정하세요"))
            }
            JobSpec::ExtractArchive { drag, dest, .. } => {
                let mut drag = drag.clone();
                drag.pw = None;
                // 다시 시도할 때는 파일 상태가 바뀌었을 수 있어 겹침 결정을 다시 받는다.
                (Some(JobSpec::ExtractArchive { drag, dest: dest.clone(), chosen: None }), None)
            }
            JobSpec::Transfer { srcs, dest, moving, .. } => {
                (Some(JobSpec::Transfer { srcs: srcs.clone(), dest: dest.clone(), moving: *moving, chosen: None }), None)
            }
            JobSpec::ExtractArchives { dest, flat, archives, .. } => {
                (Some(JobSpec::ExtractArchives { dest: dest.clone(), flat: *flat, archives: archives.clone(), chosen: None }), None)
            }
            _ => (Some(self.clone()), None),
        }
    }
}

pub struct QueuedJob {
    pub id: u64,
    pub label: String,
    pub count: usize,
    pub path: PathBuf,
    pub spec: Option<JobSpec>,
    pub work: Option<Box<dyn FnOnce() -> JobDone + Send>>,
    pub control: Option<std::sync::Arc<ops::Control>>,
    pub clear_cut: Option<Vec<PathBuf>>,
    pub clear_basket: Option<Vec<PathBuf>>,
}

#[derive(Clone)]
pub struct JobHistory {
    pub id: u64,
    pub label: String,
    pub count: usize,
    pub path: PathBuf,
    pub state: JobState,
    pub detail: String,
    pub started: Option<u64>,
    pub finished: Option<u64>,
    pub retry: Option<JobSpec>,
    pub retry_reason: Option<&'static str>,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub failures: Vec<String>,
}

pub const JOB_HISTORY_LIMIT: usize = 100;

pub fn trim_history(history: &mut Vec<JobHistory>) {
    if history.len() > JOB_HISTORY_LIMIT {
        history.drain(..history.len() - JOB_HISTORY_LIMIT);
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct JobDone {
    pub status: String,
    pub undo: Option<undo::UndoEntry>,
    pub redo: Option<undo::UndoEntry>,
    pub outcome: JobOutcome,
    /// 전부 성공했는지. 잘라내기 클립보드는 성공한 뒤에만 비운다.
    pub ok: bool,
    /// 앱 안에서 이름 변경·이동한 (원래, 새) 경로. 라벨·태그 기록을 따라 옮긴다.
    pub tag_remap: Vec<(PathBuf, PathBuf)>,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub failures: Vec<String>,
}

impl JobDone {
    pub(crate) fn status(status: impl Into<String>) -> Self {
        JobDone { status: status.into(), undo: None, redo: None, outcome: JobOutcome::Success, ok: true, tag_remap: Vec::new(), succeeded: 0, failed: 0, cancelled: 0, failures: Vec::new() }
    }

    pub(crate) fn failed(status: impl Into<String>) -> Self {
        JobDone { status: status.into(), undo: None, redo: None, outcome: JobOutcome::Failed, ok: false, tag_remap: Vec::new(), succeeded: 0, failed: 0, cancelled: 0, failures: Vec::new() }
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
        ops::Kind::Copy => Some(undo::UndoEntry::Copy(kept.filter_map(|d| Some((d.from.clone(), d.to.clone()?))).collect())),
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
    let has_error = report.error.is_some();
    if let Some(error) = report.error {
        status.push_str(&tf!(" · 오류: {error}"; error));
    }
    let outcome = if ok { JobOutcome::Success } else if report.aborted && count == 0 { JobOutcome::Cancelled } else if count > 0 { JobOutcome::Partial } else { JobOutcome::Failed };
    let mut failures = report.failures.clone();
    if failures.is_empty() && !ok {
        let done_paths: std::collections::HashSet<&PathBuf> = report.done.iter().map(|d| &d.from).collect();
        failures = items.iter().filter(|i| !done_paths.contains(&i.from)).take(500).map(|i| i.from.display().to_string()).collect();
    }
    let remaining = items.len().saturating_sub(count);
    let failed = if has_error { failures.len().min(remaining) } else { 0 };
    let cancelled = remaining.saturating_sub(failed);
    let tag_remap = if matches!(kind, ops::Kind::Move) {
        report.done.iter().filter_map(|d| Some((d.from.clone(), d.to.clone()?))).collect()
    } else {
        Vec::new()
    };
    JobDone { status, undo, redo: None, outcome, ok, tag_remap, succeeded: count, failed, cancelled, failures }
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

fn undo_job(entry: undo::UndoEntry) -> JobDone {
    match entry {
        undo::UndoEntry::Trash(originals) => {
            let report = ops::restore(&originals);
            let done: Vec<PathBuf> = report.done.iter().map(|d| d.from.clone()).collect();
            let mut result = match report.error {
                Some(e) if done.is_empty() => JobDone::failed(tf!("되돌리기: {}개 복원, 실패: {e}", done.len(); e)),
                Some(e) => JobDone { outcome: JobOutcome::Partial, ..JobDone::failed(tf!("되돌리기: {}개 복원, 실패: {e}", done.len(); e)) },
                None => JobDone::status(tf!("되돌리기: {}개 복원", done.len())),
            };
            if !done.is_empty() {
                result.redo = Some(undo::UndoEntry::Trash(done));
            }
            result
        }
        entry => {
            let total = entry.len();
            let mut one = undo::UndoStack::new(1);
            one.push(entry);
            let report = one.undo_with(|p| {
                let item = ops::Item { from: p.to_path_buf(), to_dir: PathBuf::new(), name: None };
                ops::run(ops::Kind::Trash, &[item], true).error.map_or(Ok(()), Err)
            });
            let mut result = match report.failed.first() {
                Some(e) if report.done == 0 => JobDone::failed(tf!("되돌리기: {}개 완료, {}개 실패 · {e}", report.done, report.failed.len(); e)),
                Some(e) => JobDone { outcome: JobOutcome::Partial, ..JobDone::failed(tf!("되돌리기: {}개 완료, {}개 실패 · {e}", report.done, report.failed.len(); e)) },
                None if report.done < total => JobDone { outcome: JobOutcome::Partial, ..JobDone::failed(tf!("되돌리기: {}개 완료", report.done)) },
                None => JobDone::status(tf!("되돌리기: {}개 완료", report.done)),
            };
            if let Some(undo::UndoEntry::Rename(pairs) | undo::UndoEntry::Move(pairs)) = &report.undone {
                result.tag_remap = pairs.iter().map(|(was, now)| (now.clone(), was.clone())).collect();
            }
            result.redo = report.undone.filter(|e| !e.is_empty());
            result
        }
    }
}

/// 다시 실행할 자리에 같은 이름이 있으면 겹침 창에 보여 줄 내용.
fn redo_conflict(entry: &undo::UndoEntry) -> Option<(Vec<PathBuf>, PathBuf, bool, Vec<String>)> {
    let pairs: Vec<(PathBuf, PathBuf)> = match entry {
        undo::UndoEntry::Move(pairs) | undo::UndoEntry::Copy(pairs) => pairs.clone(),
        // 이름 변경은 덮어쓰지 않으므로 겹침 창을 띄우지 않고 이유를 남긴다.
        undo::UndoEntry::Rename(_) | undo::UndoEntry::Trash(_) => return None,
    };
    let conflicts: Vec<(PathBuf, PathBuf)> = pairs.into_iter().filter(|(from, to)| from.symlink_metadata().is_ok() && to.symlink_metadata().is_ok()).collect();
    let first = conflicts.first()?;
    let dest = first.1.parent()?.to_path_buf();
    let moving = matches!(entry, undo::UndoEntry::Move(_) | undo::UndoEntry::Rename(_));
    let names = conflicts.iter().filter_map(|(_, to)| to.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    Some((conflicts.into_iter().map(|(from, _)| from).collect(), dest, moving, names))
}

fn redo_job(entry: undo::UndoEntry, conflict: fs_ops::Conflict, control: Option<std::sync::Arc<ops::Control>>, owner: Option<isize>) -> JobDone {
    match entry {
        undo::UndoEntry::Rename(pairs) => {
            // 이름 변경은 덮어쓰지 않는다. 같은 이름이 생겼으면 이유를 남기고 멈춘다.
            if let Some((_, to)) = pairs.iter().find(|(from, to)| from.symlink_metadata().is_ok() && to.symlink_metadata().is_ok()) {
                return JobDone::failed(tf!("다시 실행할 수 없습니다. 같은 이름이 이미 있습니다: {}", to.display()));
            }
            if let Some((from, _)) = pairs.iter().find(|(from, _)| from.symlink_metadata().is_err()) {
                return JobDone::failed(tf!("다시 실행할 수 없습니다. 원래 파일이 없습니다: {}", from.display()));
            }
            let mut one = undo::UndoStack::new(1);
            // Rename(was, now)를 되돌리는 방향이 곧 다시 실행이다.
            one.push(undo::UndoEntry::Rename(pairs.iter().map(|(was, now)| (now.clone(), was.clone())).collect()));
            let report = one.undo_with(|_| Ok(()));
            let mut result = match report.failed.first() {
                Some(e) => JobDone::failed(tf!("다시 실행 실패: {e}"; e)),
                None => JobDone::status(tf!("다시 실행: {}개 완료", report.done)),
            };
            if report.done > 0 {
                result.tag_remap = pairs.clone();
                result.undo = Some(undo::UndoEntry::Rename(pairs));
            }
            result
        }
        undo::UndoEntry::Trash(originals) => {
            let existing: Vec<PathBuf> = originals.iter().filter(|p| p.symlink_metadata().is_ok()).cloned().collect();
            if existing.is_empty() {
                return JobDone::failed(crate::lang::tx("다시 실행할 수 없습니다. 원래 자리에 파일이 없습니다"));
            }
            let items: Vec<ops::Item> = existing.iter().map(|from| ops::Item { from: fs_ops::native(from), to_dir: PathBuf::new(), name: None }).collect();
            let mut result = run_ops(ops::Kind::Trash, &items, crate::lang::tx("휴지통 이동"), control, owner);
            result.status = tf!("다시 실행: {}", result.status);
            result
        }
        undo::UndoEntry::Move(pairs) => redo_transfer(pairs, true, conflict, control, owner),
        undo::UndoEntry::Copy(pairs) => redo_transfer(pairs, false, conflict, control, owner),
    }
}

fn redo_transfer(pairs: Vec<(PathBuf, PathBuf)>, moving: bool, conflict: fs_ops::Conflict, control: Option<std::sync::Arc<ops::Control>>, owner: Option<isize>) -> JobDone {
    let mut items = Vec::new();
    let mut skipped = 0usize;
    for (from, to) in &pairs {
        if from.symlink_metadata().is_err() {
            skipped += 1;
            continue;
        }
        let Some(parent) = to.parent() else { skipped += 1; continue };
        let Some(name) = to.file_name().map(|n| n.to_string_lossy().into_owned()) else { skipped += 1; continue };
        let target = if to.symlink_metadata().is_ok() {
            match conflict {
                fs_ops::Conflict::Replace => to.clone(),
                fs_ops::Conflict::Skip => { skipped += 1; continue; }
                fs_ops::Conflict::KeepBoth => fs_ops::unique_dest(parent, &name),
                fs_ops::Conflict::Newer => {
                    let newer = matches!((from.metadata().and_then(|m| m.modified()), to.metadata().and_then(|m| m.modified())), (Ok(a), Ok(b)) if a > b);
                    if !newer { skipped += 1; continue; }
                    to.clone()
                }
                // Ask는 실행 전에 창에서 정한다. 여기까지 오면 조용히 덮지 않는다.
                fs_ops::Conflict::Ask => { skipped += 1; continue; }
            }
        } else {
            to.clone()
        };
        items.push(ops::Item {
            from: fs_ops::native(from),
            to_dir: target.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
            name: target.file_name().map(|n| n.to_string_lossy().into_owned()),
        });
    }
    if items.is_empty() {
        return JobDone::failed(crate::lang::tx("다시 실행할 수 없습니다. 원래 파일이 없거나 같은 이름이 이미 있습니다"));
    }
    let kind = if moving { ops::Kind::Move } else { ops::Kind::Copy };
    let verb = if moving { crate::lang::tx("이동") } else { crate::lang::tx("복사") };
    let mut result = run_ops(kind, &items, verb, control, owner);
    result.status = tf!("다시 실행: {}", result.status);
    if skipped > 0 && result.ok {
        result.ok = false;
        result.outcome = JobOutcome::Partial;
        result.status.push_str(&tf!(" · {}개 건너뜀", skipped));
    }
    result
}

impl App {
    pub(crate) fn run_job(&mut self, label: &str, work: impl FnOnce() -> JobDone + Send + 'static) -> bool {
        self.enqueue_job(label.into(), 0, PathBuf::new(), None, Some(Box::new(work)), None)
    }

    pub(crate) fn run_job_meta(&mut self, label: String, count: usize, path: PathBuf, work: impl FnOnce() -> JobDone + Send + 'static) -> bool {
        self.enqueue_job(label, count, path, None, Some(Box::new(work)), None)
    }

    /// 복사·이동·삭제처럼 진행 숫자와 취소를 화면에 보여 줄 작업.
    #[allow(dead_code)]
    pub(crate) fn run_job_controlled(&mut self, label: &str, control: Option<std::sync::Arc<ops::Control>>, work: impl FnOnce() -> JobDone + Send + 'static) -> bool {
        self.enqueue_job(label.into(), 0, PathBuf::new(), None, Some(Box::new(work)), control)
    }

    fn enqueue_spec(&mut self, label: String, count: usize, path: PathBuf, spec: JobSpec) -> bool {
        self.enqueue_job(label, count, path, Some(spec), None, None)
    }

    fn enqueue_job(
        &mut self,
        label: String,
        count: usize,
        path: PathBuf,
        spec: Option<JobSpec>,
        work: Option<Box<dyn FnOnce() -> JobDone + Send>>,
        control: Option<std::sync::Arc<ops::Control>>,
    ) -> bool {
        self.next_job_id += 1;
        let id = self.next_job_id;
        let (retry, retry_reason) = match &spec {
            Some(spec) => spec.sanitized(),
            None => (None, Some("이 작업은 다시 시도할 내용을 남기지 않았습니다")),
        };
        self.job_history.push(JobHistory {
            id,
            label: label.clone(),
            count,
            path: path.clone(),
            state: JobState::Queued,
            detail: String::new(),
            started: None,
            finished: None,
            retry,
            retry_reason,
            succeeded: 0,
            failed: 0,
            cancelled: 0,
            failures: Vec::new(),
        });
        trim_history(&mut self.job_history);
        self.job_queue.push_back(QueuedJob {
            id,
            label: label.clone(),
            count,
            path,
            spec,
            work,
            control,
            clear_cut: self.pending_cut.take(),
            clear_basket: self.pending_basket_clear.take(),
        });
        let waiting = self.job_queue.len() + usize::from(self.current_job.is_some() || self.blocked_job.is_some());
        if waiting > 1 {
            self.status = tf!("대기열에 넣었습니다: {label} · 대기 {n}개"; label, n = waiting - 1);
        }
        self.start_next_job();
        true
    }

    pub(crate) fn record_completed_job(&mut self, label: String, count: usize, path: PathBuf, state: JobState, detail: String) {
        self.next_job_id += 1;
        let now = now_secs();
        self.job_history.push(JobHistory {
            id: self.next_job_id,
            label,
            count,
            path,
            state,
            detail,
            started: Some(now),
            finished: Some(now),
            retry: None,
            retry_reason: Some("이 작업은 다시 시도할 내용을 남기지 않았습니다"),
            succeeded: 0,
            failed: 0,
            cancelled: 0,
            failures: Vec::new(),
        });
        trim_history(&mut self.job_history);
    }

    fn history_mut(&mut self, id: u64) -> Option<&mut JobHistory> {
        self.job_history.iter_mut().find(|h| h.id == id)
    }

    fn finish_history_done(&mut self, id: u64, state: JobState, done: &JobDone) {
        if let Some(h) = self.history_mut(id) {
            h.succeeded = done.succeeded;
            h.failed = done.failed;
            h.cancelled = done.cancelled;
            h.failures = done.failures.clone();
        }
        self.finish_history(id, state, done.status.clone());
    }

    fn finish_history(&mut self, id: u64, state: JobState, detail: String) {
        if let Some(h) = self.history_mut(id) {
            h.state = state;
            if h.succeeded + h.failed + h.cancelled == 0 {
                match state {
                    JobState::Success => h.succeeded = h.count,
                    JobState::Failed => h.failed = h.count,
                    JobState::Cancelled => h.cancelled = h.count,
                    _ => {}
                }
            }
            h.detail = detail;
            h.finished = Some(now_secs());
            if h.started.is_none() {
                h.started = h.finished;
            }
        }
    }

    fn spawn_job(&mut self, job: QueuedJob, control: Option<std::sync::Arc<ops::Control>>, work: impl FnOnce() -> JobDone + Send + 'static) {
        BUSY.store(true, Ordering::SeqCst);
        if let Some(h) = self.history_mut(job.id) {
            h.state = JobState::Running;
            h.started = Some(now_secs());
            h.finished = None;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        self.job_rx = Some(rx);
        self.job_control = control;
        self.job_label = job.label.clone();
        self.job_started = Some(std::time::Instant::now());
        self.status = job.label.clone();
        self.current_job = Some(job);
    }

    fn block_job(&mut self, job: QueuedJob, detail: String) {
        BUSY.store(true, Ordering::SeqCst);
        if let Some(h) = self.history_mut(job.id) {
            h.state = JobState::Waiting;
            h.detail = detail;
            h.started.get_or_insert_with(now_secs);
        }
        self.job_label = job.label.clone();
        self.blocked_job = Some(job);
    }

    fn fail_queued(&mut self, job: QueuedJob, detail: String) {
        self.status = detail.clone();
        self.finish_history(job.id, JobState::Failed, detail);
    }

    /// 대기열 맨 앞 작업을 실행 시점의 파일 상태로 다시 판단해 시작한다.
    pub(crate) fn start_next_job(&mut self) {
        if self.current_job.is_some() || self.blocked_job.is_some() || self.job_rx.is_some() {
            return;
        }
        while let Some(job) = self.job_queue.pop_front() {
            let Some(spec) = job.spec.clone() else {
                let QueuedJob { id, label, count, path, work, control, clear_cut, clear_basket, .. } = job;
                let Some(work) = work else { continue };
                let job = QueuedJob { id, label, count, path, spec: None, work: None, control: control.clone(), clear_cut, clear_basket };
                self.spawn_job(job, control, work);
                return;
            };
            match spec {
                JobSpec::Transfer { srcs, dest, moving, chosen } => {
                    if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
                        self.fail_queued(job, crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into());
                        continue;
                    }
                    let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
                    if conflict == fs_ops::Conflict::Ask {
                        let names = fs_ops::conflict_names(&srcs, &dest);
                        if !names.is_empty() {
                            self.dialog_focus = 2;
                            self.pending_conflict = Some((srcs, dest, moving, names));
                            self.status = crate::lang::tx("같은 이름이 있어 결정을 기다립니다").into();
                            self.block_job(job, self.status.clone());
                            return;
                        }
                    }
                    let items = match fs_ops::plan_transfer(&srcs, &dest, conflict, moving, fs_ops::NameStyle::parse(&self.settings.copy_name)) {
                        Ok(items) => items,
                        Err(e) => { self.fail_queued(job, e); continue; }
                    };
                    if items.is_empty() {
                        self.fail_queued(job, crate::lang::tx("복사하거나 옮길 것이 없습니다").into());
                        continue;
                    }
                    let (kind, verb) = if moving { (ops::Kind::Move, crate::lang::tx("이동")) } else { (ops::Kind::Copy, crate::lang::tx("복사")) };
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, Some(control), move || run_ops(kind, &items, verb, Some(job_control), owner));
                    return;
                }
                JobSpec::Delete { paths, permanent } => {
                    let items: Vec<ops::Item> = paths.into_iter().map(|from| ops::Item { from: fs_ops::native(&from), to_dir: PathBuf::new(), name: None }).collect();
                    if items.is_empty() {
                        self.fail_queued(job, crate::lang::tx("삭제할 것이 없습니다").into());
                        continue;
                    }
                    let (kind, verb) = if permanent { (ops::Kind::Delete, crate::lang::tx("영구 삭제")) } else { (ops::Kind::Trash, crate::lang::tx("휴지통 이동")) };
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, Some(control), move || run_ops(kind, &items, verb, Some(job_control), owner));
                    return;
                }
                JobSpec::ExtractArchives { dest, flat, archives, chosen } => {
                    if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
                        self.fail_queued(job, crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into());
                        continue;
                    }
                    if let Some(locked) = archives.iter().find(|p| password(p).is_none() && archive::needs_password(p)) {
                        self.pending_archive = Some(locked.clone());
                        self.input.clear();
                        self.input_mode = InputMode::Password;
                        self.status = crate::lang::tx("암호를 넣으면 대기 중인 압축 풀기가 이어집니다").into();
                        self.block_job(job, self.status.clone());
                        return;
                    }
                    let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
                    if flat && chosen.is_none() && matches!(conflict, fs_ops::Conflict::Ask | fs_ops::Conflict::Newer) {
                        match flat_extract_overlap(&archives, &dest) {
                            Ok(overlap) if !overlap.is_empty() => {
                                self.dialog_focus = 2;
                            self.pending_conflict = Some((Vec::new(), dest.clone(), false, overlap));
                                self.pending_flat_extract = Some(archives.clone());
                                self.status = crate::lang::tx("같은 이름이 있어 결정을 기다립니다").into();
                                self.block_job(job, self.status.clone());
                                return;
                            }
                            Ok(_) => {}
                            Err(e) => { self.fail_queued(job, e); continue; }
                        }
                    }
                    let style = fs_ops::NameStyle::parse(&self.settings.copy_name);
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, flat.then_some(control), move || {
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
                        match error {
                            Some(e) if done > 0 => JobDone { outcome: JobOutcome::Partial, ..JobDone::failed(tf!("{done}개 압축 풀기 완료 · 오류: {e}"; done, e)) },
                            Some(e) => JobDone::failed(tf!("압축 해제 실패: {e}"; e)),
                            None => JobDone::status(tf!("{done}개 압축 풀기 완료"; done)),
                        }
                    });
                    return;
                }
                JobSpec::ExtractArchive { drag, dest, chosen } => {
                    if crate::network::is_server_path(&dest) || crate::mypc::is(&dest) {
                        self.fail_queued(job, crate::lang::tx("공유 폴더 목록에서는 이 작업을 할 수 없습니다").into());
                        continue;
                    }
                    if drag.pw.is_none() && password(&drag.zip).is_none() && archive::needs_password(&drag.zip) {
                        self.pending_archive = Some(drag.zip.clone());
                        self.input.clear();
                        self.input_mode = InputMode::Password;
                        self.status = crate::lang::tx("암호를 넣으면 대기 중인 압축 풀기가 이어집니다").into();
                        self.block_job(job, self.status.clone());
                        return;
                    }
                    let conflict = chosen.unwrap_or_else(|| fs_ops::Conflict::parse(&self.settings.conflict));
                    let overlap = existing_names(&drag.names, &dest);
                    if chosen.is_none() && !overlap.is_empty() && matches!(conflict, fs_ops::Conflict::Ask | fs_ops::Conflict::Newer) {
                        self.dialog_focus = 2;
                            self.pending_conflict = Some((Vec::new(), dest.clone(), false, overlap));
                        self.pending_archive_copy = Some(drag.clone());
                        self.status = crate::lang::tx("같은 이름이 있어 결정을 기다립니다").into();
                        self.block_job(job, self.status.clone());
                        return;
                    }
                    let style = fs_ops::NameStyle::parse(&self.settings.copy_name);
                    let direct = overlap.is_empty() || conflict == fs_ops::Conflict::KeepBoth;
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, (!direct).then_some(control), move || {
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
                            Some(e) if done > 0 => JobDone { outcome: JobOutcome::Partial, ..JobDone::failed(tf!("{done}개 압축 풀기 완료 · 오류: {e}"; done, e)) },
                            Some(e) => JobDone::failed(tf!("압축 해제 실패: {e}"; e)),
                        }
                    });
                    return;
                }
                JobSpec::ArchiveCreate { sources, dest, options } => {
                    self.spawn_job(job, None, move || match archive::create_archive(&sources, &dest, &options) {
                        Ok(parts) if parts.len() > 1 => JobDone::status(tf!("압축 완료: {} ({}개로 나눔)", parts[0].display(), parts.len())),
                        Ok(_) => JobDone::status(tf!("압축 완료: {}", dest.display())),
                        Err(e) => JobDone::failed(tf!("압축 실패: {e}"; e)),
                    });
                    return;
                }
                JobSpec::Undo(entry) => {
                    self.spawn_job(job, None, move || undo_job(entry));
                    return;
                }
                JobSpec::RedoChosen { entry, chosen } => {
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, Some(control), move || redo_job(entry, chosen, Some(job_control), owner));
                    return;
                }
                JobSpec::Redo(entry) => {
                    let conflict = fs_ops::Conflict::parse(&self.settings.conflict);
                    if conflict == fs_ops::Conflict::Ask {
                        if let Some((srcs, dest, moving, names)) = redo_conflict(&entry) {
                            self.dialog_focus = 2;
                            self.pending_conflict = Some((srcs, dest, moving, names));
                            self.status = crate::lang::tx("다시 실행할 자리에 같은 이름이 있어 결정을 기다립니다").into();
                            self.block_job(job, self.status.clone());
                            return;
                        }
                    }
                    let control = ops::Control::new();
                    let owner = tray::main_window();
                    let job_control = control.clone();
                    self.spawn_job(job, Some(control), move || redo_job(entry, conflict, Some(job_control), owner));
                    return;
                }
            }
        }
        BUSY.store(false, Ordering::SeqCst);
        self.job_label.clear();
    }

    /// 겹침·암호 결정이 끝나면 막혀 있던 맨 앞 작업을 다시 판단한다.
    pub(crate) fn resume_blocked_job(&mut self, chosen: Option<fs_ops::Conflict>) {
        let Some(mut job) = self.blocked_job.take() else { return };
        if let Some(spec) = &mut job.spec {
            match spec {
                JobSpec::Transfer { chosen: c, .. }
                | JobSpec::ExtractArchives { chosen: c, .. }
                | JobSpec::ExtractArchive { chosen: c, .. } => *c = chosen,
                JobSpec::Redo(_) => {
                    // 다시 실행은 선택값을 작업 내용에 넣어 실행 시점에 적용한다.
                    if let Some(choice) = chosen {
                        let entry = match std::mem::replace(spec, JobSpec::Delete { paths: Vec::new(), permanent: false }) {
                            JobSpec::Redo(entry) => entry,
                            _ => unreachable!(),
                        };
                        *spec = JobSpec::RedoChosen { entry, chosen: choice };
                    }
                }
                _ => {}
            }
        }
        self.job_queue.push_front(job);
        BUSY.store(false, Ordering::SeqCst);
        self.start_next_job();
    }

    pub(crate) fn cancel_blocked_job(&mut self) {
        if let Some(job) = self.blocked_job.take() {
            self.finish_history(job.id, JobState::Cancelled, crate::lang::tx("사용자가 취소했습니다").into());
        }
        BUSY.store(false, Ordering::SeqCst);
        self.start_next_job();
    }

    pub(crate) fn cancel_queued_job(&mut self, id: u64) {
        if let Some(pos) = self.job_queue.iter().position(|j| j.id == id) {
            let job = self.job_queue.remove(pos).unwrap();
            self.finish_history(job.id, JobState::Cancelled, crate::lang::tx("대기 중에 취소했습니다").into());
            self.status = crate::lang::tx("대기 작업을 취소했습니다").into();
        }
    }

    pub(crate) fn retry_job(&mut self, id: u64) {
        let Some(history) = self.job_history.iter().find(|h| h.id == id).cloned() else { return };
        match history.retry {
            Some(spec) => {
                self.enqueue_spec(history.label, history.count, history.path, spec);
            }
            None => {
                self.status = crate::lang::tx(history.retry_reason.unwrap_or("다시 시도할 수 없습니다")).into();
            }
        }
    }

    /// 상태 줄 취소 버튼. 다음 항목부터 멈추고, 이미 끝난 것은 그대로 둔다.
    pub(crate) fn cancel_job(&mut self) {
        if let Some(control) = &self.job_control {
            control.request_cancel();
            self.status = crate::lang::tx("취소 요청됨 · 멈추는 중…").into();
        } else if self.current_job.is_some() {
            self.status = crate::lang::tx("이 작업은 중간 취소가 안 됩니다. 끝난 뒤 기록에서 확인할 수 있습니다").into();
        }
    }

    /// 도는 작업의 진행 글. 숫자가 없으면 지난 시간만이라도 보여 준다.
    fn job_progress_text(&self) -> Option<String> {
        let started = self.job_started?;
        let elapsed = crate::format::fmt_elapsed(started.elapsed().as_secs());
        let queued = self.job_queue.len();
        let tail = if queued > 0 { tf!(" · 대기 {queued}개"; queued) } else { String::new() };
        let Some(control) = &self.job_control else {
            return Some(format!("{} · {elapsed}{tail}", self.job_label));
        };
        if control.cancel_requested() {
            return Some(format!("{} · {elapsed}{tail}", crate::lang::tx("취소 요청됨 · 멈추는 중…")));
        }
        let (done, total, items) = control.progress();
        Some(match control.percent() {
            Some(percent) => format!(
                "{} · {} / {} ({percent}%) · {elapsed}{tail}",
                self.job_label,
                crate::format::fmt_count(done.min(total)),
                crate::format::fmt_count(total)
            ),
            None if items > 0 => format!("{} · {} · {elapsed}{tail}", self.job_label, tf!("{}개 처리", crate::format::fmt_count(items))),
            None => format!("{} · {elapsed}{tail}", self.job_label),
        })
    }

    pub(crate) fn poll_job(&mut self) -> bool {
        let Some(rx) = &self.job_rx else {
            if self.current_job.is_none() && self.blocked_job.is_none() && !self.job_queue.is_empty() {
                self.start_next_job();
                return true;
            }
            return false;
        };
        match rx.try_recv() {
            Ok(done) => {
                self.status = done.status.clone();
                let job = self.current_job.take();
                if let Some(job) = &job {
                    let state = match done.outcome {
                        JobOutcome::Success => JobState::Success,
                        JobOutcome::Failed => JobState::Failed,
                        JobOutcome::Cancelled => JobState::Cancelled,
                        JobOutcome::Partial => JobState::Partial,
                    };
                    self.finish_history_done(job.id, state, &done);
                    if done.ok {
                        if let Some(paths) = &job.clear_basket {
                            self.settings.basket.retain(|item| !paths.contains(&item.path));
                            self.save_settings();
                        }
                        if let Some(paths) = &job.clear_cut {
                            if self.clipboard == *paths {
                                self.clipboard.clear();
                                self.clipboard_cut = false;
                            }
                            if matches!(clipboard::read(), Ok(Some(files)) if files.cut && files.paths == *paths) {
                                let _ = clipboard::clear();
                            }
                        }
                    }
                }
                if !done.tag_remap.is_empty()
                    && crate::classify::remap(&mut self.settings.tag_records, &done.tag_remap) > 0
                {
                    self.save_settings();
                }
                if let Some(entry) = done.undo {
                    // 다시 실행으로 생긴 되돌리기 기록은 남은 다시 실행 갈래를 지우지 않는다.
                    if matches!(job.as_ref().and_then(|j| j.spec.as_ref()), Some(JobSpec::Redo(_)) | Some(JobSpec::RedoChosen { .. })) {
                        self.undo.push_preserving_redo(entry);
                    } else {
                        self.undo.push(entry);
                    }
                }
                if let Some(entry) = done.redo {
                    self.undo.push_redo(entry);
                }
            }
            Err(TryRecvError::Empty) => {
                if let Some(text) = self.job_progress_text() {
                    if text != self.status {
                        self.status = text;
                        return true;
                    }
                }
                return false;
            }
            Err(TryRecvError::Disconnected) => {
                self.status = crate::lang::tx("작업이 중단되었습니다").into();
                if let Some(job) = self.current_job.take() {
                    self.finish_history(job.id, JobState::Failed, self.status.clone());
                }
            }
        }
        self.job_rx = None;
        self.job_control = None;
        self.job_label.clear();
        self.job_started = None;
        BUSY.store(false, Ordering::SeqCst);
        self.refresh_all();
        self.start_next_job();
        true
    }

    pub(crate) fn transfer(&mut self, srcs: Vec<PathBuf>, dest: PathBuf, moving: bool) -> bool {
        self.transfer_with(srcs, dest, moving, None)
    }

    pub(crate) fn transfer_with(&mut self, srcs: Vec<PathBuf>, dest: PathBuf, moving: bool, chosen: Option<fs_ops::Conflict>) -> bool {
        if srcs.is_empty() {
            self.pending_cut = None;
            self.pending_basket_clear = None;
            self.status = crate::lang::tx("복사하거나 옮길 것이 없습니다").into();
            return false;
        }
        let verb = if moving { crate::lang::tx("이동") } else { crate::lang::tx("복사") };
        let count = srcs.len();
        let path = srcs.first().cloned().unwrap_or_default();
        self.enqueue_spec(tf!("{verb}하는 중…"; verb), count, path, JobSpec::Transfer { srcs, dest, moving, chosen })
    }

    pub(crate) fn delete(&mut self, paths: Vec<PathBuf>, permanent: bool) {
        if paths.is_empty() {
            self.pending_basket_clear = None;
            return;
        }
        let verb = if permanent { crate::lang::tx("영구 삭제") } else { crate::lang::tx("휴지통 이동") };
        let count = paths.len();
        let path = paths.first().cloned().unwrap_or_default();
        self.enqueue_spec(tf!("{verb} 중…"; verb), count, path, JobSpec::Delete { paths, permanent });
    }

    pub(crate) fn undo_last(&mut self) {
        let Some(entry) = self.undo.pop() else {
            self.status = crate::lang::tx("되돌릴 것이 없습니다").into();
            return;
        };
        let count = entry.len();
        self.enqueue_spec(crate::lang::tx("되돌리는 중…").into(), count, PathBuf::new(), JobSpec::Undo(entry));
    }

    pub(crate) fn redo_last(&mut self) {
        let Some(entry) = self.undo.pop_redo() else {
            self.status = crate::lang::tx("다시 실행할 것이 없습니다").into();
            return;
        };
        let count = entry.len();
        self.enqueue_spec(crate::lang::tx("다시 실행하는 중…").into(), count, PathBuf::new(), JobSpec::Redo(entry));
    }

    /// 고른 압축 파일들을 푼다. `flat`이면 폴더 없이 바로, 아니면 압축 파일 이름 폴더에.
    pub(crate) fn extract_selected(&mut self, dest: PathBuf, flat: bool) {
        let a = self.active;
        let archives: Vec<PathBuf> = self.panels[a].selected_paths().into_iter().filter(|p| p.is_file() && archive::is_archive(p)).collect();
        self.extract_archives(dest, flat, archives, None);
    }

    pub(crate) fn extract_archives(&mut self, dest: PathBuf, flat: bool, archives: Vec<PathBuf>, chosen: Option<fs_ops::Conflict>) {
        if archives.is_empty() {
            self.status = crate::lang::tx("압축 파일을 선택하세요").into();
            return;
        }
        let count = archives.len();
        let path = archives.first().cloned().unwrap_or_default();
        self.enqueue_spec(crate::lang::tx("압축 푸는 중…").into(), count, path, JobSpec::ExtractArchives { dest, flat, archives, chosen });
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

    pub(crate) fn extract_archive(&mut self, drag: ArchiveDrag, dest: PathBuf, chosen: Option<fs_ops::Conflict>) {
        if drag.names.is_empty() {
            self.status = crate::lang::tx("파일을 먼저 선택하세요").into();
            return;
        }
        let count = drag.names.len();
        let path = drag.zip.clone();
        self.enqueue_spec(crate::lang::tx("압축 푸는 중…").into(), count, path, JobSpec::ExtractArchive { drag, dest, chosen });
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
        let count = names.len();
        let pw = password(&zip);
        let drag = ArchiveDrag { zip: zip.clone(), inner, names, pw };
        let started = self.run_job_meta(crate::lang::tx("압축 푸는 중…").into(), count, zip, move || {
            let made = drag.extract_temp().and_then(|paths| {
                let count = paths.len();
                clipboard::write(&clipboard::Files { paths, cut: false }).map(|_| count).map_err(|e| e.to_string())
            });
            match made {
                Ok(count) => JobDone::status(tf!("{}개 {} {}", count, crate::lang::tx("복사"), crate::lang::tx("(시스템 클립보드)"))),
                Err(e) => JobDone::failed(tf!("압축 해제 실패: {e}"; e)),
            }
        });
        if started {
            self.clipboard.clear();
            self.clipboard_cut = false;
            self.pending_cut = None;
            let _ = clipboard::clear();
        }
    }

    pub(crate) fn archive_create(&mut self, sources: Vec<PathBuf>, dest: PathBuf, options: archive::CreateOptions) {
        let count = sources.len();
        let path = sources.first().cloned().unwrap_or_default();
        self.enqueue_spec(crate::lang::tx("압축하는 중…").into(), count, path, JobSpec::ArchiveCreate { sources, dest, options });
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
        self.run_job_meta(crate::lang::tx("압축 파일에 넣는 중…").into(), files.len(), zip.clone(), move || match archive::add_to_zip_at(&zip, &inner, &files) {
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
        self.run_job_meta(crate::lang::tx("압축 파일 고치는 중…").into(), inners.len(), zip.clone(), move || match archive::delete_from_zip(&zip, &inners) {
            Ok(n) => JobDone::status(tf!("{}개를 압축 파일에서 삭제했습니다", n)),
            Err(e) => JobDone::failed(e),
        });
    }

    pub(crate) fn rename_in_archive(&mut self, zip: PathBuf, inner: String, new_name: String) {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return;
        }
        self.run_job_meta(crate::lang::tx("압축 파일 고치는 중…").into(), 1, zip.clone(), move || match archive::rename_in_zip(&zip, &inner, &new_name) {
            Ok(()) => JobDone::status(tf!("이름 변경: {text}"; text = new_name)),
            Err(e) => JobDone::failed(e),
        });
    }

    pub(crate) fn new_folder_in_archive(&mut self, zip: PathBuf, inner: String, name: String) {
        if let Some(why) = archive::edit_blocked(&zip) {
            self.status = why;
            return;
        }
        self.run_job_meta(crate::lang::tx("압축 파일 고치는 중…").into(), 1, zip.clone(), move || match archive::new_folder_in_zip(&zip, &inner, &name) {
            Ok(actual) => JobDone::status(tf!("폴더 생성: {}", actual)),
            Err(e) => JobDone::failed(e),
        });
    }
}

#[cfg(test)]
mod archive_copy_tests {
    use super::{existing_names, extract_merging, redo_conflict, redo_transfer, trim_history, ArchiveDrag, JobHistory, JobSpec, JobState, JOB_HISTORY_LIMIT};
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
    fn history_is_capped_and_password_jobs_are_not_retryable() {
        let mut history: Vec<JobHistory> = (0..JOB_HISTORY_LIMIT + 5).map(|i| JobHistory {
            id: i as u64, label: "x".into(), count: 1, path: PathBuf::new(), state: JobState::Success,
            detail: String::new(), started: None, finished: None, retry: None, retry_reason: None,
            succeeded: 0, failed: 0, cancelled: 0, failures: Vec::new(),
        }).collect();
        trim_history(&mut history);
        assert_eq!(history.len(), JOB_HISTORY_LIMIT);
        assert_eq!(history.first().unwrap().id, 5);
        let spec = JobSpec::ArchiveCreate {
            sources: vec![PathBuf::from("a.txt")], dest: PathBuf::from("a.zip"),
            options: crate::archive::CreateOptions { password: Some("secret".into()), ..Default::default() },
        };
        let (retry, reason) = spec.sanitized();
        assert!(retry.is_none() && reason.is_some());
    }

    #[test]
    fn redo_ask_never_overwrites_an_existing_name() {
        let root = std::env::temp_dir().join(format!("rsad-redo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let from = root.join("from.txt");
        let to = root.join("to.txt");
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        let entry = crate::undo::UndoEntry::Copy(vec![(from.clone(), to.clone())]);
        assert!(redo_conflict(&entry).is_some());
        let done = redo_transfer(vec![(from, to.clone())], false, crate::fs_ops::Conflict::Ask, None, None);
        assert!(!done.ok);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "old");
        let _ = std::fs::remove_dir_all(root);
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
