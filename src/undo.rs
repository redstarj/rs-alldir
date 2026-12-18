//! 실행취소 스택: 이름변경·이동·복사·삭제(휴지통)를 되돌린다.
//!
//! 0.17 `app/transfer.rs`의 `Undo`를 독립 모듈로 옮겼다. 차이점:
//! - 휴지통으로 보낸 것은 이 모듈이 아니라 앱이 [`UndoStack::pop`]으로 꺼내 `ops::restore`로 되돌린다.
//!   이 모듈의 [`UndoStack::undo`]는 [`UndoReport::not_restorable`]로 표시만 한다.
//! - 복사 되돌리기(복사본 지우기)는 기본이 영구 삭제다. 휴지통으로 보내려면
//!   [`UndoStack::undo_with`]에 지우는 함수를 넘긴다(예: `|p| fs_ops::delete_trash(p)`).

use std::path::{Path, PathBuf};

/// 몇 번까지 기억할지(0.17과 같음).
pub const UNDO_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoKind {
    Rename,
    Move,
    Copy,
    Trash,
}

impl UndoKind {
    /// `lang` 표의 상태 문구 키 접두사로 쓸 수 있는 이름.
    pub fn id(self) -> &'static str {
        match self {
            UndoKind::Rename => "rename",
            UndoKind::Move => "move",
            UndoKind::Copy => "copy",
            UndoKind::Trash => "trash",
        }
    }
}

/// 되돌릴 수 있는 일 하나.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoEntry {
    /// (원래 이름, 바꾼 이름)
    Rename(Vec<(PathBuf, PathBuf)>),
    /// (원래 자리, 옮긴 자리)
    Move(Vec<(PathBuf, PathBuf)>),
    /// 복사로 새로 생긴 것.
    Copy(Vec<PathBuf>),
    /// 휴지통에 보낸 것의 원래 자리. 복원은 제외(표시만 한다).
    Trash(Vec<PathBuf>),
}

impl UndoEntry {
    pub fn kind(&self) -> UndoKind {
        match self {
            UndoEntry::Rename(_) => UndoKind::Rename,
            UndoEntry::Move(_) => UndoKind::Move,
            UndoEntry::Copy(_) => UndoKind::Copy,
            UndoEntry::Trash(_) => UndoKind::Trash,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            UndoEntry::Rename(v) | UndoEntry::Move(v) => v.len(),
            UndoEntry::Copy(v) | UndoEntry::Trash(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 이 모듈이 직접 되돌릴 수 있는지. 휴지통 항목은 `false`.
    pub fn restorable(&self) -> bool {
        !matches!(self, UndoEntry::Trash(_))
    }

    /// 메뉴·상태줄에 보여 줄 설명(한국어). 다른 언어는 `kind().id()`로 `lang` 키를 만든다.
    pub fn describe(&self) -> String {
        let what = match self.kind() {
            UndoKind::Rename => crate::lang::tx("이름 변경"),
            UndoKind::Move => crate::lang::tx("이동"),
            UndoKind::Copy => crate::lang::tx("복사"),
            UndoKind::Trash => crate::lang::tx("휴지통 이동(복원 제외)"),
        };
        tf!("{what} {}개 되돌리기", self.len(); what)
    }
}

/// 되돌리기 한 번의 결과.
#[derive(Clone, Debug, Default)]
pub struct UndoReport {
    /// 되돌린 일의 종류. 스택이 비어 있었으면 `None`.
    pub kind: Option<UndoKind>,
    pub done: usize,
    /// 실패한 항목 설명.
    pub failed: Vec<String>,
    /// 휴지통 항목이라 되돌리지 않았으면 `true`. `paths`에 원래 자리가 들어 있다.
    pub not_restorable: bool,
    pub paths: Vec<PathBuf>,
}

impl UndoReport {
    pub fn is_nothing(&self) -> bool {
        self.kind.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct UndoStack {
    entries: Vec<UndoEntry>,
    limit: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        UndoStack::new(UNDO_LIMIT)
    }
}

impl UndoStack {
    pub fn new(limit: usize) -> UndoStack {
        UndoStack { entries: Vec::new(), limit: limit.max(1) }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 가장 최근 항목(메뉴 활성화·설명용).
    pub fn peek(&self) -> Option<&UndoEntry> {
        self.entries.last()
    }

    /// 지금 되돌리기를 누르면 실제로 되돌아가는지(휴지통 항목이면 `false`).
    pub fn pop(&mut self) -> Option<UndoEntry> {
        self.entries.pop()
    }

    pub fn can_undo(&self) -> bool {
        self.peek().is_some_and(UndoEntry::restorable)
    }

    /// 빈 항목은 쌓지 않는다. 한도를 넘으면 가장 오래된 것부터 버린다.
    pub fn push(&mut self, entry: UndoEntry) {
        if entry.is_empty() {
            return;
        }
        self.entries.push(entry);
        if self.entries.len() > self.limit {
            self.entries.remove(0);
        }
    }

    pub fn push_rename(&mut self, pairs: Vec<(PathBuf, PathBuf)>) {
        self.push(UndoEntry::Rename(pairs));
    }

    pub fn push_move(&mut self, pairs: Vec<(PathBuf, PathBuf)>) {
        self.push(UndoEntry::Move(pairs));
    }

    pub fn push_copy(&mut self, made: Vec<PathBuf>) {
        self.push(UndoEntry::Copy(made));
    }

    pub fn push_trash(&mut self, originals: Vec<PathBuf>) {
        self.push(UndoEntry::Trash(originals));
    }

    /// 가장 최근 일을 되돌린다. 복사본은 영구 삭제한다.
    pub fn undo(&mut self) -> UndoReport {
        self.undo_with(|path| delete_permanent(path).map_err(|e| e.to_string()))
    }

    /// 복사본을 지우는 방법을 골라서 되돌린다(휴지통으로 보내려면 그 함수를 넘긴다).
    pub fn undo_with(&mut self, delete_copy: impl Fn(&Path) -> Result<(), String>) -> UndoReport {
        let Some(entry) = self.entries.pop() else {
            return UndoReport::default();
        };
        let kind = entry.kind();
        let mut report = UndoReport { kind: Some(kind), ..UndoReport::default() };
        match entry {
            UndoEntry::Trash(originals) => {
                report.not_restorable = true;
                report.paths = originals;
            }
            UndoEntry::Copy(made) => {
                for path in made.iter().filter(|p| p.symlink_metadata().is_ok()) {
                    match delete_copy(path) {
                        Ok(()) => report.done += 1,
                        Err(e) => report.failed.push(format!("{}: {e}", path.display())),
                    }
                }
                report.paths = made;
            }
            UndoEntry::Rename(pairs) => {
                // 이름 맞바꾸기도 되도록 임시 이름을 거치고, 실패하면 전부 되돌린다.
                let back: Vec<(PathBuf, PathBuf)> = pairs.iter().map(|(was, now)| (now.clone(), was.clone())).collect();
                match rename_pairs(&back) {
                    Ok(done) => report.done = done.len(),
                    Err(e) => report.failed.push(e),
                }
                report.paths = pairs.into_iter().map(|(was, _)| was).collect();
            }
            UndoEntry::Move(pairs) => {
                for (was, now) in &pairs {
                    if now.symlink_metadata().is_err() {
                        report.failed.push(tf!("{}: 옮긴 파일이 없습니다.", now.display()));
                    } else if was.symlink_metadata().is_ok() {
                        report.failed.push(tf!("{}: 원래 자리에 같은 이름이 있습니다.", was.display()));
                    } else {
                        match move_path(now, was) {
                            Ok(()) => report.done += 1,
                            Err(e) => report.failed.push(format!("{}: {e}", now.display())),
                        }
                    }
                }
                report.paths = pairs.into_iter().map(|(was, _)| was).collect();
            }
        }
        report
    }
}

fn delete_permanent(path: &Path) -> std::io::Result<()> {
    if path.is_dir() && !path.is_symlink() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// 같은 볼륨이면 rename, 아니면 복사 후 삭제.
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_path(from, to)?;
    delete_permanent(from)
}

fn copy_path(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() && !from.is_symlink() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// `batch_rename::apply_pairs`와 같은 두 단계 이름 변경(모듈끼리 묶지 않으려고 따로 둔다).
fn rename_pairs(pairs: &[(PathBuf, PathBuf)]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let changed: Vec<(PathBuf, PathBuf)> = pairs.iter().filter(|(a, b)| a != b).cloned().collect();
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let step = |from: &Path, to: &Path, done: &mut Vec<(PathBuf, PathBuf)>| -> Result<(), String> {
        if to.symlink_metadata().is_ok() {
            return Err(tf!("{}: 같은 이름이 이미 있습니다.", from.display()));
        }
        std::fs::rename(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
        done.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    };
    let temps: Vec<PathBuf> = changed
        .iter()
        .enumerate()
        .map(|(i, (from, _))| from.with_file_name(format!(".rsalldir-undo-{}-{i}.tmp", std::process::id())))
        .collect();
    let result = changed
        .iter()
        .zip(&temps)
        .try_for_each(|((from, _), temp)| step(from, temp, &mut done))
        .and_then(|()| changed.iter().zip(&temps).try_for_each(|((_, to), temp)| step(temp, to, &mut done)));
    match result {
        Ok(()) => Ok(changed),
        Err(e) => {
            for (from, to) in done.iter().rev() {
                let _ = std::fs::rename(to, from);
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rsalldir_gpui_undo_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rename_move_copy_undo_and_trash_is_marked() {
        let dir = folder("ops");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        std::fs::write(&a, "a").unwrap();
        let mut stack = UndoStack::default();
        assert!(stack.undo().is_nothing());

        std::fs::rename(&a, &b).unwrap();
        stack.push_rename(vec![(a.clone(), b.clone())]);
        assert!(stack.can_undo());
        let report = stack.undo();
        assert_eq!((report.kind, report.done), (Some(UndoKind::Rename), 1));
        assert!(a.exists() && !b.exists());

        let sub = dir.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let moved = sub.join("a.txt");
        std::fs::rename(&a, &moved).unwrap();
        stack.push_move(vec![(a.clone(), moved.clone())]);
        assert_eq!(stack.undo().done, 1);
        assert!(a.exists() && !moved.exists());

        let copy = dir.join("a (1).txt");
        std::fs::copy(&a, &copy).unwrap();
        stack.push_copy(vec![copy.clone()]);
        assert_eq!(stack.undo().done, 1);
        assert!(!copy.exists() && a.exists());

        stack.push_trash(vec![a.clone()]);
        assert!(!stack.can_undo(), "휴지통 복원은 제외");
        let report = stack.undo();
        assert!(report.not_restorable && report.done == 0 && report.paths == vec![a.clone()]);
        assert!(a.exists(), "건드리지 않는다");
    }

    #[test]
    fn limit_and_empty_entries() {
        let mut stack = UndoStack::new(2);
        stack.push_copy(vec![]);
        assert!(stack.is_empty());
        for i in 0..3 {
            stack.push_copy(vec![PathBuf::from(format!("{i}.txt"))]);
        }
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.peek().unwrap().describe(), "복사 1개 되돌리기");
    }
}
