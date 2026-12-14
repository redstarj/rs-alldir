//! 패널: 탭, 주소줄, 목록, 끌어다 놓기.

use crate::lang::tr;
use crate::app::transfer::Purpose;
use crate::ops::Kind;
use crate::panel::PcSort;
use crate::app::context_menu::{folder_menu, item_menu, ItemMenu, MenuCmd};
use crate::*;

/// "내 PC" 열이 오른쪽에서 차지하는 폭: 전부 / 종류 없이 / 사용 가능만.
const PC_COLS: f32 = 270.0;
const PC_COLS_NO_KIND: f32 = 170.0;
const PC_COLS_FREE: f32 = 80.0;

/// 이름 열에 남겨 둘 최소 폭.
const PC_NAME_MIN: f32 = 110.0;

/// 패널이 좁으면 "종류", 그다음 "전체 크기" 열을 감춘다. 돌려주는 값은 열이 차지하는 폭.
fn pc_cols(width: f32) -> f32 {
    [PC_COLS, PC_COLS_NO_KIND].into_iter().find(|cols| width - cols >= PC_NAME_MIN).unwrap_or(PC_COLS_FREE)
}

/// 썸네일 보기에서 한 줄의 기본 높이.
pub(crate) const THUMB_ROW_H: f32 = 64.0;

pub(crate) const SIZE_COL: f32 = 62.0;

pub(crate) const DATE_COL: f32 = 112.0;

/// 이름 앞의 아이콘 자리.
pub(crate) const ICON_W: f32 = 26.0;

pub(crate) const ROW_HEIGHT: f32 = 24.0;

/// 폴더 이름 색 (테마에 맞춘 호박색).
pub(crate) fn folder_color(visuals: &egui::Visuals) -> egui::Color32 {
    if visuals.dark_mode {
        egui::Color32::from_rgb(240, 190, 90)
    } else {
        egui::Color32::from_rgb(170, 110, 10)
    }
}

/// 패널 목록의 한 줄 (이름 부분). 클릭과 드래그를 모두 감지한다.
/// 목록 확대 배율 (Ctrl+휠). 1.0이 기본.
pub(crate) fn row_scale(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new("row_scale"))).unwrap_or(1.0)
}

pub(crate) fn entry_row(ui: &mut egui::Ui, is_sel: bool, label: String, reserved: f32) -> egui::Response {
    let s = row_scale(ui.ctx());
    let thumb_h: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("thumb_row_h"))).unwrap_or(0.0);
    let row_h = if thumb_h > 0.0 { thumb_h } else { ROW_HEIGHT * s };
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_h),
        egui::Sense::click_and_drag(),
    );
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        if is_sel {
            ui.painter().rect_filled(rect, 4.0, v.selection.bg_fill);
        } else if resp.hovered() {
            // 마우스를 올린 행은 '선택'과 헷갈리지 않게 가는 테두리만 그린다.
            // (휠로 스크롤하면 마우스 자리에 고정된 채 목록이 지나가기 때문이다.)
            ui.painter().rect_stroke(
                rect.shrink(0.5),
                4.0,
                egui::Stroke::new(1.0_f32, v.selection.bg_fill.gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
        }
        let color = if is_sel { v.selection.stroke.color } else { v.text_color() };
        let name_clip = rect.with_max_x((rect.right() - reserved).max(rect.left() + 40.0));
        ui.painter().with_clip_rect(name_clip).text(
            rect.left_center() + egui::vec2(if thumb_h > 0.0 { thumb_h + 6.0 } else { ICON_W * s }, 0.0),
            egui::Align2::LEFT_CENTER,
            label,
            scaled_font(ui, egui::TextStyle::Body, s),
            color,
        );
    }
    resp
}

/// 파일 종류별 아이콘 색 (테마에 맞춰 밝기를 고른다).
pub(crate) fn icon_color(visuals: &egui::Visuals, entry: &panel::Entry) -> egui::Color32 {
    use egui::Color32 as C;
    let dark = visuals.dark_mode;
    if entry.is_dir {
        return folder_color(visuals);
    }
    let ext = entry.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "pdf" => if dark { C::from_rgb(235, 100, 100) } else { C::from_rgb(190, 40, 40) },
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" => {
            if dark { C::from_rgb(110, 200, 170) } else { C::from_rgb(20, 130, 100) }
        }
        "zip" | "7z" | "rar" | "tar" | "gz" => if dark { C::from_rgb(190, 150, 230) } else { C::from_rgb(110, 70, 170) },
        _ => visuals.weak_text_color(),
    }
}

/// 이름 앞에 폴더/문서 모양 아이콘을 직접 그린다 (글꼴에 없는 이모지를 쓰지 않는다).
/// "내 PC"의 구역 제목 줄 ("폴더(6)" + 이어지는 가는 선).
pub(crate) fn scaled_font(ui: &egui::Ui, style: egui::TextStyle, s: f32) -> egui::FontId {
    let mut f = style.resolve(ui.style());
    f.size *= s;
    f
}

/// 탭 앞의 패널 번호. 사용 중인 패널은 강조색으로 채운다.
pub(crate) fn panel_badge(ui: &mut egui::Ui, number: usize, active: bool) {
    let side = ui.spacing().interact_size.y;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let v = ui.visuals();
    let text = if active {
        ui.painter().rect_filled(rect, 5.0, v.selection.bg_fill);
        v.selection.stroke.color
    } else {
        ui.painter().rect_stroke(rect.shrink(0.5), 5.0, v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
        v.weak_text_color()
    };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, number, egui::TextStyle::Button.resolve(ui.style()), text);
    resp.on_hover_text(if active { tr("사용 중인 패널", "Active panel") } else { tr("패널 번호", "Panel number") });
}

pub(crate) fn paint_section_header(ui: &mut egui::Ui, text: &str) {
    let s = row_scale(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT * s), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let color = ui.visuals().strong_text_color();
    let galley = ui.painter().layout_no_wrap(text.to_string(), scaled_font(ui, egui::TextStyle::Body, s), color);
    let w = galley.size().x;
    let top_left = egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(top_left, galley, color);
    let y = rect.center().y;
    ui.painter().line_segment(
        [egui::pos2(rect.left() + 6.0 + w + 8.0, y), egui::pos2(rect.right() - 6.0, y)],
        egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
}

pub(crate) fn paint_icon(painter: &egui::Painter, row: egui::Rect, entry: &panel::Entry, is_sel: bool) {
    let s = row_scale(painter.ctx());
    paint_icon_at(painter, egui::pos2(row.left() + 13.0 * s, row.center().y), s, entry, is_sel);
}

pub(crate) fn paint_icon_at(painter: &egui::Painter, center: egui::Pos2, s: f32, entry: &panel::Entry, is_sel: bool) {
    let kind = if matches!(entry.pc, Some(panel::PcRow::Item { is_drive: true, .. })) {
        winicons::Kind::Drive
    } else if entry.is_dir {
        winicons::Kind::Folder
    } else {
        winicons::Kind::File(entry.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default())
    };
    if let Some(tex) = winicons::texture(painter.ctx(), kind) {
        let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(18.0 * s));
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
        return;
    }
    let c = painter.ctx().style().visuals.clone();
    let v = |x: f32, y: f32| egui::vec2(x * s, y * s);
    if matches!(entry.pc, Some(panel::PcRow::Item { is_drive: true, .. })) {
        // 드라이브: 납작한 디스크 상자 + 작은 표시등
        let color = if is_sel { c.selection.stroke.color } else { c.weak_text_color() };
        let body = egui::Rect::from_center_size(center, v(17.0, 9.0));
        painter.rect_filled(body, 2.0, color);
        painter.circle_filled(body.right_center() - v(3.5, 0.0), 1.4 * s, c.selection.bg_fill);
        return;
    }
    let color = if is_sel { c.selection.stroke.color } else { icon_color(&c, entry) };
    if entry.is_dir {
        let body = egui::Rect::from_center_size(center + v(0.0, 1.5), v(15.0, 10.0));
        let tab = egui::Rect::from_min_size(body.left_top() - v(0.0, 2.5), v(6.0, 3.0));
        painter.rect_filled(tab, 1.0, color);
        painter.rect_filled(body, 2.0, color);
    } else {
        let page = egui::Rect::from_center_size(center, v(11.0, 14.0));
        painter.rect_stroke(page, 2.0, egui::Stroke::new(1.5_f32 * s, color), egui::StrokeKind::Inside);
        for dy in [-2.5_f32, 0.5, 3.5] {
            painter.line_segment(
                [egui::pos2(page.left() + 2.5 * s, center.y + dy * s), egui::pos2(page.right() - 2.5 * s, center.y + dy * s)],
                egui::Stroke::new(1.0_f32, color),
            );
        }
    }
}

/// 목록 행의 오른쪽 열(크기, 수정일)과 줄무늬를 그린다.
pub(crate) fn paint_row_columns(
    ui: &egui::Ui,
    resp: &egui::Response,
    row_no: usize,
    is_sel: bool,
    entry: &panel::Entry,
) {
    if !ui.is_rect_visible(resp.rect) {
        return;
    }
    let v = ui.visuals();
    if row_no % 2 == 1 && !is_sel && !resp.hovered() {
        ui.painter().rect_filled(resp.rect, 4.0, v.faint_bg_color);
    }
    let weak = if is_sel { v.selection.stroke.color } else { v.weak_text_color() };
    let font = scaled_font(ui, egui::TextStyle::Small, row_scale(ui.ctx()));
    let right = resp.rect.right() - 8.0;
    if let Some(panel::PcRow::Item { kind, total, free, .. }) = &entry.pc {
        let y = resp.rect.center().y;
        let size = |b: &Option<u64>| b.map(human_size).unwrap_or_default();
        let cols = pc_cols(resp.rect.width());
        if cols >= PC_COLS {
            ui.painter().text(egui::pos2(resp.rect.right() - PC_COLS + 8.0, y), egui::Align2::LEFT_CENTER, kind, font.clone(), weak);
        }
        if cols >= PC_COLS_NO_KIND {
            ui.painter().text(egui::pos2(right - 90.0, y), egui::Align2::RIGHT_CENTER, size(total), font.clone(), weak);
        }
        ui.painter().text(egui::pos2(right, y), egui::Align2::RIGHT_CENTER, size(free), font, weak);
        paint_icon(ui.painter(), resp.rect, entry, is_sel);
        return;
    }
    if !entry.is_dir {
        ui.painter().text(
            egui::pos2(right - DATE_COL, resp.rect.center().y),
            egui::Align2::RIGHT_CENTER,
            human_size(entry.size),
            font.clone(),
            weak,
        );
    }
    if let Some(m) = &entry.modified {
        ui.painter().text(
            egui::pos2(right, resp.rect.center().y),
            egui::Align2::RIGHT_CENTER,
            m,
            font,
            weak,
        );
    }
    let thumb_h: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("thumb_row_h"))).unwrap_or(0.0);
    if thumb_h > 0.0 && is_image_path(&entry.path) {
        return; // 아이콘 자리에 썸네일을 그린다
    }
    if thumb_h > 0.0 {
        let center = egui::pos2(resp.rect.left() + thumb_h / 2.0, resp.rect.center().y);
        paint_icon_at(ui.painter(), center, thumb_h / 26.0, entry, is_sel);
        return;
    }
    paint_icon(ui.painter(), resp.rect, entry, is_sel);
}

/// 주소창·드라이브 선택 목록에 보여줄 곳: 내 PC, 기본 폴더, 드라이브.
/// 클라우드 동기화 폴더 감지 (OneDrive/Dropbox/Google Drive 데스크톱 앱 폴더).
pub(crate) fn cloud_places() -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let home = dirs::home_dir().unwrap_or_default();
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    if let Some(p) = std::env::var_os("OneDrive") {
        candidates.push(("OneDrive".into(), PathBuf::from(p)));
    }
    candidates.push(("OneDrive".into(), home.join("OneDrive")));
    candidates.push(("Dropbox".into(), home.join("Dropbox")));
    candidates.push(("Google Drive".into(), home.join("Google Drive")));
    // Google Drive는 드라이브 문자(G:)로 붙는 경우가 많다.
    for letter in ['G', 'H', 'I'] {
        candidates.push(("Google Drive".into(), PathBuf::from(format!("{letter}:\\"))));
    }
    for (name, path) in candidates {
        if path.is_dir() && !v.iter().any(|(n, _)| n == &name) {
            // Google Drive 드라이브 문자는 내 드라이브 폴더가 있을 때만 인정한다.
            if name == "Google Drive" && path.to_string_lossy().len() <= 3
                && !path.join("내 드라이브").is_dir() && !path.join("My Drive").is_dir() {
                continue;
            }
            v.push((name, path));
        }
    }
    v
}

pub(crate) fn quick_places() -> Vec<(String, PathBuf)> {
    let mut v = vec![(tr("내 PC", "This PC").to_string(), my_pc())];
    v.extend(cloud_places());
    v.extend(mypc::known_folders());
    v.extend(mypc::drives().into_iter().map(|d| (d.display_name(), d.root)));
    v
}

/// 열 머리글이 가리키는 정렬 열.
#[derive(Clone, Copy)]
enum Column {
    Pc(PcSort),
    Folder(panel::SortKey),
}

impl App {
    /// 목록에서 이 줄을 선택 색으로 칠할지.
    pub(crate) fn row_highlighted(&self, idx: usize, path: &std::path::Path) -> bool {
        let alt = if self.compare_on() { self.alt.selected.as_deref() } else { None };
        let selection = &self.panels[idx].selection;
        if !selection.is_empty() {
            // 고른 것이 있으면 그것만 칠한다. 미리보기에 남은 파일까지 칠하면 두 곳이 선택된 듯 보인다.
            return selection.iter().any(|p| p == path);
        }
        self.selected.as_deref() == Some(path) || alt == Some(path)
    }

    /// 주소창 아래 빠른 이동 목록을 연다.
    pub(crate) fn open_path_popup(&mut self, idx: usize) {
        self.path_popup = Some((idx, quick_places()));
    }

    /// ▼ 버튼: 목록이 열려 있으면 닫고, 아니면 연다.
    pub(crate) fn toggle_path_popup(&mut self, idx: usize) {
        if self.path_popup.as_ref().is_some_and(|(o, _)| *o == idx) {
            self.path_popup = None;
        } else {
            self.open_path_popup(idx);
        }
    }

    pub(crate) fn add_favorite(&mut self, path: PathBuf) {
        if is_my_pc(&path) || self.favorites.contains(&path) {
            return;
        }
        self.favorites.push(path);
        self.save_favorites();
    }

    pub(crate) fn remove_favorite(&mut self, path: &std::path::Path) {
        self.favorites.retain(|p| p != path);
        self.save_favorites();
    }

    pub(crate) fn save_favorites(&mut self) {
        let file = self.cache_file.with_file_name(FAVORITES_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&self.favorites)));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("즐겨찾기 저장 실패: {e}", "Could not save favorites: {e}"; e));
        }
    }

    pub(crate) fn choose_place(&mut self, idx: usize, path: PathBuf) {
        self.active_panel = idx;
        self.panels[idx].go_to(&path);
        self.path_popup = None;
    }

    pub(crate) fn path_popup_ui(&mut self, ctx: &egui::Context, idx: usize, anchor: egui::Rect) {
        let Some((owner, places)) = self.path_popup.clone() else { return };
        if owner != idx {
            return;
        }
        let here = self.panels[idx].current_dir.clone();
        let favorites = self.favorites.clone();
        let mut chosen: Option<PathBuf> = None;
        let mut add = false;
        let mut remove: Option<PathBuf> = None;
        let area = egui::Area::new(egui::Id::new(("path_popup", idx)))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 2.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(anchor.width().max(240.0));
                    let max_h = (ctx.screen_rect().bottom() - anchor.bottom() - 40.0).max(160.0);
                    egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                        ui.label(egui::RichText::new(tr("즐겨찾기", "Favorites")).weak().small());
                        for path in &favorites {
                            ui.horizontal(|ui| {
                                if ui.small_button("×").on_hover_text(tr("즐겨찾기에서 빼기", "Remove from favorites")).clicked() {
                                    remove = Some(path.clone());
                                }
                                let name = path.file_name().map_or_else(|| display_path(path), |n| n.to_string_lossy().into_owned());
                                if ui.selectable_label(*path == here, name).on_hover_text(display_path(path)).clicked() {
                                    chosen = Some(path.clone());
                                }
                            });
                        }
                        if !is_my_pc(&here) && !favorites.contains(&here) && ui.button(tr("★ 현재 폴더를 즐겨찾기에 추가", "★ Add this folder to favorites")).clicked() {
                            add = true;
                        }
                        ui.separator();
                        for (name, path) in &places {
                            if ui.selectable_label(*path == here, name).clicked() {
                                chosen = Some(path.clone());
                            }
                        }
                    });
                });
            });
        if add {
            self.add_favorite(here);
        }
        if let Some(p) = remove {
            self.remove_favorite(&p);
        }
        if let Some(p) = chosen {
            self.choose_place(idx, p);
            return;
        }
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p));
        if outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.path_popup = None;
        }
    }

    /// 사용자가 직접 썸네일 보기를 켜고 끈다 (그 폴더에서는 계속 기억한다).
    pub(crate) fn set_thumbs(&mut self, idx: usize, on: bool) {
        self.panels[idx].thumbs = on;
        self.view_memory.insert(self.panels[idx].current_dir.clone(), on);
    }

    /// 썸네일 보기에서 한 줄의 높이.
    pub(crate) fn row_h_for(&self, idx: usize) -> f32 {
        let base = ROW_HEIGHT * self.row_scale;
        if self.panels[idx].thumbs {
            base.max(THUMB_ROW_H * self.row_scale.max(1.0))
        } else {
            base
        }
    }

    /// PageUp/PageDown으로 넘길 행 수 (마지막으로 그린 목록 높이 기준).
    pub(crate) fn page_rows(&self) -> usize {
        let h = self.view_h[self.active_panel.min(3)];
        ((h / (self.row_h_for(self.active_panel.min(3)) + 6.0)) as usize).saturating_sub(1).max(1)
    }

    /// 패널 위의 탭 줄: 클릭 전환, `×`/휠 클릭 닫기, `+` 새 탭.
    pub(crate) fn tab_bar(&mut self, ui: &mut egui::Ui, idx: usize) {
        self.tabs[idx].sync(&self.panels[idx]);
        let (mut switch, mut close, mut add) = (None, None, false);
        egui::ScrollArea::horizontal()
            .id_salt(("tab_bar", idx))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    panel_badge(ui, idx + 1, self.active_panel == idx);
                    let tabs = &self.tabs[idx];
                    for (i, dir) in tabs.dirs.iter().enumerate() {
                        let name = if is_my_pc(dir) {
                            tr("내 PC", "This PC").into()
                        } else if let Some((zip, inner)) = archive::split(dir) {
                            let last = inner.rsplit('/').next().filter(|n| !n.is_empty());
                            match last {
                                Some(n) => n.to_string().into(),
                                None => zip.file_name().unwrap_or(zip.as_os_str()).to_string_lossy().into_owned().into(),
                            }
                        } else {
                            dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy()
                        };
                        let short: String = name.chars().take(14).collect();
                        let button = match winicons::texture(ui.ctx(), winicons::Kind::Folder) {
                            Some(tex) => egui::Button::image_and_text(egui::load::SizedTexture::new(tex.id(), egui::Vec2::splat(16.0)), short),
                            None => egui::Button::new(short),
                        };
                        let selected = i == tabs.active;
                        let resp = ui.add(button.selected(selected).frame_when_inactive(selected)).on_hover_text(display_path(dir));
                        if resp.clicked() {
                            switch = Some(i);
                        }
                        if resp.middle_clicked() {
                            close = Some(i);
                        }
                        if tabs.dirs.len() > 1 && ui.small_button("×").clicked() {
                            close = Some(i);
                        }
                    }
                    add = ui.small_button("+").on_hover_text(tf!("새 탭 ({})", "New tab ({})", self.keys.label(keymap::Cmd::NewTab))).clicked();
                });
            });
        if switch.is_some() || close.is_some() || add {
            self.active_panel = idx;
        }
        let (tabs, panel) = (&mut self.tabs[idx], &mut self.panels[idx]);
        if let Some(i) = close {
            tabs.close(panel, i);
        } else if let Some(i) = switch {
            tabs.switch(panel, i);
        } else if add {
            tabs.open(panel, my_pc()); // 새 탭은 내 PC에서 시작한다
        }
    }

    /// 패널 도구줄: 뒤로, 앞으로, 위로, 새 폴더, 보기, 새로고침.
    fn tool_bar(&mut self, ui: &mut egui::Ui, idx: usize, action: &mut Option<PanelAction>) {
        fn tool(ui: &mut egui::Ui, icon: winicons::Glyph, tip: &str, enabled: bool) -> bool {
            let text = winicons::glyph(ui.ctx(), icon, 16.0);
            let button = egui::Button::new(text).frame_when_inactive(false).min_size(egui::vec2(28.0, 24.0));
            ui.add_enabled(enabled, button).on_hover_text(tip).clicked()
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 4.0;
            let panel = &self.panels[idx];
            let (back, forward) = (!panel.history.back.is_empty(), !panel.history.forward.is_empty());
            let writable = !panel.is_my_pc() && !panel.is_archive();
            let (here, thumbs) = (!panel.is_my_pc(), panel.thumbs);
            if tool(ui, winicons::BACK, tr("뒤로", "Back"), back) {
                self.active_panel = idx;
                self.panels[idx].go_back();
            }
            if tool(ui, winicons::FORWARD, tr("앞으로", "Forward"), forward) {
                self.active_panel = idx;
                self.panels[idx].go_forward();
            }
            if tool(ui, winicons::UP, tr("상위 폴더", "Up one level"), here) {
                *action = Some(PanelAction::GoUp(idx));
            }
            ui.separator();
            if tool(ui, winicons::NEW_FOLDER, tr("새 폴더", "New folder"), writable) {
                self.new_folder(idx);
            }
            let (icon, tip) = if thumbs { (winicons::LIST, tr("목록으로 보기", "List view")) } else { (winicons::PICTURES, tr("썸네일로 보기", "Thumbnail view")) };
            if tool(ui, icon, tip, here) {
                self.active_panel = idx;
                self.set_thumbs(idx, !thumbs);
            }
            if tool(ui, winicons::REFRESH, tr("새로고침", "Refresh"), true) {
                self.panels[idx].refresh();
            }
        });
    }

    /// 열 머리글: 누르면 그 기준으로 정렬, 다시 누르면 반대 순서.
    fn column_headers(&mut self, ui: &mut egui::Ui, idx: usize) {
        use egui::Align2;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
        let (left, right) = (rect.left() + 8.0, rect.right() - 8.0);
        let panel = &self.panels[idx];
        // (열, 이름, 정렬 표시, 글자를 맞출 쪽, 가로 위치)
        let cols: Vec<(Column, &str, Option<bool>, Align2, f32)> = if panel.is_my_pc() {
            [
                (PcSort::Name, tr("이름", "Name"), Align2::LEFT_CENTER, left),
                (PcSort::Kind, tr("종류", "Type"), Align2::LEFT_CENTER, rect.right() - PC_COLS + 8.0),
                (PcSort::Total, tr("전체 크기", "Total size"), Align2::RIGHT_CENTER, right - 90.0),
                (PcSort::Free, tr("사용 가능", "Free"), Align2::RIGHT_CENTER, right),
            ]
            .into_iter()
            .filter(|(key, ..)| match key {
                PcSort::Kind => pc_cols(rect.width()) >= PC_COLS,
                PcSort::Total => pc_cols(rect.width()) >= PC_COLS_NO_KIND,
                _ => true,
            })
            .map(|(key, text, align, x)| {
                let mark = panel.pc_sort.filter(|s| s.0 == key).map(|s| s.1);
                (Column::Pc(key), text, mark, align, x)
            })
            .collect()
        } else {
            [
                (panel::SortKey::Name, tr("이름", "Name"), Align2::LEFT_CENTER, left),
                (panel::SortKey::Size, tr("크기", "Size"), Align2::RIGHT_CENTER, right - DATE_COL),
                (panel::SortKey::Date, tr("수정일", "Modified"), Align2::RIGHT_CENTER, right),
            ]
            .into_iter()
            .map(|(key, text, align, x)| (Column::Folder(key), text, panel.sort_mark(key), align, x))
            .collect()
        };
        for (column, text, mark, align, x) in cols {
            let label = match mark {
                Some(true) => format!("{text} ▲"),
                Some(false) => format!("{text} ▼"),
                None => text.to_string(),
            };
            let font = egui::TextStyle::Small.resolve(ui.style());
            let color = if mark.is_some() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
            let galley = ui.painter().layout_no_wrap(label, font, color);
            let pos = align.anchor_size(egui::pos2(x, rect.center().y), galley.size());
            let hit = pos.expand(3.0);
            let r = ui.interact(hit, ui.id().with(("sort", idx, text)), egui::Sense::click());
            ui.painter().galley(pos.min, galley, color);
            if r.clicked() {
                self.active_panel = idx;
                match column {
                    Column::Pc(key) => self.panels[idx].toggle_pc_sort(key),
                    Column::Folder(key) => self.panels[idx].set_sort(key),
                }
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }

    /// 4단계: Ctrl/Shift 다중 선택 + 드래그 시작 + 드롭 대상 하이라이트.
    pub(crate) fn panel_ui(&mut self, ui: &mut egui::Ui, idx: usize) -> Option<PanelAction> {
        let mut action: Option<PanelAction> = None;
        let hover_drop = self.drag_hover_panel == Some(idx) && self.drag.is_some();
        let active = self.active_panel == idx;
        let mut frame = egui::Frame::group(ui.style())
            .corner_radius(8.0_f32)
            .inner_margin(egui::Margin::same(8));
        if active {
            frame = frame.stroke(egui::Stroke::new(1.5_f32, ui.visuals().selection.bg_fill));
        }
        let group_resp = frame.show(ui, |ui| {
            self.tab_bar(ui, idx);
            self.tool_bar(ui, idx, &mut action);
            // 한 줄: 폴더 아이콘, 주소창, ▼(즐겨찾기·드라이브 목록)
            ui.horizontal(|ui| {
                if let Some(tex) = winicons::texture(ui.ctx(), winicons::Kind::Folder) {
                    ui.image(egui::load::SizedTexture::new(tex.id(), egui::Vec2::splat(18.0)));
                }
                // 버튼을 오른쪽부터 놓고 남는 폭을 모두 주소창에 준다.
                let resp = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let down = winicons::glyph(ui.ctx(), winicons::DOWN, 12.0);
                        let drop = ui.small_button(down).on_hover_text(tr("즐겨찾기 · 폴더 · 드라이브", "Favorites · folders · drives"));
                        if drop.clicked() {
                            self.toggle_path_popup(idx);
                        }
                        let editing = self.path_box_ids[idx]
                            .is_some_and(|id| ui.memory(|m| m.has_focus(id)));
                        if !editing {
                            self.path_text[idx] = display_path(&self.panels[idx].current_dir);
                        }
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.path_text[idx])
                                .desired_width(f32::INFINITY),
                        );
                        self.path_popup_ui(ui.ctx(), idx, resp.rect.union(drop.rect));
                        resp
                    })
                    .inner;
                self.path_box_ids[idx] = Some(resp.id);
                if resp.gained_focus() {
                    // 주소창은 눌렀을 때 전체가 선택돼야 바로 덮어쓸 수 있다.
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                        let end = self.path_text[idx].chars().count();
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(end),
                        )));
                        state.store(ui.ctx(), resp.id);
                    }
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    match resolve_dir_input(&self.path_text[idx]) {
                        Some(dir) => {
                            self.active_panel = idx;
                            self.panels[idx].go_to(&dir);
                        }
                        None => {
                            self.fileop_msg =
                                Some(tf!("폴더를 찾을 수 없습니다: {}", "Folder not found: {}", self.path_text[idx].trim()));
                        }
                    }
                    self.path_text[idx] = display_path(&self.panels[idx].current_dir);
                }
            });
            ui.separator();
            self.column_headers(ui, idx);
            // 보이는 행만 그린다 (수천 개짜리 폴더에서도 가볍게).
            let row_total = self.panels[idx].entries.len();
            let row_h = self.row_h_for(idx);
            let thumbs_on = self.panels[idx].thumbs && !self.panels[idx].is_my_pc();
            let row_h = if thumbs_on { row_h } else { ROW_HEIGHT * self.row_scale };
            let step = row_h + ui.spacing().item_spacing.y;
            self.view_h[idx] = ui.available_height();
            let mut area = egui::ScrollArea::vertical()
                .id_salt(("panel_list", idx))
                // 창 높이가 남는 만큼 목록을 늘린다.
                .max_height(ui.available_height())
                .auto_shrink([false, false]);
            // 이름을 고치기 시작하면 그 줄이 보이게 옮긴다.
            if idx == self.active_panel && self.rename_target.is_some() && self.rename_edit.as_ref().map(|(_, p)| p) != self.rename_target.as_ref() {
                if let Some(row) = self.panels[idx].entries.iter().position(|e| Some(&e.path) == self.rename_target.as_ref()) {
                    self.scroll_to[idx] = Some(row);
                }
            }
            if let Some(row) = self.scroll_to[idx].take() {
                // 방향키로 옮긴 행이 화면 밖이면 보이는 곳까지만 스크롤한다.
                let (top, off, h) = (row as f32 * step, self.scroll_off[idx], self.view_h[idx]);
                let want = if top < off {
                    top
                } else if top + row_h > off + h {
                    top + row_h - h
                } else {
                    off
                };
                area = area.vertical_scroll_offset(want.max(0.0));
            }
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("thumb_row_h"), if thumbs_on { row_h } else { 0.0_f32 }));
            let scrolled = area
                .show_rows(ui, row_h, row_total, |ui, range| {
                    for row_no in range {
                        let Some(entry) = self.panels[idx].entries.get(row_no).cloned() else {
                            continue;
                        };
                        let label = entry.name.clone();
                        let is_sel = self.row_highlighted(idx, &entry.path);
                        if entry.is_header() {
                            paint_section_header(ui, &entry.name);
                            continue;
                        }
                        let reserved = if matches!(entry.pc, Some(panel::PcRow::Item { .. })) {
                            pc_cols(ui.available_width())
                        } else {
                            SIZE_COL + DATE_COL
                        };
                        let editing = self.rename_target.as_ref() == Some(&entry.path)
                            && match &self.rename_edit {
                                Some((panel, path)) if *path == entry.path => *panel == idx,
                                _ => idx == self.active_panel,
                            };
                        let resp = entry_row(ui, is_sel, if editing { String::new() } else { label }, reserved);
                        paint_row_columns(ui, &resp, row_no, is_sel, &entry);
                        if thumbs_on && !self.hiding() && !entry.is_dir && is_image_path(&entry.path) && ui.is_rect_visible(resp.rect) {
                            // 화면에 보이는 줄만 썸네일을 만든다.
                            self.thumb_cache.request(&entry.path);
                            let box_rect = egui::Rect::from_min_size(
                                resp.rect.left_top() + egui::vec2(4.0, 3.0),
                                egui::vec2(row_h - 6.0, row_h - 6.0),
                            );
                            match self.thumb_cache.textures.get(&entry.path) {
                                Some(tex) => {
                                    let ts = tex.size_vec2();
                                    let k = (box_rect.width() / ts.x).min(box_rect.height() / ts.y);
                                    let r = egui::Rect::from_center_size(box_rect.center(), ts * k);
                                    ui.painter().image(
                                        tex.id(),
                                        r,
                                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                        egui::Color32::WHITE,
                                    );
                                }
                                None => {
                                    ui.painter().rect_filled(box_rect, 3.0, ui.visuals().faint_bg_color);
                                }
                            }
                        }
                        if editing {
                            let left = resp.rect.left() + if thumbs_on { row_h + 6.0 } else { ICON_W * self.row_scale };
                            let right = (resp.rect.right() - reserved).max(left + 120.0).min(resp.rect.right());
                            let name_rect = egui::Rect::from_x_y_ranges(left - 4.0..=right, resp.rect.y_range());
                            self.inline_rename(ui, idx, name_rect, entry.is_dir);
                        }
                        // 우클릭: 압축 파일 풀기 / 압축 파일 안에서 꺼내기
                        if resp.secondary_clicked() && !self.panels[idx].selection.contains(&entry.path) {
                            self.active_panel = idx;
                            self.panels[idx].click_select(&entry.path, false, false);
                        }
                        let is_arc_file = !entry.is_dir && archive::is_archive_file(&entry.path);
                        let inside_arc = self.panels[idx].is_archive();
                        let can_other = self.panel_count >= 2;
                        let mut picked: Option<ExtractTo> = None;
                        let mut chosen: Option<MenuCmd> = None;
                        let menu = ItemMenu {
                            is_dir: entry.is_dir,
                            inside_archive: inside_arc,
                            my_pc: self.panels[idx].is_my_pc(),
                            selected: self.panels[idx].selection.len(),
                            can_paste: self.clipboard.is_some(),
                            zip_file: !entry.is_dir && entry.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")),
                            windows_extra: self.windows_menu_extra,
                            layout: self.item_menu_layout.shown(),
                        };
                        // 선택한 것 위에서 누르면 선택한 압축 파일 전부.
                        let archives: Vec<PathBuf> = if !is_arc_file {
                            Vec::new()
                        } else if self.panels[idx].selection.contains(&entry.path) {
                            self.panels[idx].selection.iter().filter(|p| p.is_file() && archive::is_archive_file(p)).cloned().collect()
                        } else {
                            vec![entry.path.clone()]
                        };
                        resp.context_menu(|ui| {
                            if is_arc_file {
                                ui.menu_button(tr("압축 해제", "Extract"), |ui| {
                                    if ui.button(tr("현재 폴더에", "To current folder")).clicked() {
                                        picked = Some(ExtractTo::Here);
                                    }
                                    let named = if archives.len() > 1 {
                                        tr("각각 파일 이름 폴더에", "Each to a folder named after it").to_string()
                                    } else {
                                        let stem = entry.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                        tf!("파일명 폴더에 ({})", "To folder named after file ({})", stem)
                                    };
                                    if ui.button(named).clicked() {
                                        picked = Some(ExtractTo::Named);
                                    }
                                    if ui.button(tr("폴더 선택…", "Choose folder…")).clicked() {
                                        picked = Some(ExtractTo::Pick);
                                    }
                                    if ui.add_enabled(can_other, egui::Button::new(tr("다른 패널에 압축 풀기", "Extract to other panel"))).clicked() {
                                        picked = Some(ExtractTo::OtherPanel);
                                    }
                                });
                                ui.separator();
                            } else if inside_arc {
                                if ui.button(tr("압축 파일 옆 폴더로 꺼내기", "Take out next to the archive")).clicked() {
                                    picked = Some(ExtractTo::Here);
                                }
                                if ui.add_enabled(can_other, egui::Button::new(tr("다른 패널로 꺼내기", "Take out to other panel"))).clicked() {
                                    picked = Some(ExtractTo::OtherPanel);
                                }
                                if ui.button(tr("폴더를 골라 꺼내기…", "Take out to folder…")).clicked() {
                                    picked = Some(ExtractTo::Pick);
                                }
                                ui.separator();
                            }
                            item_menu(ui, &menu, &mut chosen);
                            if picked.is_some() {
                                ui.close();
                            }
                        });
                        if let Some(cmd) = chosen {
                            self.run_menu(ui.ctx(), idx, Some(entry.path.clone()), cmd);
                        }
                        if let Some(to) = picked {
                            let srcs: Vec<PathBuf> = if is_arc_file {
                                archives.iter().map(|p| archive::join(p, "")).collect()
                            } else if self.panels[idx].selection.contains(&entry.path) {
                                self.panels[idx].selection.clone()
                            } else {
                                vec![entry.path.clone()]
                            };
                            action = Some(PanelAction::Extract(idx, srcs, to, entry.path.clone()));
                        }
                        if resp.clicked() {
                            self.active_panel = idx;
                            // 다른 패널의 선택은 비운다 (작업 대상이 헷갈리지 않게).
                            for (i, p) in self.panels.iter_mut().enumerate() {
                                if i != idx {
                                    p.clear_selection();
                                }
                            }
                            let mods = ui.input(|i| i.modifiers);
                            self.panels[idx]
                                .click_select(&entry.path, mods.ctrl, mods.shift);
                            if !entry.is_dir {
                                action = Some(PanelAction::Select(idx, entry.path.clone()));
                            } else if !mods.ctrl && !mods.shift {
                                action = Some(PanelAction::ClearPreview(idx));
                            }
                        }
                        if entry.is_dir && resp.middle_clicked() {
                            self.active_panel = idx;
                            action = Some(PanelAction::OpenTab(idx, entry.path.clone()));
                        }
                        if resp.double_clicked() {
                            if let Some(target) = open_target(&entry.path, entry.is_dir) {
                                action = Some(PanelAction::EnterDir(idx, target));
                            } else {
                                action = Some(PanelAction::OpenFile(idx, entry.path.clone()));
                            }
                        }
                        if resp.drag_started() && self.drag.is_none() && !self.panels[idx].is_my_pc() {
                            self.active_panel = idx;
                            let mods = ui.input(|i| i.modifiers);
                            let paths = if self.panels[idx].selection.contains(&entry.path) {
                                self.panels[idx].selection.clone()
                            } else {
                                self.panels[idx].click_select(&entry.path, false, false);
                                vec![entry.path.clone()]
                            };
                            self.drag = Some(DragState {
                                paths,
                                from_panel: idx,
                                copy: mods.ctrl,
                            });
                        }
                    }
                });
            self.scroll_off[idx] = scrolled.state.offset.y;
            // 목록 아래의 빈 곳.
            let inner = scrolled.inner_rect;
            let used = (row_total as f32 * step - scrolled.state.offset.y).max(0.0);
            if used < inner.height() {
                let blank = egui::Rect::from_min_max(egui::pos2(inner.left(), inner.top() + used), inner.max);
                let background = ui.interact(blank, ui.id().with(("list_blank", idx)), egui::Sense::click());
                self.folder_context_menu(ui.ctx(), idx, &background);
            }
        });
        self.panel_rects[idx] = group_resp.response.rect;
        if hover_drop {
            ui.painter().rect_stroke(
                group_resp.response.rect,
                4.0,
                egui::Stroke::new(2.0_f32, ui.visuals().warn_fg_color),
                egui::StrokeKind::Middle,
            );
        }
        action
    }

    /// 4단계: 드래그 중이면 대상 패널을 찾고, 놓으면 이동/복사한다.
    pub(crate) fn handle_drag_drop(&mut self, ctx: &egui::Context) {
        if self.drag_outside {
            match tray::take_drag_end() {
                Some(shell::DragEnd::Returned) => self.drag_outside = false,
                Some(shell::DragEnd::Finished) => {
                    // 받은 쪽이 옮겼을 수 있으니 다시 읽는다.
                    self.drag_outside = false;
                    self.drag = None;
                    self.refresh_all_panels();
                    return;
                }
                None => return,
            }
        }
        if self.drag.is_some() && ctx.input(|i| i.pointer.primary_down()) && self.pointer_left_window(ctx) {
            self.start_drag_out(ctx);
            if self.drag_outside {
                return;
            }
        }
        let Some(drag) = &mut self.drag else {
            self.drag_hover_panel = None;
            return;
        };
        // Ctrl을 누른 채 끌면 복사로 바꾼다 (놓기 직전까지 바꿀 수 있다).
        drag.copy = ctx.input(|i| i.modifiers.ctrl);
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let Some(pos) = pointer else {
            return;
        };
        let hover = (0..4).find(|&i| self.panel_rects[i].contains(pos));
        self.drag_hover_panel = hover;
        if !ctx.input(|i| i.pointer.any_released()) {
            ctx.request_repaint();
            return;
        }
        // 포인터를 뗐다: 드래그를 끝낸다.
        let finished = self.drag.take();
        self.drag_hover_panel = None;
        let Some(drag) = finished else {
            return;
        };
        let Some(target) = hover else {
            return; // 패널 밖에서 놓음: 취소
        };
        self.finish_drag(drag, target);
    }

    /// 마우스가 창을 벗어났는지. 다른 창이 우리 창을 덮은 곳도 밖이다.
    fn pointer_left_window(&self, ctx: &egui::Context) -> bool {
        #[cfg(not(test))]
        {
            let _ = ctx;
            self.main_hwnd.is_some_and(|window| !shell::cursor_over_window(window))
        }
        #[cfg(test)]
        {
            ctx.input(|i| i.pointer.latest_pos().is_none_or(|p| !i.screen_rect().contains(p)))
        }
    }

    /// 끌기를 Windows에 넘긴다. 압축 파일 안의 항목은 진짜 파일이 아니라 넘길 수 없다.
    fn start_drag_out(&mut self, ctx: &egui::Context) {
        let Some(drag) = &self.drag else { return };
        // 압축 파일 안 항목은 임시 폴더에 먼저 풀어서 그 실제 파일을 끌어낸다.
        let mut paths: Vec<PathBuf> = Vec::new();
        for p in &drag.paths {
            if let Some((zip, inner)) = archive::split(p) {
                let tmp = std::env::temp_dir().join(format!("rs-alldir-drag-{}", std::process::id()));
                let _ = std::fs::create_dir_all(&tmp);
                match archive::extract_to(&zip, &inner, &tmp) {
                    Ok(out) => paths.push(out),
                    Err(e) => {
                        self.fileop_msg = Some(e);
                        return;
                    }
                }
            } else {
                paths.push(p.clone());
            }
        }
        #[cfg(test)]
        {
            self.shell_log.push(shell::Request::DragOut(paths));
        }
        #[cfg(not(test))]
        {
            let Some(window) = self.main_hwnd else { return };
            tray::request_drag_out(window, paths);
        }
        self.drag_outside = true;
        self.drag_hover_panel = None;
        ctx.request_repaint();
    }

    /// 드래그를 `target` 패널에 놓았을 때의 처리.
    pub(crate) fn finish_drag(&mut self, drag: DragState, target: usize) {
        if target == drag.from_panel {
            return; // 같은 패널: 아무것도 안 한다
        }
        let dest = self.panels[target].current_dir.clone();
        if self.refuse_my_pc(&dest) {
            return;
        }
        // 압축 파일 안의 항목은 옮길 수 없으니, 끌면 항상 복사(꺼내기)다.
        let drag = DragState {
            copy: drag.copy || drag.paths.iter().any(|p| archive::split(p).is_some()),
            ..drag
        };
        let kind = if drag.copy { Kind::Copy } else { Kind::Move };
        self.transfer(Purpose::Drag { panel: target, copy: drag.copy }, kind, &drag.paths, &dest);
    }

    /// 4단계: OS 탐색기에서 끌어온 파일을 활성 패널 폴더에 복사한다.
    pub(crate) fn handle_os_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let dest = self.panels[self.active_panel].current_dir.clone();
        let srcs: Vec<PathBuf> = dropped.iter().filter_map(|f| f.path.clone()).collect();
        self.transfer(Purpose::Import, Kind::Copy, &srcs, &dest);
    }
}

impl App {
    /// 목록의 빈 곳: 누르면 선택을 풀고, 우클릭하면 폴더 메뉴.
    fn folder_context_menu(&mut self, ctx: &egui::Context, idx: usize, resp: &egui::Response) {
        if resp.clicked() || resp.secondary_clicked() {
            self.active_panel = idx;
            self.panels[idx].clear_selection();
        }
        let menu = ItemMenu {
            is_dir: true,
            inside_archive: self.panels[idx].is_archive(),
            my_pc: self.panels[idx].is_my_pc(),
            selected: 0,
            can_paste: self.clipboard.is_some(),
                            zip_file: false,
            windows_extra: self.windows_menu_extra,
            layout: self.folder_menu_layout.shown(),
        };
        let mut chosen = None;
        resp.context_menu(|ui| folder_menu(ui, &menu, &mut chosen));
        if let Some(cmd) = chosen {
            self.run_menu(ctx, idx, None, cmd);
        }
    }
}
