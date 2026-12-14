//! 키보드 단축키.

use crate::*;

impl App {
    /// 단축키 처리. 검색창 등 텍스트 입력에 포커스가 있으면 건드리지 않는다.
    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // 입력칸이나 대화창이 열려 있으면 파일 작업 단축키를 쓰지 않는다.
        // 진단용: 환경변수 RS_ALLDIR_KEYLOG가 있으면 키 입력과 단축키 차단 여부를 기록한다.
        if std::env::var_os("RS_ALLDIR_KEYLOG").is_some() {
            let blocked = (
                ctx.memory(|m| m.focused()),
                self.search_box_id,
                self.rename_target.is_some(),
                !self.confirm_delete.is_empty(),
            );
            let keys: Vec<String> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)))
                    .map(|e| format!("{e:?}"))
                    .collect()
            });
            if !keys.is_empty() {
                use std::io::Write;
                let file = self.cache_file.with_file_name("keys.log");
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
                    let _ = writeln!(f, "{keys:?} focused/search/rename/delete={blocked:?}");
                }
            }
        }
        // 입력 칸에 막혀도 남지 않도록 여기서 가져간다.
        let paste_key = tray::take_paste_key();
        // 버튼을 클릭해도 포커스가 잡히므로, 검색창·주소창에 글자를 입력 중일 때만 막는다.
        if ctx.memory(|m| m.focused()).is_some_and(|f| {
            self.search_box_id == Some(f) || self.exclude_box_id == Some(f) || self.find_box_id == Some(f) || self.path_box_ids.contains(&Some(f))
        })
            || self.rename_target.is_some()
            || self.batch.is_some()
            || self.pw_prompt.is_some()
            || self.zip_name.is_some()
            || !self.confirm_delete.is_empty()
        {
            return;
        }
        #[derive(Debug)]
        enum Act {
            Delete,
            DeletePermanent,
            Rename,
            Copy,
            Cut,
            Paste,
            SelectAll,
            Undo,
            NewTab,
            CloseTab,
            NextTab,
            PrevTab,
            /// 방향키 등으로 행 이동: (칸 수, Shift)
            Move(isize, bool),
            OpenCursor,
            GoUpDir,
        }
        // 설정에서 바꿀 수 있는 단축키.
        use keymap::Cmd;
        let bound = [Cmd::Delete, Cmd::Rename, Cmd::SelectAll, Cmd::NewTab, Cmd::CloseTab, Cmd::NextTab]
            .into_iter()
            .find(|c| self.keys.take(ctx, *c))
            .map(|c| match c {
                Cmd::Delete => Act::Delete,
                Cmd::Rename => Act::Rename,
                Cmd::SelectAll => Act::SelectAll,
                Cmd::NewTab => Act::NewTab,
                Cmd::CloseTab => Act::CloseTab,
                _ => Act::NextTab,
            });
        // egui-winit은 Ctrl+C/X/V를 Key가 아니라 Copy/Cut/Paste 이벤트로 보낸다.
        // Windows의 Shift+Delete도 Cut으로 오므로 삭제로 돌린다.
        let undo = ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z));
        let act = bound.or(undo.then_some(Act::Undo)).or_else(|| ctx.input(|i| {
            let clip = i.events.iter().find_map(|e| match e {
                egui::Event::Copy => Some(Act::Copy),
                egui::Event::Cut if i.modifiers.shift && !i.modifiers.command => Some(Act::DeletePermanent),
                egui::Event::Cut => Some(Act::Cut),
                egui::Event::Paste(_) => Some(Act::Paste),
                _ => None,
            });
            clip.or(paste_key.then_some(Act::Paste)).or_else(|| {
                // 방향키·Home/End·PageUp/Down: 행 이동 (Ctrl/Alt와 함께면 다른 단축키)
                if !i.modifiers.command && !i.modifiers.alt {
                    let page = self.page_rows() as isize;
                    let mut delta = 0isize;
                    let mut any = false;
                    for e in &i.events {
                        if let egui::Event::Key { key, pressed: true, .. } = e {
                            let d = match key {
                                egui::Key::ArrowDown => 1,
                                egui::Key::ArrowUp => -1,
                                egui::Key::PageDown => page,
                                egui::Key::PageUp => -page,
                                egui::Key::End => isize::MAX / 2,
                                egui::Key::Home => isize::MIN / 2,
                                _ => continue,
                            };
                            any = true;
                            delta = delta.saturating_add(d);
                        }
                    }
                    if any {
                        return Some(Act::Move(delta, i.modifiers.shift));
                    }
                    if i.key_pressed(egui::Key::Enter) {
                        return Some(Act::OpenCursor);
                    }
                    if i.key_pressed(egui::Key::Backspace) {
                        return Some(Act::GoUpDir);
                    }
                }
                if i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Tab) {
                    Some(Act::PrevTab)
                } else if i.modifiers.command && i.key_pressed(egui::Key::PageDown) {
                    Some(Act::NextTab)
                } else if i.modifiers.command && i.key_pressed(egui::Key::PageUp) {
                    Some(Act::PrevTab)
                } else {
                    None
                }
            })
        }));
        if std::env::var_os("RS_ALLDIR_KEYLOG").is_some() && ctx.input(|i| !i.events.is_empty()) {
            use std::io::Write;
            let (cmd, t_down) = ctx.input(|i| (i.modifiers.command, i.key_pressed(egui::Key::T)));
            let line = format!(
                "  -> act={act:?} command={cmd} key_pressed(T)={t_down} active_panel={} tabs={:?}",
                self.active_panel,
                self.tabs.iter().map(|t| t.dirs.len()).collect::<Vec<_>>()
            );
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.cache_file.with_file_name("keys.log"))
            {
                let _ = writeln!(f, "{line}");
            }
        }
        match act {
            Some(Act::Undo) => self.undo(),
            Some(Act::SelectAll) => {
                // 활성 패널의 모든 항목을 선택한다.
                self.panels[self.active_panel].select_all();
                if let Some(first) = self.panels[self.active_panel]
                    .selection
                    .first()
                    .cloned()
                {
                    if !first.is_dir() {
                        self.select_file(first);
                    }
                }
            }
            Some(Act::Delete) => {
                // 일반 삭제는 묻지 않고 휴지통으로 (Windows 탐색기와 같음).
                let targets = self.selection_paths();
                if !targets.is_empty() {
                    self.fileop_msg = None;
                    self.confirm_delete = targets;
                    self.delete_confirmed(false);
                }
            }
            Some(Act::DeletePermanent) => {
                // Shift+Delete만 영구 삭제 확인 창을 띄운다.
                let targets = self.selection_paths();
                if !targets.is_empty() {
                    self.fileop_msg = None;
                    self.confirm_delete = targets;
                }
            }
            Some(Act::Rename) => self.run_edit(ctx, EditCmd::Rename),
            Some(Act::Copy) => self.set_clipboard(ClipboardKind::Copy),
            Some(Act::Cut) => self.set_clipboard(ClipboardKind::Cut),
            Some(Act::Paste) => self.do_paste(),
            Some(Act::NewTab) => {
                let i = self.active_panel;
                self.tabs[i].open(&mut self.panels[i], my_pc());
            }
            Some(Act::CloseTab) => {
                let i = self.active_panel;
                let current = self.tabs[i].active;
                self.tabs[i].close(&mut self.panels[i], current);
            }
            Some(Act::Move(delta, extend)) => {
                let i = self.active_panel;
                if let Some(row) = self.panels[i].move_cursor(delta, extend) {
                    self.scroll_to[i] = Some(row);
                    for (k, p) in self.panels.iter_mut().enumerate() {
                        if k != i {
                            p.clear_selection();
                        }
                    }
                    let entry = self.panels[i].entries[row].clone();
                    if !extend {
                        if entry.is_dir {
                            self.clear_preview_in_panel(i);
                        } else {
                            self.select_in_panel(i, entry.path);
                        }
                    }
                }
            }
            Some(Act::OpenCursor) => {
                let i = self.active_panel;
                if let Some(e) = self.panels[i].cursor_entry().cloned() {
                    if let Some(target) = open_target(&e.path, e.is_dir) {
                        self.panels[i].go_to(&target);
                    } else {
                        self.open_file(e.path.clone());
                    }
                }
            }
            Some(Act::GoUpDir) => {
                let i = self.active_panel;
                self.panels[i].go_up();
            }
            Some(Act::NextTab) => {
                let i = self.active_panel;
                self.tabs[i].cycle(&mut self.panels[i], 1);
            }
            Some(Act::PrevTab) => {
                let i = self.active_panel;
                self.tabs[i].cycle(&mut self.panels[i], -1);
            }
            None => {}
        }
    }
}
