//! 파일 복사·이동·삭제를 뒤에서 돌리고, 끝나면 화면에 반영하고, 되돌리기를 기억한다.
//! 진행창은 Windows가 띄운다 (`ops`).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::lang::tr;
use crate::ops::{self, Item, Kind, Report};
use crate::*;

/// 되돌리기를 몇 번까지 기억할지.
const UNDO_LIMIT: usize = 20;

/// 되돌릴 수 있는 일.
pub(crate) enum Undo {
    /// (원래 이름, 바꾼 이름)
    Rename(Vec<(PathBuf, PathBuf)>),
    /// 복사로 새로 생긴 것.
    Copy(Vec<PathBuf>),
    /// (원래 자리, 옮긴 자리)
    Move(Vec<(PathBuf, PathBuf)>),
    /// 휴지통에 보낸 것의 원래 자리.
    Trash(Vec<PathBuf>),
}

/// 이 작업을 시킨 쪽. 끝난 뒤의 안내와 뒤처리가 다르다.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Purpose {
    Copy,
    Move,
    PasteCopy,
    PasteCut,
    Drag { panel: usize, copy: bool },
    Import,
    Delete,
    Undo,
}

/// 아직 끝나지 않은 작업.
pub(crate) struct Pending {
    purpose: Purpose,
    kind: Kind,
    items: Vec<Item>,
    dest: PathBuf,
    /// 작업을 맡기기 전에 끝난 것(압축 파일에서 꺼낸 것)의 수.
    extracted: usize,
    /// 작업을 맡기기 전에 생긴 오류.
    errors: Vec<String>,
}

pub(crate) struct FileJob {
    pending: Pending,
    rx: Receiver<Report>,
}

impl App {
    /// `srcs`를 `dest`로 복사하거나 옮긴다.
    pub(crate) fn transfer(&mut self, purpose: Purpose, kind: Kind, srcs: &[PathBuf], dest: &Path) {
        // 이름 충돌은 자체 화면에서 먼저 묻는다 (Windows 기본 창보다 자체 기능 우선).
        if !cfg!(test) && self.conflict_resolved.is_empty() {
            let conflicts: Vec<(PathBuf, ConflictChoice)> = srcs.iter()
                .filter(|src| src.parent() != Some(dest))
                .filter(|src| src.file_name().map(|n| dest.join(n).exists()).unwrap_or(false))
                .map(|src| (src.clone(), match self.conflict_default { 1 => ConflictChoice::Replace, 2 => ConflictChoice::Skip, 3 => ConflictChoice::Numbered, _ => ConflictChoice::KeepBoth })).collect();
            if !conflicts.is_empty() {
                self.conflict_job = Some(ConflictJob { purpose, kind, srcs: srcs.to_vec(), dest: dest.to_path_buf(), items: conflicts });
                return;
            }
        }
        if self.file_jobs.iter().any(|j| j.pending.items.iter().any(|i| srcs.contains(&i.from))) {
            self.fileop_msg = Some(tr("같은 파일의 작업이 아직 진행 중입니다.", "These files are still being processed.").to_string());
            return;
        }
        let mut pending = Pending { purpose, kind, items: Vec::new(), dest: dest.to_path_buf(), extracted: 0, errors: Vec::new() };
        for src in srcs {
            let same_folder = src.parent() == Some(dest);
            if kind == Kind::Move && same_folder {
                if !matches!(purpose, Purpose::Drag { .. }) {
                    pending.errors.push(tf!("같은 폴더: {}", "Same folder: {}", src.display()));
                }
                continue;
            }
            // 압축 파일에서 꺼내는 것은 Windows 작업이 아니라 직접 한다.
            if kind == Kind::Copy && archive::split(src).is_some() {
                match copy_to(src, dest) {
                    Ok(made) => {
                        pending.extracted += 1;
                        self.update_index_add(&made);
                    }
                    Err(e) => pending.errors.push(e),
                }
                continue;
            }
            if let Err(e) = fileops::check_transfer(src, dest, kind == Kind::Move) {
                pending.errors.push(e);
                continue;
            }
            // 같은 폴더에 복사할 때만 번호를 붙인 새 이름을 정한다. 그 밖에 겹치면 Windows가 묻는다.
            // 시험에서는 물을 수 없으므로 언제나 번호를 붙인다.
            if let Some(resolved) = self.conflict_resolved.remove(src) {
                match resolved {
                    None => continue,
                    Some(name) => { pending.items.push(Item { from: src.clone(), to_dir: dest.to_path_buf(), name }); continue; }
                }
            }
            let name = src.file_name().and_then(|n| n.to_str()).filter(|_| cfg!(test) || same_folder);
            let name = name.and_then(|n| fileops::resolve_conflict(dest, n).file_name().map(|n| n.to_string_lossy().into_owned()));
            pending.items.push(Item { from: src.clone(), to_dir: dest.to_path_buf(), name });
        }
        self.start_job(pending);
    }

    /// 삭제 확인 창의 대상을 지운다. 실패한 것만 확인 창에 남긴다.
    pub(crate) fn delete_confirmed(&mut self, permanent: bool) {
        let kind = if permanent { Kind::Delete } else { Kind::Trash };
        let mut pending = Pending { purpose: Purpose::Delete, kind, items: Vec::new(), dest: PathBuf::new(), extracted: 0, errors: Vec::new() };
        for target in std::mem::take(&mut self.confirm_delete) {
            match fileops::check_delete(&target) {
                Ok(()) => pending.items.push(Item { from: target, to_dir: PathBuf::new(), name: None }),
                Err(e) => pending.errors.push(e),
            }
        }
        self.start_job(pending);
    }

    fn start_job(&mut self, pending: Pending) {
        if pending.items.is_empty() {
            self.finish_job(pending, Report::default());
        } else if cfg!(test) {
            let report = ops::run(pending.kind, &pending.items, false);
            self.finish_job(pending, report);
        } else {
            let (tx, rx) = std::sync::mpsc::channel();
            let (kind, items) = (pending.kind, pending.items.clone());
            std::thread::spawn(move || {
                let _ = tx.send(ops::run(kind, &items, true));
            });
            self.show_running();
            self.file_jobs.push(FileJob { pending, rx });
        }
    }

    fn show_running(&mut self) {
        self.fileop_msg = Some(tr("파일 작업 중입니다. 진행 상황은 Windows 진행창에 나옵니다.", "Working on files. Progress is shown in the Windows progress window.").to_string());
    }

    /// 끝난 작업을 화면에 반영한다.
    pub(crate) fn poll_transfers(&mut self) {
        let mut i = 0;
        while i < self.file_jobs.len() {
            let report = match self.file_jobs[i].rx.try_recv() {
                Ok(report) => report,
                Err(TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
                Err(TryRecvError::Disconnected) => Report { error: Some(tr("파일 작업이 중단됐습니다.", "The file operation stopped unexpectedly.").to_string()), ..Default::default() },
            };
            let job = self.file_jobs.remove(i);
            self.finish_job(job.pending, report);
        }
    }

    fn finish_job(&mut self, pending: Pending, report: Report) {
        let Pending { purpose, kind, items, dest, extracted, mut errors } = pending;
        errors.extend(report.error);
        let done = report.done;
        let ok = extracted + done.len();
        // 이름이 서로 겹칠 수 있으므로 먼저 모두 빼고 다시 넣는다.
        if kind != Kind::Copy {
            for d in &done {
                self.update_index_remove(&d.from);
            }
        }
        for made in done.iter().filter_map(|d| d.to.as_ref()) {
            self.update_index_add(made);
        }
        if purpose != Purpose::Undo {
            let fresh = done.iter().filter(|d| !d.replaced);
            let undo = match kind {
                Kind::Copy => Some(Undo::Copy(fresh.filter_map(|d| d.to.clone()).collect())),
                Kind::Move => Some(Undo::Move(fresh.filter_map(|d| d.to.clone().map(|to| (d.from.clone(), to))).collect())),
                Kind::Trash => Some(Undo::Trash(fresh.map(|d| d.from.clone()).collect())),
                Kind::Delete => None,
            };
            if let Some(undo) = undo {
                self.push_undo(undo);
            }
        }
        let gone: Vec<PathBuf> = if kind == Kind::Copy { Vec::new() } else { done.iter().map(|d| d.from.clone()).collect() };
        let selected_was = self.selected.clone();
        let mut message = job_message(purpose, ok, &errors, &dest);
        if report.aborted {
            message = tf!("중단했습니다: {ok}개 처리됨", "Stopped: {ok} item(s) processed"; ok);
        }
        self.fileop_msg = Some(message);
        self.clear_selection_paths(&gone);
        self.refresh_all_panels();
        match purpose {
            Purpose::Delete => {
                if !report.aborted {
                    self.confirm_delete = items.into_iter().map(|i| i.from).filter(|p| !gone.contains(p)).collect();
                }
            }
            Purpose::PasteCut if errors.is_empty() && !report.aborted && ok > 0 => {
                // 옮긴 파일은 더 붙여넣을 수 없다. 탐색기처럼 클립보드를 비운다 (그사이 바뀌지 않았으면).
                if self.clipboard.as_ref().is_some_and(|c| c.srcs.iter().any(|s| gone.contains(s))) {
                    self.clipboard = None;
                    let _ = clipboard::write(None, "");
                    self.clip_seq = clipboard::sequence();
                }
            }
            _ => {}
        }
        // 하나만 옮겼으면 옮긴 자리를 고른다.
        if let (Purpose::Move | Purpose::PasteCut, [only]) = (purpose, done.as_slice()) {
            let follow = purpose == Purpose::Move || selected_was.as_ref() == Some(&only.from);
            if let Some(to) = only.to.clone().filter(|_| follow) {
                self.select_file(to);
            }
        }
    }

    pub(crate) fn push_undo(&mut self, undo: Undo) {
        let empty = match &undo {
            Undo::Rename(v) | Undo::Move(v) => v.is_empty(),
            Undo::Copy(v) | Undo::Trash(v) => v.is_empty(),
        };
        if empty {
            return;
        }
        self.undo_stack.push(undo);
        if self.undo_stack.len() > UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
    }

    /// 가장 최근의 이름 변경·복사·이동·삭제를 되돌린다.
    pub(crate) fn undo(&mut self) {
        let Some(undo) = self.undo_stack.pop() else {
            self.fileop_msg = Some(tr("되돌릴 작업이 없습니다.", "Nothing to undo.").to_string());
            return;
        };
        let pending = |kind, items| Pending { purpose: Purpose::Undo, kind, items, dest: PathBuf::new(), extracted: 0, errors: Vec::new() };
        match undo {
            Undo::Rename(pairs) => self.undo_rename(pairs),
            Undo::Copy(made) => {
                // 복사본은 휴지통으로 보낸다 (시험에서는 휴지통을 쓰지 않는다).
                let kind = if cfg!(test) { Kind::Delete } else { Kind::Trash };
                let items = made.into_iter().filter(|p| p.symlink_metadata().is_ok()).map(|from| Item { from, to_dir: PathBuf::new(), name: None }).collect();
                self.start_job(pending(kind, items));
            }
            Undo::Move(pairs) => {
                let items = pairs
                    .into_iter()
                    .filter_map(|(was, now)| {
                        let name = was.file_name()?.to_string_lossy().into_owned();
                        Some(Item { from: now, to_dir: was.parent()?.to_path_buf(), name: Some(name).filter(|_| !was.exists()) })
                    })
                    .collect();
                self.start_job(pending(Kind::Move, items));
            }
            Undo::Trash(originals) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let items = originals.iter().map(|p| Item { from: p.clone(), to_dir: PathBuf::new(), name: None }).collect();
                std::thread::spawn(move || {
                    let _ = tx.send(ops::restore(&originals));
                });
                self.show_running();
                // 되살린 것은 `Done::to`로 돌아와 색인에 다시 들어간다.
                self.file_jobs.push(FileJob { pending: pending(Kind::Copy, items), rx });
            }
        }
    }
}

fn job_message(purpose: Purpose, ok: usize, errors: &[String], dest: &Path) -> String {
    let failed = errors.len();
    let first = errors.first().map(String::as_str).unwrap_or_default();
    match purpose {
        Purpose::Copy if failed == 0 => tf!("복사 완료: {}개 → {}", "Copied {} item(s) → {}", ok, dest.display()),
        Purpose::Copy => tf!("복사 완료: {}개, 실패 {}개 — {}", "Copied {}, failed {} — {}", ok, failed, first),
        Purpose::Move if failed == 0 => tf!("이동 완료: {}개 → {}", "Moved {} item(s) → {}", ok, dest.display()),
        Purpose::Move => tf!("이동 완료: {}개, 실패 {}개 — {}", "Moved {}, failed {} — {}", ok, failed, first),
        Purpose::PasteCopy if failed == 0 => tf!("붙여넣기(복사) 완료: {}개", "Pasted (copy) {} item(s)", ok),
        Purpose::PasteCopy => tf!("붙여넣기(복사) 완료: {}개, 실패 {}개 — {}", "Pasted (copy) {}, failed {} — {}", ok, failed, first),
        Purpose::PasteCut if failed == 0 => tf!("붙여넣기(이동) 완료: {}개", "Pasted (move) {} item(s)", ok),
        Purpose::PasteCut => tf!("붙여넣기(이동) 완료: {}개, 실패 {}개 — {}", "Pasted (move) {}, failed {} — {}", ok, failed, first),
        Purpose::Drag { panel, copy } => {
            let verb = if copy { tr("복사", "Copy") } else { tr("이동", "Move") };
            if failed == 0 {
                tf!("드래그 {verb} 완료: {ok}개 → 패널 {}", "Drag {verb}: {ok} item(s) → panel {}", panel + 1; verb, ok)
            } else {
                tf!("드래그 {verb} 완료: {ok}개, 실패 {}개 — {}", "Drag {verb}: {ok} done, {} failed — {}", failed, first; verb, ok)
            }
        }
        Purpose::Import if failed == 0 => tf!("외부에서 {}개를 가져왔습니다", "Imported {} item(s)", ok),
        Purpose::Import => tf!("외부에서 가져오기: {}개 완료, 실패 {}개 — {}", "Import: {} done, {} failed — {}", ok, failed, first),
        Purpose::Delete if failed == 0 => tf!("삭제했습니다: {}개", "Deleted {} item(s)", ok),
        Purpose::Delete => tf!("삭제 {}개, 실패 {}개 — {}", "Deleted {}, failed {} — {}", ok, failed, first),
        Purpose::Undo if failed == 0 => tf!("되돌렸습니다: {}개", "Undone: {} item(s)", ok),
        Purpose::Undo => tf!("되돌리기: {}개 완료, 실패 {}개 — {}", "Undo: {} done, {} failed — {}", ok, failed, first),
    }
}

/// 이름 충돌 선택지.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ConflictChoice { KeepBoth, Replace, Skip, Numbered }

pub(crate) struct ConflictJob {
    pub purpose: Purpose,
    pub kind: Kind,
    pub srcs: Vec<PathBuf>,
    pub dest: PathBuf,
    pub items: Vec<(PathBuf, ConflictChoice)>,
}

impl App {
    pub(crate) fn conflict_window(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.conflict_job else { return };
        let mut action: Option<bool> = None;
        egui::Window::new(tr("이름이 같은 항목이 있습니다", "Items with the same name exist"))
            .id(egui::Id::new("conflict_window")).collapsible(false).resizable(true)
            .show(ctx, |ui| {
                ui.label(tf!("항목 {}개와 같은 이름이 \"{}\"에 이미 있습니다. 이름이 같은 폴더는 병합됩니다.", "{} items already exist in \"{}\". Folders with the same name are merged.", job.items.len(), job.dest.display()));
                ui.horizontal(|ui| {
                    ui.label(tr("모두:", "All:"));
                    for (label, choice) in [(tr("둘 다 유지", "Keep both"), ConflictChoice::KeepBoth), (tr("바꾸기", "Replace"), ConflictChoice::Replace), (tr("건너뛰기", "Skip"), ConflictChoice::Skip), (tr("(1) 붙이기", "Add (1)"), ConflictChoice::Numbered)] {
                        if ui.button(label).clicked() {
                            for (_, c) in &mut job.items { *c = choice; }
                        }
                    }
                });
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (src, choice) in &mut job.items {
                        let meta = |p: &Path| std::fs::metadata(p).map(|m| {
                            let size = if m.is_dir() { tr("폴더", "Folder").to_string() } else if m.len() >= 1_048_576 { format!("{:.1} MB", m.len() as f64 / 1_048_576.0) } else if m.len() >= 1024 { format!("{} KB", m.len() / 1024) } else { format!("{} B", m.len()) };
                            let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| chrono::DateTime::from_timestamp(d.as_secs() as i64, 0).map(|dt| dt.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()).unwrap_or_default();
                            (size, when, m.modified().ok())
                        }).unwrap_or_default();
                        let (src_size, src_when, src_mtime) = meta(src);
                        let existing = job.dest.join(src.file_name().unwrap_or_default());
                        let (old_size, old_when, old_mtime) = meta(&existing);
                        let newer = match (src_mtime, old_mtime) { (Some(a), Some(b)) if a > b => tr(" 더 최신", " newer"), _ => "" };
                        ui.vertical(|ui| {
                            ui.label(src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                            ui.label(egui::RichText::new(tf!("이 항목: {} · {}{}", "This item: {} · {}{}", src_size, src_when, newer)).weak().small());
                            ui.label(egui::RichText::new(tf!("이미 있음: {} · {}", "Existing: {} · {}", old_size, old_when)).weak().small());
                        });
                        ui.horizontal(|ui| {
                            for (label, value) in [(tr("둘 다 유지", "Keep both"), ConflictChoice::KeepBoth), (tr("바꾸기", "Replace"), ConflictChoice::Replace), (tr("건너뛰기", "Skip"), ConflictChoice::Skip), (tr("(1) 붙이기", "Add (1)"), ConflictChoice::Numbered)] {
                                ui.selectable_value(choice, value, label);
                            }
                        });
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("취소", "Cancel")).clicked() { action = Some(false); }
                    if ui.button(tr("계속", "Continue")).clicked() { action = Some(true); }
                });
            });
        match action {
            Some(false) => self.conflict_job = None,
            Some(true) => {
                let job = self.conflict_job.take().unwrap();
                for (src, choice) in &job.items {
                    let name = src.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    let resolved = match choice {
                        ConflictChoice::Skip => None,
                        ConflictChoice::Replace => Some(Some(name.to_string())),
                        ConflictChoice::KeepBoth | ConflictChoice::Numbered => Some(fileops::resolve_conflict(&job.dest, name).file_name().map(|n| n.to_string_lossy().into_owned())),
                    };
                    self.conflict_resolved.insert(src.clone(), resolved);
                }
                self.transfer(job.purpose, job.kind, &job.srcs, &job.dest);
            }
            None => {}
        }
    }
}
