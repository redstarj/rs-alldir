//! 검색 창과 빠른 검색.

use crate::lang::tr;
use crate::*;

impl App {
    pub(crate) fn open_find(&mut self) {
        self.find.open = true;
        self.find.focus = true;
        if self.find.view.0 == 0.0 {
            self.find.view = (1.0, 28.0, 0.0);
        }
    }

    /// 검색 창 결과를 다시 만든다. 크기·날짜는 색인에 있는 값을 써서 디스크를 읽지 않는다.
    pub(crate) fn refresh_find(&mut self) {
        self.find.key = (self.find.query.clone(), self.index.len());
        let q = search::Query::new(&self.find.query);
        let mut out = Vec::new();
        if !q.is_empty() {
            for item in self.index.items() {
                if out.len() >= FIND_LIMIT {
                    break;
                }
                if item.name().is_some_and(|n| q.matches(n)) {
                    out.push((item.path(), item.size(), item.secs()));
                }
            }
        }
        self.find.results = out;
        self.sort_find();
        self.find.sel = 0;
    }

    pub(crate) fn sort_find(&mut self) {
        let Some((key, asc)) = self.find.sort else { return };
        let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        self.find.results.sort_by(|a, b| {
            let o = match key {
                panel::SortKey::Name => name(&a.0).cmp(&name(&b.0)),
                panel::SortKey::Size => a.1.cmp(&b.1),
                panel::SortKey::Date => a.2.cmp(&b.2),
                // 여기서 Kind 자리는 "폴더" 열이다.
                panel::SortKey::Kind => a.0.parent().cmp(&b.0.parent()),
            };
            if asc { o } else { o.reverse() }
        });
    }

    pub(crate) fn set_find_sort(&mut self, key: panel::SortKey) {
        let asc = !matches!(self.find.sort, Some((k, true)) if k == key);
        self.find.sort = Some((key, asc));
        self.sort_find();
    }

    /// 검색 창에서 고른 것을 탐색기에서 연다 (검색 창은 그대로 둔다).
    pub(crate) fn find_jump(&mut self, ctx: &egui::Context, i: usize) {
        if let Some(path) = self.find.results.get(i).map(|r| r.0.clone()) {
            if self.search_only {
                self.find.open = false;
                self.leave_search_only(ctx);
            }
            self.open_search_result(path);
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
    }

    pub(crate) fn find_pick(&mut self, i: usize) {
        self.find.sel = i;
        if let Some(p) = self.find.results.get(i).map(|r| r.0.clone()) {
            if p.is_file() {
                self.select_file(p);
            }
        }
    }

    pub(crate) fn show_find_window(&mut self, ctx: &egui::Context) {
        if !self.find.open {
            return;
        }
        let builder = egui::ViewportBuilder::default()
            .with_title(tr("검색 — R.S AllDir", "Search — R.S AllDir"))
            .with_inner_size([1040.0, 640.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("find_window"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new(tr("검색", "Search"))
                    .id(egui::Id::new("find_window"))
                    .open(&mut open)
                    .default_size([1000.0, 560.0])
                    .show(ctx, |ui| self.find_ui(ui));
                self.find.open &= open;
            } else {
                egui::CentralPanel::default().show(ctx, |ui| self.find_ui(ui));
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.find.open = false;
                }
            }
        });
    }

    pub(crate) fn find_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let none = egui::Modifiers::NONE;
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::Enter),
                i.consume_key(none, egui::Key::Escape),
            )
        });
        if esc {
            self.find.open = false;
            return;
        }
        let mut jump = None;
        ui.horizontal(|ui| {
            ui.label("🔍");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.find.query)
                    .hint_text(tr("이름, *.pdf, ext:jpg;png", "name, *.pdf, ext:jpg;png"))
                    .desired_width(360.0),
            );
            self.find_box_id = Some(resp.id);
            if std::mem::take(&mut self.find.focus) {
                resp.request_focus();
            }
            let n = self.find.results.len();
            let more = if n >= FIND_LIMIT { tr(" 이상", "+") } else { "" };
            ui.label(tf!("{n}개{more}", "{n}{more} items"; n, more));
            let has = self.find.results.get(self.find.sel).is_some();
            if ui.add_enabled(has, egui::Button::new(tr("폴더로 이동", "Go to folder"))).clicked() {
                jump = Some(self.find.sel);
            }
            if ui.add_enabled(has, egui::Button::new(tr("열기", "Open"))).clicked() {
                if let Some(p) = self.find.results.get(self.find.sel).map(|r| r.0.clone()) {
                    self.open_file(p);
                }
            }
        });
        if self.find.key != (self.find.query.clone(), self.index.len()) {
            self.refresh_find();
        }
        if (up || down) && !self.find.results.is_empty() {
            let last = self.find.results.len() - 1;
            let next = if down { (self.find.sel + 1).min(last) } else { self.find.sel.saturating_sub(1) };
            self.find.scroll = true;
            self.find_pick(next);
        }
        if enter && !self.find.results.is_empty() {
            jump = Some(self.find.sel);
        }
        ui.separator();
        if !self.index_on {
            ui.label(tr("색인이 꺼져 있습니다. 설정 → 검색에서 켜면 검색할 수 있습니다.", "The index is off. Turn it on in Settings → Search to search."));
            return;
        }

        egui::SidePanel::right("find_preview")
            .resizable(true)
            .default_width(380.0)
            .width_range(240.0..=640.0)
            .show_inside(ui, |ui| {
                // 내용이 패널 크기를 바꾸지 못하게 자식 영역에 그린다 (preview_panel_body 참고).
                let rect = ui.available_rect_before_wrap();
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                child.set_clip_rect(rect.intersect(ui.clip_rect()));
                let mut view = self.find.view;
                let swap = |app: &mut App, v: &mut (f32, f32, f32)| {
                    std::mem::swap(&mut app.shown_scale, &mut v.0);
                    std::mem::swap(&mut app.info_h, &mut v.1);
                    std::mem::swap(&mut app.last_preview_h, &mut v.2);
                };
                swap(self, &mut view);
                egui::ScrollArea::vertical()
                    .id_salt("find_preview_scroll")
                    .auto_shrink(false)
                    .show(&mut child, |ui| self.preview_ui(ui, tr("미리보기", "Preview")));
                swap(self, &mut view);
                self.find.view = view;
                ui.allocate_rect(rect, egui::Sense::hover());
            });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            if let Some(i) = self.find_table(ui) {
                jump = Some(i);
            }
        });
        if let Some(i) = jump {
            self.find_jump(&ctx, i);
        }
    }

    /// 결과 표. 두 번 누른 줄을 돌려준다.
    pub(crate) fn find_table(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let width = ui.available_width();
        let (size_w, date_w) = (80.0, 130.0);
        let name_w = ((width - size_w - date_w) * 0.4).max(120.0);
        let dir_w = (width - size_w - date_w - name_w - 12.0).max(80.0);
        let columns = [
            (panel::SortKey::Name, tr("이름", "Name"), name_w),
            (panel::SortKey::Kind, tr("폴더", "Folder"), dir_w),
            (panel::SortKey::Size, tr("크기", "Size"), size_w),
            (panel::SortKey::Date, tr("수정일", "Modified"), date_w),
        ];
        let mut sort = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (key, text, w) in columns {
                let mark = match self.find.sort {
                    Some((k, asc)) if k == key => if asc { " ▲" } else { " ▼" },
                    _ => "",
                };
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::click());
                ui.painter_at(rect).text(
                    rect.left_center() + egui::vec2(4.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{text}{mark}"),
                    egui::TextStyle::Small.resolve(ui.style()),
                    ui.visuals().weak_text_color(),
                );
                if resp.clicked() {
                    sort = Some(key);
                }
            }
        });
        if let Some(key) = sort {
            self.set_find_sort(key);
        }
        let row_h = 22.0;
        let step = row_h + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical().id_salt("find_results").auto_shrink(false);
        if std::mem::take(&mut self.find.scroll) {
            // 방향키로 고른 줄이 보이게 한다.
            let view = ui.available_height();
            area = area.vertical_scroll_offset((self.find.sel as f32 * step - view / 2.0).max(0.0));
        }
        let mut picked = None;
        let mut jump = None;
        area.show_rows(ui, row_h, self.find.results.len(), |ui, range| {
            for i in range {
                let (path, len, secs) = &self.find.results[i];
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::click());
                if i == self.find.sel {
                    ui.painter().rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                }
                let color = if i == self.find.sel { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                let date = chrono::DateTime::from_timestamp(*secs as i64, 0)
                    .filter(|_| *secs > 0)
                    .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default();
                let cells = [
                    path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    path.parent().map(display_path).unwrap_or_default(),
                    human_size(*len),
                    date,
                ];
                let mut x = rect.left();
                for ((_, _, w), text) in columns.iter().zip(cells) {
                    let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w - 6.0, row_h));
                    ui.painter_at(cell).text(
                        cell.left_center() + egui::vec2(4.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::TextStyle::Body.resolve(ui.style()),
                        color,
                    );
                    x += *w;
                }
                if resp.double_clicked() {
                    jump = Some(i);
                } else if resp.clicked() {
                    picked = Some(i);
                }
            }
        });
        if let Some(i) = picked {
            self.find_pick(i);
        }
        jump
    }

    /// 검색 결과로 간다: 사용 중인 패널이 그 폴더로 이동하고 파일을 고른다.
    pub(crate) fn open_search_result(&mut self, path: PathBuf) {
        let idx = self.active_panel.min(self.panel_count.saturating_sub(1));
        self.active_panel = idx;
        for p in self.panels.iter_mut() {
            p.clear_selection();
        }
        if path.is_dir() {
            self.panels[idx].go_to(&path);
        } else {
            if let Some(parent) = path.parent() {
                self.panels[idx].go_to(parent);
            }
            self.panels[idx].follow(&path);
            self.select_file(path);
        }
    }

    /// 빠른 검색의 키 처리: ↑↓ 고르기(미리보기가 따라온다), Enter 이동, Esc 닫기.
    pub(crate) fn quick_search_keys(&mut self, ctx: &egui::Context) {
        if self.keys.take(ctx, keymap::Cmd::QuickSearch) {
            self.search_open = true;
            self.search_focus = true;
        }
        if !self.search_open {
            return;
        }
        let none = egui::Modifiers::NONE;
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::Enter),
                i.consume_key(none, egui::Key::Escape),
            )
        });
        let last = self.cached_results.len().saturating_sub(1);
        if up || down {
            self.search_sel = if down { (self.search_sel + 1).min(last) } else { self.search_sel.saturating_sub(1) };
            self.search_scroll = true;
            if let Some(p) = self.cached_results.get(self.search_sel).cloned() {
                if p.is_file() {
                    self.select_file(p);
                }
            }
        }
        if enter {
            if let Some(p) = self.cached_results.get(self.search_sel).cloned() {
                self.close_quick_search(ctx);
                self.open_search_result(p);
            }
        }
        if esc {
            self.close_quick_search(ctx);
        }
    }

    pub(crate) fn close_quick_search(&mut self, ctx: &egui::Context) {
        self.search_open = false;
        if let Some(id) = self.search_box_id {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// 검색창 아래에 겹쳐 뜨는 결과 목록 (패널을 밀지 않는다).
    pub(crate) fn quick_search_ui(&mut self, ctx: &egui::Context, anchor: egui::Rect) {
        if !self.search_open || self.query.trim().is_empty() {
            return;
        }
        let mut picked: Option<PathBuf> = None;
        let width = anchor.width().max(620.0).min(ctx.screen_rect().width() - anchor.left() - 12.0);
        let area = egui::Area::new(egui::Id::new("quick_search"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    if !self.index_on {
                        ui.label(tr("색인이 꺼져 있습니다. 설정 → 검색에서 켜세요.", "The index is off. Turn it on in Settings → Search."));
                        return;
                    }
                    let n = self.cached_results.len();
                    ui.label(egui::RichText::new(tf!("{n}개 (최대 200개) · ↑↓ 고르기 · Enter 이동 · Esc 닫기", "{n} items (max 200) · ↑↓ select · Enter go · Esc close"; n)).weak().small());
                    egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (i, p) in self.cached_results.iter().enumerate() {
                            let name = p.file_name().unwrap_or_default().to_string_lossy();
                            let dir = p.parent().map(display_path).unwrap_or_default();
                            let resp = ui
                                .horizontal(|ui| {
                                    let r = ui.selectable_label(i == self.search_sel, name);
                                    ui.add(egui::Label::new(egui::RichText::new(dir).weak().small()).truncate());
                                    r
                                })
                                .inner;
                            if i == self.search_sel && self.search_scroll {
                                resp.scroll_to_me(None);
                            }
                            if resp.clicked() {
                                picked = Some(p.clone());
                            }
                        }
                    });
                });
            });
        self.search_scroll = false;
        if let Some(p) = picked {
            self.close_quick_search(ctx);
            self.open_search_result(p);
            return;
        }
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
        if outside {
            self.search_open = false;
        }
    }
}
