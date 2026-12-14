//! 파일 작업: 클립보드, 복사·이동·삭제, 압축 풀기.

use crate::app::transfer::{Purpose, Undo};
use crate::ops::Kind;
use crate::lang::tr;
use crate::clipboard;
use crate::app::panel_ui::{row_scale, scaled_font};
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
            EditCmd::Rename => n > 0,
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
                    self.fileop_msg = None;
                    self.confirm_delete = targets;
                    self.delete_confirmed(false);
                }
            }
            EditCmd::Rename => {
                let targets = self.selection_paths();
                if targets.len() > 1 {
                    self.open_batch_rename(targets);
                } else if let Some(sel) = targets.into_iter().next() {
                    self.rename_text = sel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.fileop_msg = None;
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
                self.fileop_msg = Some(tf!("임시 폴더를 만들 수 없습니다: {e}", "Cannot create a temporary folder: {e}"; e));
                return;
            }
            match archive::extract_to(&zip, &inner, &dir) {
                Ok(p) => p,
                Err(e) => {
                    self.fileop_msg = Some(tf!("열 수 없습니다: {e}", "Cannot open: {e}"; e));
                    return;
                }
            }
        } else {
            path
        };
        self.last_opened = Some(target.clone());
        #[cfg(not(test))]
        if let Err(e) = std::process::Command::new("explorer.exe").arg(&target).spawn() {
            self.fileop_msg = Some(tf!("열 수 없습니다: {e}", "Cannot open: {e}"; e));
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
        if let Some((srcs, dest, direct)) = p.retry {
            self.extract_paths(srcs, dest, direct);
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

    /// 압축 파일에 파일을 더하는 일을 뒤에서 시작한다.
    pub(crate) fn add_to_archive(&mut self, ctx: &egui::Context, zip: PathBuf, files: Vec<PathBuf>) {
        if self.zip_add_rx.is_some() {
            self.fileop_msg = Some(tr("압축이 아직 진행 중입니다.", "Still compressing.").to_string());
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fileops::add_to_zip(&zip, &files));
            ctx.request_repaint();
        });
        self.zip_add_rx = Some(rx);
        self.fileop_msg = Some(tr("압축 중…", "Compressing…").to_string());
    }

    /// 압축 파일 이름을 묻는 창을 연다.
    pub(crate) fn ask_zip_name(&mut self, paths: Vec<PathBuf>) {
        if self.zip_rx.is_some() {
            self.fileop_msg = Some(tr("압축이 아직 진행 중입니다.", "Still compressing.").to_string());
            return;
        }
        let Some(first) = paths.first() else { return };
        let name = fileops::default_archive_name(first);
        self.zip_name = Some(ZipName { paths, name, error: None, fresh: true });
    }

    /// 압축 파일 이름을 정한 뒤 뒤에서 압축을 시작한다.
    pub(crate) fn confirm_zip_name(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.zip_name.as_mut() else { return };
        let name = match fileops::archive_name(&pending.name) {
            Ok(name) => name,
            Err(e) => {
                pending.error = Some(e);
                return;
            }
        };
        let paths = std::mem::take(&mut pending.paths);
        self.zip_name = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fileops::compress_named(&paths, &name));
            ctx.request_repaint();
        });
        self.zip_rx = Some(rx);
        self.fileop_msg = Some(tr("압축 중…", "Compressing…").to_string());
    }

    pub(crate) fn zip_name_window(&mut self, ctx: &egui::Context) {
        if self.zip_name.is_none() {
            return;
        }
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(tr("압축 파일 이름", "Archive name"))
            .id(egui::Id::new("zip_name"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let Some(pending) = self.zip_name.as_mut() else { return };
                let id = egui::Id::new("zip_name_input");
                let resp = ui
                    .horizontal(|ui| {
                        let resp = ui.add(egui::TextEdit::singleline(&mut pending.name).id(id).desired_width(280.0));
                        ui.label(".zip");
                        resp
                    })
                    .inner;
                if pending.fresh {
                    // 처음에는 이름 전체를 골라 둬서 바로 덮어 쓸 수 있게 한다.
                    // 새 창의 첫 화면은 크기를 재는 것이라, 포커스가 잡힐 때까지 되풀이한다.
                    pending.fresh = !resp.has_focus();
                    resp.request_focus();
                    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                    let end = egui::text::CCursor::new(pending.name.chars().count());
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                    state.store(ui.ctx(), id);
                }
                if let Some(e) = &pending.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                confirm = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                ui.horizontal(|ui| {
                    confirm |= ui.button(tr("확인", "OK")).clicked();
                    cancel |= ui.button(tr("취소", "Cancel")).clicked();
                });
            });
        if cancel {
            self.zip_name = None;
        } else if confirm {
            self.confirm_zip_name(ctx);
        }
    }

    /// 압축 풀기 목적지 폴더. `src`는 압축 파일 자신이거나 그 안의 항목이다.
    pub(crate) fn extract_dest(&self, idx: usize, to: ExtractTo, src: &std::path::Path) -> Option<PathBuf> {
        match to {
            ExtractTo::Here | ExtractTo::Named => match archive::split(src) {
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
    /// `direct`면 압축 파일 전체를 폴더를 만들지 않고 `dest`에 바로 푼다.
    pub(crate) fn extract_paths(&mut self, srcs: Vec<PathBuf>, dest: PathBuf, direct: bool) {
        if self.refuse_my_pc(&dest) {
            return;
        }
        let mut ok = 0usize;
        for src in &srcs {
            let extracted = match archive::split(src) {
                Some((zip, inner)) if direct && inner.is_empty() => archive::extract_into(&zip, &dest),
                _ => copy_to(src, &dest).map(|made| vec![made]),
            };
            match extracted {
                Ok(made) => {
                    ok += 1;
                    for new_path in &made {
                        self.update_index_add(new_path);
                    }
                }
                Err(e) if archive::is_password_error(&e) => {
                    if let Some((zip, _)) = archive::split(src) {
                        self.pw_prompt = Some(PwPrompt {
                            zip,
                            input: String::new(),
                            wrong: e == archive::PW_WRONG,
                            retry: Some((srcs[ok..].to_vec(), dest.clone(), direct)),
                        });
                    }
                    self.fileop_msg = Some(archive::message(&e));
                    self.refresh_all_panels();
                    return;
                }
                Err(e) => {
                    self.fileop_msg = Some(tf!("압축 풀기 실패: {e}", "Extraction failed: {e}"; e));
                    self.refresh_all_panels();
                    return;
                }
            }
        }
        self.fileop_msg = Some(tf!("압축 풀기 완료: {ok}개 → {}", "Extracted {ok} item(s) → {}", dest.display(); ok));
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
        let targets = self.selection_paths();
        if self.refuse_my_pc(&dest_dir) || targets.is_empty() {
            return;
        }
        self.transfer(Purpose::Copy, Kind::Copy, &targets, &dest_dir);
    }

    /// 선택한 파일들(하나 또는 여러 개)을 대상 폴더로 이동한다.
    pub(crate) fn do_move_to(&mut self, dest_dir: PathBuf) {
        let targets = self.selection_paths();
        if self.refuse_my_pc(&dest_dir) || targets.is_empty() {
            return;
        }
        self.transfer(Purpose::Move, Kind::Move, &targets, &dest_dir);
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
        match cb.kind {
            ClipboardKind::Copy => self.transfer(Purpose::PasteCopy, Kind::Copy, &cb.srcs, &dest_dir),
            ClipboardKind::Cut => self.transfer(Purpose::PasteCut, Kind::Move, &cb.srcs, &dest_dir),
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
                self.fileop_msg = None;
                self.rename_target = Some(path);
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

    pub(crate) fn cancel_rename(&mut self) {
        self.rename_target = None;
        self.rename_edit = None;
        self.rename_text.clear();
    }

    /// 이름 바꾸기 창을 띄워야 하는지. 목록에서 고치던 항목이 사라졌으면 그만둔다.
    pub(crate) fn window_rename_wanted(&mut self) -> bool {
        let Some(target) = self.rename_target.clone() else {
            self.rename_edit = None;
            return false;
        };
        let listed = |p: &panel::Panel| p.entries.iter().any(|e| e.path == target);
        match &self.rename_edit {
            Some((idx, path)) if *path == target => {
                if !listed(&self.panels[*idx]) {
                    self.cancel_rename();
                }
                false
            }
            _ => !listed(&self.panels[self.active_panel]),
        }
    }

    /// `name_rect` 자리에 이름 입력 칸을 그린다. Enter나 다른 곳을 누르면 바꾸고 Esc는 그만둔다.
    pub(crate) fn inline_rename(&mut self, ui: &mut egui::Ui, idx: usize, name_rect: egui::Rect, is_dir: bool) {
        let Some(target) = self.rename_target.clone() else { return };
        let id = egui::Id::new(("inline_rename", idx));
        if self.rename_edit.as_ref() != Some(&(idx, target.clone())) {
            self.rename_edit = Some((idx, target.clone()));
            // 탐색기처럼 확장자 앞까지만 골라 둔다.
            let stem = match self.rename_text.rfind('.') {
                Some(dot) if dot > 0 && !is_dir => self.rename_text[..dot].chars().count(),
                _ => self.rename_text.chars().count(),
            };
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(stem))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        // 그림 줄처럼 높은 줄에서도 한 줄 높이로, 세로 가운데에 둔다.
        let font = scaled_font(ui, egui::TextStyle::Body, row_scale(ui.ctx()));
        let height = (ui.fonts(|f| f.row_height(&font)) + 4.0).min(name_rect.height());
        let name_rect = egui::Rect::from_center_size(name_rect.center(), egui::vec2(name_rect.width(), height));
        let resp = ui.put(name_rect, egui::TextEdit::singleline(&mut self.rename_text).id(id).font(font).desired_width(name_rect.width()));
        if resp.lost_focus() {
            let (enter, escape) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
            if escape {
                self.cancel_rename();
                return;
            }
            self.do_rename();
            if self.rename_target.is_some() {
                // 바꿀 수 없는 이름: Enter면 계속 고치고, 다른 곳을 눌렀으면 그만둔다.
                if enter {
                    resp.request_focus();
                } else {
                    self.cancel_rename();
                }
            }
        } else if !resp.has_focus() {
            resp.request_focus();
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
                if new_path != target {
                    self.push_undo(Undo::Rename(vec![(target.clone(), new_path.clone())]));
                }
                self.refresh_all_panels();
                if self.selected.as_deref() == Some(target.as_path()) {
                    self.select_file(new_path);
                }
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

}
