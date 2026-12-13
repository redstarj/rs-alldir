//! 일괄 이름 변경 창과 되돌리기.

use crate::app::transfer::Undo;
use crate::batch_rename::{self, Rules};
use crate::lang::tr;
use crate::*;

/// 열려 있는 일괄 이름 변경.
pub(crate) struct Batch {
    pub items: Vec<PathBuf>,
    pub rules: Rules,
}

impl App {
    pub(crate) fn open_batch_rename(&mut self, mut items: Vec<PathBuf>) {
        if items.iter().any(|p| crate::archive::split(p).is_some()) {
            self.fileop_msg = Some(tr("압축 파일 안의 이름은 바꿀 수 없습니다.", "Names inside an archive cannot be changed.").to_string());
            return;
        }
        // 고른 순서가 아니라 화면에 보이는 순서로 번호를 매긴다.
        let entries = &self.panels[self.active_panel].entries;
        items.sort_by_key(|p| entries.iter().position(|e| &e.path == p));
        self.batch = Some(Batch { items, rules: Rules::default() });
    }

    /// 창의 "바꾸기".
    pub(crate) fn apply_batch(&mut self) {
        let Some(batch) = &self.batch else { return };
        let planned = batch_rename::plan(&batch.items, &batch.rules);
        if planned.iter().any(|p| p.problem.is_some()) {
            return;
        }
        let pairs: Vec<_> = planned.into_iter().map(|p| (p.from, p.to)).collect();
        match batch_rename::apply(&pairs) {
            Ok(done) => {
                self.batch = None;
                self.fileop_msg = Some(tf!("이름을 바꿨습니다: {}개 (Ctrl+Z로 되돌리기)", "Renamed {} item(s) (Ctrl+Z to undo)", done.len()));
                self.after_renames(&done);
                self.push_undo(Undo::Rename(done));
            }
            Err(e) => self.fileop_msg = Some(e),
        }
    }

    pub(crate) fn undo_rename(&mut self, pairs: Vec<(PathBuf, PathBuf)>) {
        let back: Vec<_> = pairs.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        match batch_rename::apply(&back) {
            Ok(done) => {
                self.fileop_msg = Some(tf!("이름을 되돌렸습니다: {}개", "Restored {} name(s)", done.len()));
                self.after_renames(&done);
            }
            Err(e) => {
                self.push_undo(Undo::Rename(pairs));
                self.fileop_msg = Some(e);
            }
        }
    }

    fn after_renames(&mut self, done: &[(PathBuf, PathBuf)]) {
        // 이름이 서로 옮겨 간 경우가 있으므로 먼저 모두 빼고 다시 넣는다.
        for (from, _) in done {
            self.update_index_remove(from);
        }
        for (_, to) in done {
            self.update_index_add(to);
        }
        let old: Vec<PathBuf> = done.iter().map(|(a, _)| a.clone()).collect();
        self.clear_selection_paths(&old);
        self.refresh_all_panels();
    }

    pub(crate) fn batch_window(&mut self, ctx: &egui::Context) {
        let Some(batch) = &mut self.batch else { return };
        let mut run = false;
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(tr("여러 파일 이름 바꾸기", "Rename multiple files"))
            .id(egui::Id::new("batch_rename_window"))
            .collapsible(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                let rules = &mut batch.rules;
                egui::Grid::new("batch_rules").num_columns(2).show(ui, |ui| {
                    ui.label(tr("새 이름", "New name"));
                    ui.add(egui::TextEdit::singleline(&mut rules.pattern).desired_width(320.0));
                    ui.end_row();
                    ui.label("");
                    ui.weak(tr("{이름} 원래 이름 · {번호} 순번 · {날짜} 수정일. 확장자는 그대로", "{name} old name · {n} number · {date} modified. Extension is kept"));
                    ui.end_row();
                    ui.label(tr("이름에서 찾기", "Find in name"));
                    ui.add(egui::TextEdit::singleline(&mut rules.find).desired_width(320.0));
                    ui.end_row();
                    ui.label(tr("바꿀 말", "Replace with"));
                    ui.add(egui::TextEdit::singleline(&mut rules.replace).desired_width(320.0));
                    ui.end_row();
                    ui.label(tr("번호 시작 · 자릿수", "Number start · digits"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut rules.start).range(0..=1_000_000));
                        ui.add(egui::DragValue::new(&mut rules.digits).range(1..=8));
                    });
                    ui.end_row();
                });
                ui.separator();
                let planned = batch_rename::plan(&batch.items, &batch.rules);
                let problems = planned.iter().filter(|p| p.problem.is_some()).count();
                let row = ui.text_style_height(&egui::TextStyle::Body);
                egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show_rows(ui, row, planned.len(), |ui, range| {
                    let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    for p in &planned[range] {
                        ui.horizontal(|ui| {
                            ui.label(name(&p.from));
                            ui.weak("→");
                            match &p.problem {
                                Some(why) => ui.colored_label(ui.visuals().error_fg_color, format!("{}  ({why})", name(&p.to))),
                                None => ui.label(name(&p.to)),
                            };
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(problems == 0, egui::Button::new(tr("바꾸기", "Rename"))).clicked() {
                        run = true;
                    }
                    if ui.button(tr("취소", "Cancel")).clicked() {
                        close = true;
                    }
                    ui.weak(if problems == 0 { tf!("{}개", "{} item(s)", planned.len()) } else { tf!("바꿀 수 없는 이름 {problems}개", "{problems} name(s) cannot be used"; problems) });
                });
            });
        if run {
            self.apply_batch();
        } else if close {
            self.batch = None;
        }
    }
}
