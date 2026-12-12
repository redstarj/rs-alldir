//! 파일 작업: 클립보드, 복사·이동·삭제, 압축 풀기.

use crate::lang::tr;
use crate::clipboard;
use crate::*;

impl App {
    pub(crate) fn refresh_all_panels(&mut self) {
        for p in self.panels.iter_mut() {
            p.refresh();
        }
    }

    /// 인덱스에서 경로(폴더면 하위 포함)를 제거한다.
    pub(crate) fn update_index_remove(&mut self, path: &std::path::Path) {
        self.index.remove_under(&std::iter::once(path.to_path_buf()).collect());
        self.indexed_count = self.index.len();
        self.cached_query.clear(); // 다음 drain/recompute에서 다시 계산
        self.recompute_search();
    }

    /// 인덱스에 경로를 추가한다. 폴더면 안의 파일까지 다시 스캔한다.
    pub(crate) fn update_index_add(&mut self, path: &std::path::Path) {
        if !self.index_on {
            return;
        }
        indexer::add_tree(&mut self.index, path);
        self.indexed_count = self.index.len();
        self.cached_query.clear();
        self.recompute_search();
    }

    /// 현재 파일 작업 대상: 활성 패널에서 선택해 보이는 항목들.
    /// 메뉴·우클릭 메뉴·단축키가 함께 쓰는 편집 명령이 지금 가능한지.
    pub(crate) fn edit_enabled(&self, cmd: EditCmd) -> bool {
        let n = self.selection_paths().len();
        match cmd {
            EditCmd::Copy | EditCmd::Cut | EditCmd::Delete => n > 0,
            EditCmd::Rename => n == 1,
            EditCmd::Paste | EditCmd::SelectAll => true,
        }
    }

    pub(crate) fn run_edit(&mut self, _ctx: &egui::Context, cmd: EditCmd) {
        match cmd {
            EditCmd::Copy => self.set_clipboard(ClipboardKind::Copy),
            EditCmd::Cut => self.set_clipboard(ClipboardKind::Cut),
            EditCmd::Paste => self.do_paste(),
            EditCmd::Delete => {
                let targets = self.selection_paths();
                if !targets.is_empty() {
                    self.confirm_delete = targets;
                }
            }
            EditCmd::Rename => {
                let targets = self.selection_paths();
                if targets.len() > 1 {
                    self.fileop_msg = Some(
                        tr("여러 개를 선택했을 때는 이름 변경을 할 수 없습니다. 하나만 선택하세요.", "Rename works on one item. Select only one.").to_string(),
                    );
                } else if let Some(sel) = targets.into_iter().next() {
                    self.rename_text = sel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.rename_target = Some(sel);
                }
            }
            EditCmd::SelectAll => {
                let i = self.active_panel;
                self.panels[i].select_all();
                if let Some(first) = self.panels[i].selection.first().cloned() {
                    if !first.is_dir() {
                        self.select_in_panel(i, first);
                    }
                }
            }
        }
    }

    /// 파일을 Windows에 연결된 기본 프로그램으로 연다. 압축 파일 안의 파일은 임시 폴더에 풀어서 연다.
    pub(crate) fn open_file(&mut self, path: PathBuf) {
        let target = if let Some((zip, inner)) = archive::split(&path) {
            let dir = std::env::temp_dir().join(format!("rs-alldir-open-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.fileop_msg = Some(tf!("임시 폴더를 만들 수 없습니다: {e}", "Cannot create a temporary folder: {e}"));
                return;
            }
            match archive::extract_to(&zip, &inner, &dir) {
                Ok(p) => p,
                Err(e) => {
                    self.fileop_msg = Some(tf!("열 수 없습니다: {e}", "Cannot open: {e}"));
                    return;
                }
            }
        } else {
            path
        };
        self.last_opened = Some(target.clone());
        #[cfg(not(test))]
        if let Err(e) = std::process::Command::new("explorer.exe").arg(&target).spawn() {
            self.fileop_msg = Some(tf!("열 수 없습니다: {e}", "Cannot open: {e}"));
        }
    }

    pub(crate) fn selection_paths(&self) -> Vec<PathBuf> {
        // 내 PC의 드라이브는 복사·삭제 같은 파일 작업의 대상이 될 수 없다.
        if self.panels[self.active_panel].is_my_pc() {
            return Vec::new();
        }
        self.panels[self.active_panel].selection.clone()
    }

    /// 암호가 필요한 압축 파일을 보고 있는 패널이 있으면 암호 창을 연다.
    pub(crate) fn check_password_prompt(&mut self) {
        if self.pw_prompt.is_some() {
            return;
        }
        for i in 0..self.panel_count {
            let Some(err) = self.panels[i].archive_error.clone() else { continue };
            if !archive::is_password_error(&err) {
                continue;
            }
            if let Some((zip, _)) = archive::split(&self.panels[i].current_dir) {
                self.pw_prompt = Some(PwPrompt { zip, input: String::new(), wrong: err == archive::PW_WRONG, retry: None });
                return;
            }
        }
    }

    /// 입력한 암호를 적용하고 목록을 다시 읽는다.
    pub(crate) fn submit_password(&mut self) {
        let Some(p) = self.pw_prompt.take() else { return };
        archive::set_password(&p.zip, &p.input);
        self.refresh_all_panels();
        if let Some((srcs, dest)) = p.retry {
            self.extract_paths(srcs, dest);
        }
    }

    /// 암호 입력을 취소한다: 그 압축 파일을 보던 패널은 압축 파일이 있는 폴더로 나온다.
    pub(crate) fn cancel_password(&mut self) {
        let Some(p) = self.pw_prompt.take() else { return };
        archive::clear_password(&p.zip);
        let up = p.zip.parent().map(|d| d.to_path_buf());
        for panel in self.panels.iter_mut() {
            if archive::split(&panel.current_dir).is_some_and(|(z, _)| z == p.zip) {
                if let Some(up) = &up {
                    panel.go_to(up);
                }
            }
        }
    }

    /// 압축 풀기 목적지 폴더. `src`는 압축 파일 자신이거나 그 안의 항목이다.
    pub(crate) fn extract_dest(&self, idx: usize, to: ExtractTo, src: &std::path::Path) -> Option<PathBuf> {
        match to {
            ExtractTo::Here => match archive::split(src) {
                Some((zip, _)) => zip.parent().map(|d| d.to_path_buf()),
                None => src.parent().map(|d| d.to_path_buf()),
            },
            ExtractTo::OtherPanel => {
                if self.panel_count < 2 {
                    return None;
                }
                let dir = &self.panels[(idx + 1) % self.panel_count].current_dir;
                dir.is_dir().then(|| dir.clone())
            }
            ExtractTo::Pick => rfd::FileDialog::new().pick_folder(),
        }
    }

    /// 압축 파일 안의 항목(또는 압축 파일 전체)을 `dest`에 푼다. 암호가 필요하면 먼저 묻고 이어서 푼다.
    pub(crate) fn extract_paths(&mut self, srcs: Vec<PathBuf>, dest: PathBuf) {
        if self.refuse_my_pc(&dest) {
            return;
        }
        let mut ok = 0usize;
        for src in &srcs {
            match copy_to(src, &dest) {
                Ok(new_path) => {
                    ok += 1;
                    self.update_index_add(&new_path);
                }
                Err(e) if archive::is_password_error(&e) => {
                    if let Some((zip, _)) = archive::split(src) {
                        self.pw_prompt = Some(PwPrompt {
                            zip,
                            input: String::new(),
                            wrong: e == archive::PW_WRONG,
                            retry: Some((srcs.clone(), dest.clone())),
                        });
                    }
                    self.fileop_msg = Some(archive::message(&e));
                    self.refresh_all_panels();
                    return;
                }
                Err(e) => {
                    self.fileop_msg = Some(tf!("압축 풀기 실패: {e}", "Extraction failed: {e}"));
                    self.refresh_all_panels();
                    return;
                }
            }
        }
        self.fileop_msg = Some(tf!("압축 풀기 완료: {ok}개 → {}", "Extracted {ok} item(s) → {}", dest.display()));
        self.refresh_all_panels();
    }

    /// 붙여넣기·복사·이동의 목적지가 "내 PC"이면 안내만 하고 true를 돌려준다.
    pub(crate) fn refuse_my_pc(&mut self, dest: &std::path::Path) -> bool {
        if archive::split(dest).is_some() {
            self.fileop_msg = Some(tr("압축 파일 안에는 파일을 둘 수 없습니다 (읽기 전용).", "Archives are read-only. You cannot put files inside.").to_string());
            return true;
        }
        if is_my_pc(dest) {
            self.fileop_msg = Some(tr("내 PC에는 파일을 둘 수 없습니다. 드라이브나 폴더를 먼저 여세요.", "You cannot put files in This PC. Open a drive or folder first.").to_string());
            true
        } else {
            false
        }
    }

    /// 붙여넣기 위치: 활성 패널이 보고 있는 폴더.
    pub(crate) fn paste_dest_dir(&self) -> PathBuf {
        self.panels[self.active_panel].current_dir.clone()
    }

    /// 선택한 것을 Windows 클립보드에 담는다. 탐색기에도 붙여넣을 수 있다.
    /// 압축 파일 안의 항목은 진짜 파일이 아니라서 경로 글자만 넣고, 파일은 앱만 기억한다.
    pub(crate) fn set_clipboard(&mut self, kind: ClipboardKind) {
        let srcs = self.selection_paths();
        if srcs.is_empty() {
            return;
        }
        let text = srcs.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\r\n");
        let real = srcs.iter().all(|p| crate::archive::split(p).is_none());
        let files = real.then(|| clipboard::Files { paths: srcs.clone(), cut: kind == ClipboardKind::Cut });
        let written = clipboard::write(files.as_ref(), &text);
        self.clip_seq = clipboard::sequence();
        self.fileop_msg = Some(match written {
            Err(_) => tr("Windows 클립보드에 넣지 못했습니다. 이 프로그램 안에서만 붙여넣을 수 있습니다.", "Could not use the Windows clipboard; paste works only inside this program.").to_string(),
            Ok(()) if kind == ClipboardKind::Copy => tf!("복사했습니다: {}개", "Copied {} item(s)", srcs.len()),
            Ok(()) => tf!("잘라냈습니다: {}개", "Cut {} item(s)", srcs.len()),
        });
        self.clipboard = Some(ClipboardItem { kind, srcs });
    }

    /// 다른 프로그램(탐색기 등)이 클립보드를 바꿨으면 따라간다.
    /// 지금 내용을 모르면 false (다른 프로그램이 붙잡고 있음). 다음에 다시 본다.
    pub(crate) fn sync_clipboard(&mut self) -> bool {
        let seq = clipboard::sequence();
        if seq == self.clip_seq {
            return true;
        }
        let Ok(files) = clipboard::read() else { return false };
        self.clip_seq = seq;
        self.clipboard = files.map(|f| ClipboardItem { kind: if f.cut { ClipboardKind::Cut } else { ClipboardKind::Copy }, srcs: f.paths });
        true
    }

    /// 선택한 파일들(하나 또는 여러 개)을 대상 폴더로 복사한다.
    pub(crate) fn do_copy_to(&mut self, dest_dir: PathBuf) {
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let targets = self.selection_paths();
        if targets.is_empty() {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        for src in &targets {
            match copy_to(src, &dest_dir) {
                Ok(new_path) => {
                    ok += 1;
                    self.update_index_add(&new_path);
                }
                Err(e) => errs.push(e),
            }
        }
        self.fileop_msg = Some(if errs.is_empty() {
            tf!("복사 완료: {}개 → {}", "Copied {} item(s) → {}", ok, dest_dir.display())
        } else {
            tf!("복사 완료: {}개, 실패 {}개 — {}", "Copied {}, failed {} — {}", ok, errs.len(), errs[0])
        });
        self.refresh_all_panels();
    }

    /// 선택한 파일들(하나 또는 여러 개)을 대상 폴더로 이동한다.
    pub(crate) fn do_move_to(&mut self, dest_dir: PathBuf) {
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let targets = self.selection_paths();
        if targets.is_empty() {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        for src in &targets {
            if src.parent() == Some(dest_dir.as_path()) {
                errs.push(tf!("같은 폴더: {}", "Same folder: {}", src.display()));
                continue;
            }
            match move_to(src, &dest_dir) {
                Ok(new_path) => {
                    ok += 1;
                    moved.push((src.clone(), new_path));
                }
                Err(e) => errs.push(e),
            }
        }
        for (src, new_path) in &moved {
            self.update_index_remove(src);
            self.update_index_add(new_path);
        }
        self.fileop_msg = Some(if errs.is_empty() {
            tf!("이동 완료: {}개 → {}", "Moved {} item(s) → {}", ok, dest_dir.display())
        } else {
            tf!("이동 완료: {}개, 실패 {}개 — {}", "Moved {}, failed {} — {}", ok, errs.len(), errs[0])
        });
        self.clear_selection_paths(&targets);
        self.refresh_all_panels();
        if moved.len() == 1 {
            let new_path = moved[0].1.clone();
            self.select_file(new_path);
        }
    }

    /// 선택 목록에서 지정한 경로들을 빼고, 미리보기 선택도 정리한다.
    pub(crate) fn clear_selection_paths(&mut self, paths: &[PathBuf]) {
        for p in self.panels.iter_mut() {
            p.selection.retain(|s| !paths.contains(s));
        }
        if let Some(sel) = &self.selected {
            if paths.contains(sel) {
                self.selected = None;
                self.preview = PreviewData::default();
                self.texture = None;
                self.texture_for = None;
            }
        }
    }

    /// 클립보드 붙여넣기: 복사면 복사, 잘라내기면 이동. 대상은 선택 파일의 부모 폴더.
    /// 클립보드에 여러 개가 있으면 전부 붙여넣는다.
    pub(crate) fn do_paste(&mut self) {
        // 읽지 못한 채 예전 항목을 붙이면 엉뚱한 파일이 옮겨질 수 있다.
        if !self.sync_clipboard() {
            self.fileop_msg = Some(tr("클립보드를 읽지 못했습니다. 잠시 뒤에 다시 붙여넣으세요.", "Could not read the clipboard. Paste again in a moment.").to_string());
            return;
        }
        let Some(cb) = self.clipboard.clone() else {
            self.fileop_msg = Some(tr("붙여넣을 파일이 없습니다 (먼저 Ctrl+C / Ctrl+X).", "Nothing to paste (press Ctrl+C or Ctrl+X first).").to_string());
            return;
        };
        let dest_dir = self.paste_dest_dir();
        if self.refuse_my_pc(&dest_dir) {
            return;
        }
        let mut ok = 0usize;
        let mut errs: Vec<String> = Vec::new();
        match cb.kind {
            ClipboardKind::Copy => {
                for src in &cb.srcs {
                    match copy_to(src, &dest_dir) {
                        Ok(new_path) => {
                            ok += 1;
                            self.update_index_add(&new_path);
                        }
                        Err(e) => errs.push(e),
                    }
                }
                self.fileop_msg = Some(if errs.is_empty() {
                    tf!("붙여넣기(복사) 완료: {}개", "Pasted (copy) {} item(s)", ok)
                } else {
                    tf!("붙여넣기(복사) 완료: {}개, 실패 {}개 — {}", "Pasted (copy) {}, failed {} — {}", ok, errs.len(), errs[0])
                });
                self.refresh_all_panels();
            }
            ClipboardKind::Cut => {
                let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
                for src in &cb.srcs {
                    if src.parent() == Some(dest_dir.as_path()) {
                        errs.push(tf!("같은 폴더: {}", "Same folder: {}", src.display()));
                        continue;
                    }
                    match move_to(src, &dest_dir) {
                        Ok(new_path) => {
                            ok += 1;
                            moved.push((src.clone(), new_path));
                        }
                        Err(e) => errs.push(e),
                    }
                }
                for (src, new_path) in &moved {
                    self.update_index_remove(src);
                    self.update_index_add(new_path);
                }
                self.fileop_msg = Some(if errs.is_empty() {
                    tf!("붙여넣기(이동) 완료: {}개", "Pasted (move) {} item(s)", ok)
                } else {
                    tf!("붙여넣기(이동) 완료: {}개, 실패 {}개 — {}", "Pasted (move) {}, failed {} — {}", ok, errs.len(), errs[0])
                });
                if errs.is_empty() {
                    // 옮긴 파일은 더 붙여넣을 수 없다. 탐색기처럼 클립보드를 비운다.
                    self.clipboard = None;
                    let _ = clipboard::write(None, "");
                    self.clip_seq = clipboard::sequence();
                }
                self.clear_selection_paths(
                    &moved.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>(),
                );
                self.refresh_all_panels();
                if moved.len() == 1 {
                    let new_path = moved[0].1.clone();
                    if self.selected.as_deref() == Some(moved[0].0.as_path()) {
                        self.select_file(new_path);
                    }
                }
            }
        }
    }

    /// 패널의 폴더에 새 폴더를 만들고 바로 이름을 바꿀 수 있게 한다.
    pub(crate) fn new_folder(&mut self, idx: usize) {
        self.active_panel = idx;
        let dir = self.panels[idx].current_dir.clone();
        match fileops::create_folder(&dir) {
            Ok(path) => {
                self.update_index_add(&path);
                self.refresh_all_panels();
                self.panels[idx].click_select(&path, false, false);
                self.rename_text = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.rename_target = Some(path);
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

    pub(crate) fn do_rename(&mut self) {
        let Some(target) = self.rename_target.clone() else {
            return;
        };
        let new_name = self.rename_text.clone();
        match rename_path(&target, &new_name) {
            Ok(new_path) => {
                self.fileop_msg = Some(tf!("이름 변경 완료: {} → {}", "Renamed: {} → {}",
                    target.display(),
                    new_path.display()
                ));
                self.rename_target = None;
                self.rename_text.clear();
                self.update_index_remove(&target);
                self.update_index_add(&new_path);
                self.refresh_all_panels();
                if self.selected.as_deref() == Some(target.as_path()) {
                    self.select_file(new_path);
                }
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

    /// 삭제 확인 창의 대상에 `delete`를 적용한다.
    /// 성공한 것은 바로 목록에서 빼고, 실패한 것만 확인 창에 남긴다.
    pub(crate) fn delete_confirmed(&mut self, delete: fn(&std::path::Path) -> Result<(), String>) {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        let mut first_err = None;
        for t in std::mem::take(&mut self.confirm_delete) {
            match delete(&t) {
                Ok(()) => done.push(t),
                Err(e) => {
                    first_err.get_or_insert(e);
                    failed.push(t);
                }
            }
        }
        self.fileop_msg = Some(match first_err {
            None => tf!("삭제했습니다: {}개", "Deleted {} item(s)", done.len()),
            Some(e) => tf!("삭제 {}개, 실패 {}개 — {e}", "Deleted {}, failed {} — {e}", done.len(), failed.len()),
        });
        self.after_delete(&done);
        self.confirm_delete = failed;
    }

    /// 삭제 완료 후 공통 정리 (패널/인덱스 갱신, 선택 해제).
    pub(crate) fn after_delete(&mut self, paths: &[PathBuf]) {
        for p in paths {
            self.update_index_remove(p);
        }
        self.refresh_all_panels();
        self.clear_selection_paths(paths);
    }
}
