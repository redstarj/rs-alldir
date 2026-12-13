//! 메뉴 막대.

use crate::app::settings::InfoWindow;
use crate::lang::tr;
use crate::*;

impl App {
    /// 아래쪽 파일 작업 줄: 자주 쓰는 것만 보이고 나머지는 `더 보기`에 둔다.
    /// 맨 위 메뉴 막대: 파일·편집·보기·설정·도움말.
    pub(crate) fn menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.menu_button(tr("파일", "File"), |ui| {
                if ui.add(egui::Button::new(tr("검색 창…", "Search window…")).shortcut_text(self.keys.label(keymap::Cmd::FindWindow))).clicked() {
                    self.open_find();
                    ui.close();
                }
                if ui.add(egui::Button::new(tr("새 탭", "New tab")).shortcut_text(self.keys.label(keymap::Cmd::NewTab))).clicked() {
                    let i = self.active_panel;
                    self.tabs[i].open(&mut self.panels[i], my_pc());
                    ui.close();
                }
                if ui.add(egui::Button::new(tr("탭 닫기", "Close tab")).shortcut_text(self.keys.label(keymap::Cmd::CloseTab))).clicked() {
                    let i = self.active_panel;
                    let current = self.tabs[i].active;
                    self.tabs[i].close(&mut self.panels[i], current);
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("내 PC로 이동", "Go to This PC")).clicked() {
                    let i = self.active_panel;
                    self.panels[i].go_to(&my_pc());
                    ui.close();
                }
                if ui.button(tr("새로고침", "Refresh")).clicked() {
                    let i = self.active_panel;
                    self.panels[i].refresh();
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("끝내기", "Exit")).clicked() {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(tr("편집", "Edit"), |ui| {
                for (cmd, label, key) in [
                    (EditCmd::Copy, tr("복사", "Copy"), "Ctrl+C"),
                    (EditCmd::Cut, tr("잘라내기", "Cut"), "Ctrl+X"),
                    (EditCmd::Paste, tr("붙여넣기", "Paste"), "Ctrl+V"),
                ] {
                    let on = self.edit_enabled(cmd);
                    if ui.add_enabled(on, egui::Button::new(label).shortcut_text(key)).clicked() {
                        self.run_edit(ctx, cmd);
                        ui.close();
                    }
                }
                ui.separator();
                for (cmd, label, key) in [
                    (EditCmd::Rename, tr("이름 변경", "Rename"), self.keys.label(keymap::Cmd::Rename)),
                    (EditCmd::Delete, tr("삭제", "Delete"), self.keys.label(keymap::Cmd::Delete)),
                    (EditCmd::SelectAll, tr("모두 선택", "Select all"), self.keys.label(keymap::Cmd::SelectAll)),
                ] {
                    let on = self.edit_enabled(cmd);
                    if ui.add_enabled(on, egui::Button::new(label).shortcut_text(key)).clicked() {
                        self.run_edit(ctx, cmd);
                        ui.close();
                    }
                }
                ui.separator();
                let targets = self.selection_paths();
                let to_panel = !targets.is_empty() && self.panel_count > 1;
                ui.horizontal(|ui| {
                    ui.label(tr("대상 패널", "Target panel"));
                    egui::ComboBox::from_id_salt("target_panel")
                        .selected_text(tf!("패널 {}", "Panel {}", self.target_panel + 1))
                        .show_ui(ui, |ui| {
                            for i in 0..self.panel_count {
                                ui.selectable_value(&mut self.target_panel, i, tf!("패널 {}", "Panel {}", i + 1));
                            }
                        });
                });
                if ui.add_enabled(to_panel, egui::Button::new(tr("대상 패널로 복사", "Copy to target panel"))).clicked() {
                    let dest = self.panels[self.target_panel].current_dir.clone();
                    self.do_copy_to(dest);
                    ui.close();
                }
                if ui.add_enabled(to_panel, egui::Button::new(tr("대상 패널로 이동", "Move to target panel"))).clicked() {
                    let dest = self.panels[self.target_panel].current_dir.clone();
                    self.do_move_to(dest);
                    ui.close();
                }
                if ui.add_enabled(!targets.is_empty(), egui::Button::new(tr("폴더를 골라 복사…", "Copy to folder…"))).clicked() {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.do_copy_to(folder);
                    }
                }
                if ui.add_enabled(!targets.is_empty(), egui::Button::new(tr("폴더를 골라 이동…", "Move to folder…"))).clicked() {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.do_move_to(folder);
                    }
                }
                ui.separator();
                if ui.add_enabled(!self.undo_stack.is_empty(), egui::Button::new(tr("되돌리기", "Undo")).shortcut_text("Ctrl+Z")).clicked() {
                    self.undo();
                    ui.close();
                }
            });
            ui.menu_button(tr("보기", "View"), |ui| {
                ui.label(tr("미리보기", "Preview"));
                ui.horizontal(|ui| {
                    for (label, value) in [(tr("오른쪽", "Right"), PreviewPos::Right), (tr("아래", "Bottom"), PreviewPos::Bottom), (tr("끔", "Off"), PreviewPos::Off)] {
                        if ui.selectable_label(self.preview_pos == value, label).clicked() {
                            self.set_preview_pos(value);
                        }
                    }
                });
                if self.panel_count >= 2 {
                    let mut on = self.compare;
                    if ui.checkbox(&mut on, tr("좌우 비교", "Side-by-side compare")).changed() {
                        self.set_compare(on);
                    }
                }
                ui.separator();
                ui.label(tr("정렬 (사용 중인 패널)", "Sort (active panel)"));
                let ap = self.active_panel.min(self.panels.len() - 1);
                for (k, name) in [
                    (panel::SortKey::Name, tr("이름", "Name")),
                    (panel::SortKey::Size, tr("크기", "Size")),
                    (panel::SortKey::Date, tr("수정일", "Modified")),
                    (panel::SortKey::Kind, tr("종류", "Type")),
                ] {
                    let mark = self.panels[ap].sort_mark(k);
                    let cur = mark.is_some();
                    let text = match mark {
                        Some(asc) => format!("{name} {}", if asc { "▲" } else { "▼" }),
                        None => name.to_string(),
                    };
                    if ui.selectable_label(cur, text).clicked() {
                        self.panels[ap].set_sort(k);
                    }
                }
                ui.separator();
                let mut th = self.panels[ap].thumbs;
                if ui.checkbox(&mut th, tr("썸네일 보기 (이 폴더는 기억)", "Thumbnails (remembered per folder)")).changed() {
                    self.set_thumbs(ap, th);
                }
                let mut hidden = self.show_hidden;
                if ui.checkbox(&mut hidden, tr("숨김·시스템 파일 보기", "Show hidden and system files")).changed() {
                    self.set_show_hidden(hidden);
                }
                ui.label(tf!("목록 크기 {:.0}%  (Ctrl+휠)", "List size {:.0}%  (Ctrl+wheel)", self.row_scale * 100.0));
                ui.horizontal(|ui| {
                    for (label, v) in [(tr("작게", "Small"), 0.85_f32), (tr("보통", "Normal"), 1.0), (tr("크게", "Large"), 1.5), (tr("아주 크게", "Extra large"), 2.1)] {
                        if ui.selectable_label((self.row_scale - v).abs() < 0.01, label).clicked() {
                            self.row_scale = v;
                        }
                    }
                });
                ui.separator();
                ui.label(tr("화면 분할", "Split view"));
                ui.horizontal(|ui| {
                    for n in 1..=4 {
                        if ui.selectable_label(self.panel_count == n, n.to_string()).clicked() {
                            self.set_panel_count(n);
                        }
                    }
                });
            });
            ui.menu_button(tr("설정", "Settings"), |ui| {
                if ui.add(egui::Button::new(tr("설정 열기…", "Open settings…")).shortcut_text(self.keys.label(keymap::Cmd::Settings))).clicked() {
                    self.show_settings = true;
                    ui.close();
                }
                if ui.button(tr("검색 범위·제외 폴더…", "Search scope and excluded folders…")).clicked() {
                    self.show_settings = true;
                    self.settings_tab = SettingsTab::Search;
                    ui.close();
                }
            });
            ui.menu_button(tr("도움말", "Help"), |ui| {
                if ui.button(tr("사용 방법", "How to use")).clicked() {
                    self.open_info(InfoWindow::Help);
                    ui.close();
                }
                if ui.button(tr("업데이트 확인", "Check for updates")).clicked() {
                    self.open_info(InfoWindow::Update);
                    self.check_for_update(ui.ctx());
                    ui.close();
                }
                if ui.button(tr("프로그램 정보", "About")).clicked() {
                    self.open_info(InfoWindow::About);
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(version) = self.auto_check.notice(env!("CARGO_PKG_VERSION")).map(str::to_string) {
                    let text = egui::RichText::new(tf!("새 버전 {version}", "New version {version}"; version)).color(ui.visuals().warn_fg_color);
                    if ui.button(text).on_hover_text(tr("눌러서 업데이트", "Click to update")).clicked() {
                        self.open_update_notice(version);
                    }
                }
                if let Some(cb) = &self.clipboard {
                    let kind = match cb.kind {
                        ClipboardKind::Copy => tr("복사", "Copy"),
                        ClipboardKind::Cut => tr("잘라내기", "Cut"),
                    };
                    ui.label(egui::RichText::new(tf!("클립보드({kind}) {}개", "Clipboard ({kind}) {}", cb.srcs.len(); kind)).weak());
                }
            });
        });
    }
}
