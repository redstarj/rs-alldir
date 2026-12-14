//! 미리보기: 상태 바꾸기와 화면.

use crate::lang::tr;
use crate::*;

impl App {
    /// 비교 모드가 실제로 적용되는지 (패널이 둘 이상일 때만).
    pub(crate) fn compare_on(&self) -> bool {
        self.compare && self.panel_count >= 2
    }

    /// 주 미리보기와 두 번째 미리보기의 상태를 맞바꾼다.
    /// 오른쪽 미리보기를 그릴 때 기존 미리보기 코드를 그대로 쓰기 위한 방법이다.
    pub(crate) fn swap_slot(&mut self) {
        let a = &mut self.alt;
        std::mem::swap(&mut self.selected, &mut a.selected);
        std::mem::swap(&mut self.preview, &mut a.preview);
        std::mem::swap(&mut self.texture, &mut a.texture);
        std::mem::swap(&mut self.texture_for, &mut a.texture_for);
        std::mem::swap(&mut self.zoom, &mut a.zoom);
        std::mem::swap(&mut self.fit, &mut a.fit);
        std::mem::swap(&mut self.shown_scale, &mut a.shown_scale);
        std::mem::swap(&mut self.pdf_page, &mut a.pdf_page);
        std::mem::swap(&mut self.pdf_dpi, &mut a.pdf_dpi);
        std::mem::swap(&mut self.pdf_effective_dpi, &mut a.pdf_effective_dpi);
    }

    /// 패널 `idx`에서 고른 파일을 미리보기에 올린다.
    /// 비교 모드에서는 짝수 번째 열(패널 2, 4)이 오른쪽 미리보기로 간다.
    pub(crate) fn select_in_panel(&mut self, idx: usize, path: PathBuf) {
        if self.compare_on() && idx % 2 == 1 {
            self.swap_slot();
            self.select_file(path);
            self.swap_slot();
        } else {
            self.select_file(path);
        }
    }

    /// 비교 모드를 켜고 끈다. 켤 때 패널 2에 이미 고른 파일이 있으면 오른쪽에 올린다.
    pub(crate) fn set_compare(&mut self, on: bool) {
        self.compare = on;
        if on && self.alt.selected.is_none() && self.panel_count >= 2 {
            let first = self.panels[1].selection.iter().find(|p| p.is_file()).cloned();
            if let Some(f) = first {
                self.select_in_panel(1, f);
            }
        }
    }

    /// 미리보기를 비운다.
    pub(crate) fn clear_preview(&mut self) {
        self.selected = None;
        self.preview = PreviewData::default();
        self.preview_job = None;
        self.texture = None;
        self.texture_for = None;
    }

    pub(crate) fn clear_preview_in_panel(&mut self, idx: usize) {
        if self.compare_on() && idx % 2 == 1 {
            self.swap_slot();
            self.clear_preview();
            self.swap_slot();
        } else {
            self.clear_preview();
        }
    }

    /// 보던 폴더를 떠나면 그 폴더에서 고른 파일의 미리보기도 비운다.
    pub(crate) fn drop_stale_preview(&mut self) {
        let now: Vec<PathBuf> = self.panels.iter().map(|p| p.current_dir.clone()).collect();
        let before = std::mem::replace(&mut self.seen_dirs, now);
        let left: Vec<&PathBuf> = before.iter().filter(|d| !self.seen_dirs.contains(d)).collect();
        let stale = |sel: &Option<PathBuf>| {
            sel.as_deref().and_then(|p| p.parent()).is_some_and(|dir| left.iter().any(|d| d.as_path() == dir))
        };
        let (main, alt) = (stale(&self.selected), stale(&self.alt.selected));
        if alt {
            self.swap_slot();
            self.clear_preview();
            self.swap_slot();
        }
        if main {
            self.clear_preview();
        }
    }

    pub(crate) fn select_file(&mut self, path: PathBuf) {
        if self.selected.as_deref() == Some(path.as_path()) {
            return;
        }
        self.selected = Some(path.clone());
        self.texture = None;
        self.texture_for = None;
        self.zoom = 1.0;
        self.fit = true;
        self.shown_scale = 1.0;
        self.info_open = self.info_pinned;
        self.pdf_page = 0;
        self.slideshow_last = Instant::now();
        // 큰 이미지·PDF를 읽는 동안 화면이 멈추지 않게 백그라운드에서 불러온다.
        // (비교 모드는 미리보기 두 벌을 맞바꾸므로 바로 불러온다.)
        if self.async_preview && !self.compare_on() {
            let (tx, rx) = std::sync::mpsc::channel();
            let job_path = path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(load_preview(&job_path));
            });
            self.preview = PreviewData { path: Some(path.clone()), loading: true, ..Default::default() };
            self.preview_job = Some((path, rx));
            return;
        }
        self.preview_job = None;
        self.preview = load_preview(&path);
        if self.preview.is_pdf {
            self.render_current_pdf_page();
        }
    }

    /// 백그라운드에서 불러온 미리보기가 도착했으면 적용한다 (이미 다른 파일을 골랐으면 버린다).
    pub(crate) fn poll_preview(&mut self, ctx: &egui::Context) {
        let Some((path, rx)) = &self.preview_job else { return };
        match rx.try_recv() {
            Ok(data) => {
                if self.selected.as_deref() == Some(path.as_path()) {
                    self.preview = data;
                    self.texture = None;
                    self.texture_for = None;
                    if self.preview.is_pdf {
                        self.render_current_pdf_page();
                    }
                }
                self.preview_job = None;
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(30)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.preview_job = None,
        }
    }

    /// 현재 PDF 페이지/DPI로 렌더링해서 미리보기 RGBA에 넣는다.
    /// PDFium 라이브러리가 없으면 에러를 남기고 메타데이터만 보여준다.
    pub(crate) fn render_current_pdf_page(&mut self) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if !self.preview.is_pdf {
            return;
        }
        match render_pdf_page(&path, self.pdf_page, self.pdf_dpi) {
            Ok(render) => {
                self.pdf_effective_dpi = render.effective_dpi;
                self.preview.pdf_render_error = None;
                self.preview.rgba = Some((render.width, render.height, render.rgba));
                self.texture = None;
                self.texture_for = None;
            }
            Err(e) => {
                self.preview.pdf_render_error = Some(e);
                self.preview.rgba = None;
            }
        }
    }

    /// PDF 페이지 이동 (끝에서는 멈춘다).
    pub(crate) fn step_pdf_page(&mut self, dir: i32) {
        let Some(info) = &self.preview.pdf else {
            return;
        };
        if info.pages == 0 {
            return;
        }
        let next = if dir > 0 {
            (self.pdf_page + 1).min(info.pages - 1)
        } else {
            self.pdf_page.saturating_sub(1)
        };
        if next != self.pdf_page {
            self.pdf_page = next;
            self.render_current_pdf_page();
        }
    }

    /// 선택된 파일이 이미지면 텍스처를 만든다 (한 번만).
    pub(crate) fn ensure_texture(&mut self, ctx: &egui::Context) {
        if self.hiding() {
            return;
        }
        // 숨으면서 텍스처를 버렸으면 픽셀부터 다시 읽는다.
        if self.texture.is_none() && self.preview.rgba.as_ref().is_some_and(|(w, h, p)| p.is_empty() && *w * *h > 0) {
            self.reload_pixels();
        }
        let path = self.preview.path.clone();
        let Some((w, h, rgba)) = &mut self.preview.rgba else {
            return;
        };
        // 비어 있으면 이미 화면에 올린 것이다.
        if rgba.is_empty() {
            return;
        }
        if self.texture.is_some() && self.texture_for == path {
            return;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([*w, *h], rgba);
        let tex = ctx.load_texture(
            path.as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "preview".to_string()),
            image,
            egui::TextureOptions::LINEAR,
        );
        // 픽셀은 이제 텍스처에 있다. 크기만 남기고 버린다 (그림 하나에 10MB 가까이 된다).
        *rgba = Vec::new();
        self.texture = Some(tex);
        self.texture_for = path;
    }

    fn reload_pixels(&mut self) {
        let Some(path) = self.preview.path.clone() else { return };
        self.preview = load_preview(&path);
        if self.preview.is_pdf {
            self.render_current_pdf_page();
        }
    }

    /// 이미지 미리보기에서 이전/다음 이미지로 이동한다.
    pub(crate) fn step_image(&mut self, dir: i32) {
        let Some(cur) = self.selected.clone() else {
            return;
        };
        let siblings = sibling_images(&cur);
        if siblings.is_empty() {
            return;
        }
        let pos = siblings.iter().position(|p| *p == cur).unwrap_or(0);
        let next = if dir > 0 {
            (pos + 1) % siblings.len()
        } else {
            (pos + siblings.len() - 1) % siblings.len()
        };
        let next_path = siblings[next].clone();
        self.browse_to(next_path);
        self.slideshow_last = Instant::now();
    }

    /// 미리보기 안에서 다른 파일로 넘어간다 (이전/다음, 썸네일).
    pub(crate) fn browse_to(&mut self, path: PathBuf) {
        self.panels[self.active_panel].follow(&path);
        self.select_file(path);
    }

    /// 미리보기 영역 (오른쪽 패널 또는 아래쪽에서 그린다).
    /// 확대·축소 버튼: 지금 보이는 배율에서 시작해 맞춤을 끈다.
    pub(crate) fn zoom_step(&mut self, factor: f32) {
        let base = if self.fit { self.shown_scale } else { self.zoom };
        self.zoom = (base * factor).clamp(0.05, 8.0);
        self.fit = false;
    }

    pub(crate) fn toggle_info(&mut self) {
        self.info_open = !self.info_open;
        if !self.info_open && self.info_pinned {
            self.set_info_pinned(false);
        }
    }

    pub(crate) fn preview_area(&mut self, ui: &mut egui::Ui) {
        if self.panel_count >= 2 {
            let mut on = self.compare;
            if ui.checkbox(&mut on, tr("좌우 비교 (패널 1 ↔ 패널 2)", "Compare side by side (panel 1 ↔ panel 2)")).changed() {
                self.set_compare(on);
            }
        }
        if self.compare_on() {
            ui.columns(2, |cols| {
                self.preview_ui(&mut cols[0], tr("미리보기 · 왼쪽", "Preview · left"));
                self.swap_slot();
                self.preview_ui(&mut cols[1], tr("미리보기 · 오른쪽", "Preview · right"));
                self.swap_slot();
            });
        } else {
            self.preview_ui(ui, tr("미리보기", "Preview"));
        }
    }

    /// 미리보기 패널의 안쪽. egui 패널은 내용이 차지한 크기를 그대로 패널 크기로 저장하므로,
    /// 내용은 따로 만든 자식 영역에 그리고 패널에는 받은 영역만 돌려준다.
    /// 그래서 패널 크기는 사용자가 경계를 끌 때(또는 창이 작아질 때)만 바뀐다.
    pub(crate) fn preview_panel_body(&mut self, ui: &mut egui::Ui, scroll_id: &str) {
        let rect = ui.available_rect_before_wrap();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink(false)
            .show(&mut child, |ui| self.preview_area(ui));
        self.last_preview_overflow = (child.min_rect().right() - rect.right()).max(0.0);
        ui.allocate_rect(rect, egui::Sense::hover());
    }

    pub(crate) fn preview_ui(&mut self, ui: &mut egui::Ui, title: &str) {
        let top = ui.cursor().top();
        let prev = self.last_preview_h;
        self.preview_ui_inner(ui, title);
        let mut h = ui.cursor().top() - top;
        // 불러오는 중에는 직전 높이를 유지해 화면이 위아래로 출렁이지 않게 한다.
        if self.preview.loading && h < prev {
            ui.allocate_space(egui::vec2(1.0, prev - h));
            h = prev;
        }
        self.last_preview_h = h;
    }

    pub(crate) fn preview_ui_inner(&mut self, ui: &mut egui::Ui, title: &str) {
        ui.strong(title);
        let Some(sel) = self.selected.clone() else {
            ui.label(tr("파일을 선택하면 여기에 미리보기가 표시됩니다.", "Select a file to preview it here."));
            return;
        };
        let name = sel.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if self.preview.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tf!("불러오는 중… {name}", "Loading… {name}"; name));
            });
            return;
        }
        ui.add(egui::Label::new(&name).truncate()).on_hover_text(sel.to_string_lossy());
        if is_image_path(&sel) || self.preview.is_pdf {
            self.preview_toolbar(ui);
        }
        if let Some(err) = &self.preview.error {
            ui.colored_label(ui.visuals().error_fg_color, err.clone());
        }

        if let Some(text) = self.preview.text.clone() {
            if let Some(enc) = &self.preview.text_encoding {
                ui.label(tf!("인코딩: {}", "Encoding: {}", enc));
            }
            if ui.button(tr("내용 복사", "Copy text")).clicked() {
                ui.ctx().copy_text(text.clone());
            }
            egui::ScrollArea::both().show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).monospace()).wrap());
            });
            return;
        }
        if !(self.preview.is_image || self.preview.is_pdf) {
            // 일반 파일은 정보가 곧 미리보기라서 접지 않는다.
            if let Ok(md) = std::fs::metadata(&sel) {
                ui.label(tf!("크기: {}", "Size: {}", human_size(md.len())));
                if let Ok(m) = md.modified() {
                    let dt: chrono::DateTime<chrono::Local> = m.into();
                    ui.label(tf!("수정일: {}", "Modified: {}", dt.format("%Y-%m-%d %H:%M:%S")));
                }
                ui.label(tf!("경로: {}", "Path: {}", sel.to_string_lossy()));
            }
            return;
        }

        if let Some(err) = &self.preview.pdf_render_error {
            ui.colored_label(ui.visuals().error_fg_color, err.clone());
        }
        // 그림이 남는 높이를 모두 쓰고, 아래에는 접힌 정보 줄(또는 펼친 정보)만 남긴다.
        let area_h = (ui.available_height() - self.info_h - 6.0).max(120.0);
        let dims = self.preview.rgba.as_ref().map(|(w, h, _)| (*w, *h));
        if let (Some(tex), Some((w, h))) = (self.texture.clone(), dims) {
            if self.fit {
                // 세로 스크롤바 자리를 빼고 맞춘다. 작은 그림은 키우지 않는다.
                let avail_w = (ui.available_width() - 14.0).max(40.0);
                let mut s = (avail_w / w as f32).min(1.0);
                // 문서(PDF)는 폭에만 맞춰야 글자가 읽힌다. 그림은 전체가 보이게 맞춘다.
                if self.preview.is_image {
                    s = s.min(area_h / h as f32);
                }
                self.shown_scale = s;
            } else {
                self.shown_scale = self.zoom;
            }
            let size = egui::vec2(w as f32, h as f32) * self.shown_scale;
            let resp = egui::ScrollArea::both()
                .auto_shrink([false, true])
                .max_height(area_h)
                .show(ui, |ui| ui.add(egui::Image::new(&tex).fit_to_exact_size(size).sense(egui::Sense::click())))
                .inner;
            let mut open_it = false;
            let mut toggle = false;
            resp.context_menu(|ui| {
                if ui.button(if self.info_open { tr("상세 정보 접기", "Hide details") } else { tr("상세 정보 보기", "Show details") }).clicked() {
                    toggle = true;
                    ui.close();
                }
                if ui.button(tr("기본 프로그램으로 열기", "Open with default app")).clicked() {
                    open_it = true;
                    ui.close();
                }
            });
            if toggle {
                self.toggle_info();
            }
            if open_it {
                self.open_file(sel.clone());
            }
        } else if self.preview.pdf_render_error.is_none() && self.preview.error.is_none() {
            ui.label(if self.preview.is_pdf { tr("PDF 페이지를 렌더링하는 중입니다…", "Rendering the PDF page…") } else { tr("이미지를 불러오는 중입니다…", "Loading the image…") });
        }

        let top = ui.cursor().top();
        self.preview_info(ui, &sel, dims);
        self.info_h = ui.cursor().top() - top;
    }

    /// 그림·PDF 위의 도구 한 줄 (좁으면 버튼 단위로 줄이 바뀐다).
    pub(crate) fn preview_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.preview.is_pdf {
                let total = self.preview.pdf.as_ref().map(|i| i.pages).unwrap_or(0);
                if ui.add_enabled(self.pdf_page > 0, egui::Button::new("◀")).on_hover_text(tr("이전 페이지", "Previous page")).clicked() {
                    self.step_pdf_page(-1);
                }
                ui.label(format!("{}/{}", self.pdf_page + 1, total));
                let more = total > 0 && self.pdf_page + 1 < total;
                if ui.add_enabled(more, egui::Button::new("▶")).on_hover_text(tr("다음 페이지", "Next page")).clicked() {
                    self.step_pdf_page(1);
                }
            } else {
                if ui.button("◀").on_hover_text(tr("이전 이미지", "Previous image")).clicked() {
                    self.step_image(-1);
                }
                if ui.button("▶").on_hover_text(tr("다음 이미지", "Next image")).clicked() {
                    self.step_image(1);
                }
                if ui.button(if self.slideshow_playing { tr("정지", "Stop") } else { tr("슬라이드쇼", "Slideshow") }).clicked() {
                    self.slideshow_playing = !self.slideshow_playing;
                    self.slideshow_last = Instant::now();
                }
            }
            if ui.button("−").on_hover_text(tr("축소", "Zoom out")).clicked() {
                self.zoom_step(0.8);
            }
            ui.label(format!("{:.0}%", self.shown_scale * 100.0));
            if ui.button("+").on_hover_text(tr("확대", "Zoom in")).clicked() {
                self.zoom_step(1.25);
            }
            if ui.selectable_label(self.fit, tr("맞춤", "Fit")).on_hover_text(tr("창에 맞춤", "Fit to window")).clicked() {
                self.fit = true;
            }
            if self.preview.is_pdf {
                let old = self.pdf_dpi;
                ui.menu_button("DPI", |ui| {
                    for dpi in PDF_DPI_OPTIONS {
                        ui.selectable_value(&mut self.pdf_dpi, dpi, format!("{dpi}"));
                    }
                });
                // DPI를 바꾸면 현재 페이지를 다시 렌더링한다.
                if self.pdf_dpi != old {
                    self.render_current_pdf_page();
                }
            } else {
                ui.menu_button(tf!("{}초", "{} s", self.slideshow_interval_secs), |ui| {
                    for s in [1u64, 3, 5, 10] {
                        ui.selectable_value(&mut self.slideshow_interval_secs, s, tf!("{s}초", "{s} s"; s));
                    }
                })
                .response
                .on_hover_text(tr("슬라이드쇼 간격", "Slideshow interval"));
            }
        });
    }

    /// 상세 정보: 평소에는 한 줄로 접혀 있고, 고정하면 다음 파일에서도 펼쳐 둔다.
    pub(crate) fn preview_info(&mut self, ui: &mut egui::Ui, sel: &std::path::Path, dims: Option<(usize, usize)>) {
        let summary = match (&self.preview.pdf, dims) {
            (Some(info), _) if self.preview.is_pdf => tf!("{}쪽", "{} pages", info.pages),
            (_, Some((w, h))) => format!("{w} × {h}"),
            _ => String::new(),
        };
        ui.horizontal(|ui| {
            let mark = if self.info_open { "▼" } else { "▶" };
            if ui.selectable_label(false, tf!("{mark} 상세 정보  {summary}", "{mark} Details  {summary}"; mark, summary)).clicked() {
                self.toggle_info();
            }
            if self.info_open {
                let mut pinned = self.info_pinned;
                if ui.checkbox(&mut pinned, tr("고정", "Pin")).on_hover_text(tr("다음 파일에서도 펼쳐 둡니다", "Keep open for the next file")).changed() {
                    self.set_info_pinned(pinned);
                }
            }
        });
        if !self.info_open {
            return;
        }
        egui::ScrollArea::vertical().id_salt("preview_info").max_height(160.0).show(ui, |ui| {
            ui.label(tf!("경로: {}", "Path: {}", sel.to_string_lossy()));
            if let Ok(md) = std::fs::metadata(sel) {
                ui.label(tf!("크기: {}", "Size: {}", human_size(md.len())));
            }
            if let Some((w, h)) = dims {
                if self.preview.is_pdf {
                    ui.label(tf!("페이지 이미지: {w} × {h} px ({} DPI)", "Page image: {w} × {h} px ({} DPI)", self.pdf_effective_dpi; w, h));
                } else {
                    ui.label(tf!("이미지: {w} × {h} px", "Image: {w} × {h} px"; w, h));
                }
            }
            if let Some(info) = &self.preview.pdf {
                if let Some(t) = &info.title {
                    ui.label(tf!("제목: {t}", "Title: {t}"; t));
                }
                if let Some(a) = &info.author {
                    ui.label(tf!("저자: {a}", "Author: {a}"; a));
                }
                ui.label(tr("첫 페이지 텍스트 (일부):", "First page text (part):"));
                if info.first_page_text.trim().is_empty() {
                    ui.label(tr("(텍스트를 추출할 수 없습니다 — 스캔본 PDF일 수 있습니다)", "(No text could be extracted — this may be a scanned PDF)"));
                } else {
                    ui.label(&info.first_page_text);
                }
            }
        });
    }
}
