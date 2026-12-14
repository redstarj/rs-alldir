//! 설정 창: 왼쪽에 분류, 오른쪽에 카드로 묶은 항목.

use crate::lang::tr;
use crate::app::context_menu::menu_label;
use crate::*;

/// (페이지, 한국어 이름, 영어 이름)
const PAGES: [(SettingsTab, &str, &str); 7] = [
    (SettingsTab::General, "일반", "General"),
    (SettingsTab::Look, "모양", "Appearance"),
    (SettingsTab::Browse, "탐색", "Browsing"),
    (SettingsTab::Search, "검색", "Search"),
    (SettingsTab::FileOps, "파일 작업", "File operations"),
    (SettingsTab::Menu, "바로 가기 메뉴", "Context menu"),
    (SettingsTab::Keys, "단축키", "Shortcuts"),
];

/// 바꿀 수 없는 키.
const FIXED_KEYS: [(&str, &str, &str, &str); 5] = [
    ("복사 · 잘라내기 · 붙여넣기", "Copy · cut · paste", "Ctrl+C · X · V", "Ctrl+C · X · V"),
    ("열기", "Open", "Enter", "Enter"),
    ("상위 폴더", "Up one level", "Backspace", "Backspace"),
    ("목록 이동 (Shift: 범위 선택)", "Move in list (Shift: range)", "↑ ↓ Home End", "↑ ↓ Home End"),
    ("목록 크기", "List size", "Ctrl+휠", "Ctrl+wheel"),
];


fn hotkey_name(hotkey: tray::Hotkey) -> &'static str {
    match hotkey {
        tray::Hotkey::Off => tr("사용 안 함", "None"),
        h => tray::HOTKEYS.iter().find(|x| x.0 == h).map_or("", |x| x.1),
    }
}

/// 켜고 끄는 스위치.
fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(38.0, 20.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let v = ui.visuals();
    let t = ui.ctx().animate_bool(resp.id, *on);
    let fill = if *on { v.selection.bg_fill } else { v.widgets.inactive.bg_fill };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().rect_stroke(rect, 10.0, v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    let knob = if *on { v.selection.stroke.color } else { v.weak_text_color() };
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 7.0, knob);
    resp
}

/// 테마를 작은 화면 그림으로 보여 주는 단추. 시스템은 왼쪽 밝게, 오른쪽 어둡게.
fn theme_card(ui: &mut egui::Ui, label: &str, theme: egui::ThemePreference, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(132.0, 112.0), egui::Sense::click());
    let accent = ui.visuals().selection.bg_fill;
    let picture = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 88.0)).shrink(4.0);
    let paint = |clip: egui::Rect, dark: bool| {
        let v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let p = ui.painter().with_clip_rect(clip);
        p.rect_filled(picture, 6.0, v.panel_fill);
        let ink = v.weak_text_color();
        let bar = |x: f32, y: f32, w: f32, color: egui::Color32| {
            let min = picture.min + egui::vec2(x, y);
            p.rect_filled(egui::Rect::from_min_size(min, egui::vec2(w, 5.0)), 2.0, color);
        };
        for y in [10.0, 20.0, 30.0] {
            bar(8.0, y, 22.0, ink);
        }
        let body = egui::Rect::from_min_max(picture.min + egui::vec2(38.0, 8.0), picture.max - egui::vec2(6.0, 6.0));
        p.rect_filled(body, 4.0, v.extreme_bg_color);
        bar(46.0, 16.0, 66.0, accent);
        bar(46.0, 30.0, 52.0, ink);
        bar(46.0, 42.0, 40.0, ink);
        bar(92.0, 60.0, 18.0, accent);
    };
    match theme {
        egui::ThemePreference::Light => paint(picture, false),
        egui::ThemePreference::Dark => paint(picture, true),
        egui::ThemePreference::System => {
            let mut left = picture;
            left.set_right(picture.center().x);
            let mut right = picture;
            right.set_left(picture.center().x);
            paint(left, false);
            paint(right, true);
        }
    }
    let v = ui.visuals();
    let stroke = if selected {
        egui::Stroke::new(2.0_f32, accent)
    } else if resp.hovered() {
        v.widgets.hovered.bg_stroke
    } else {
        v.widgets.noninteractive.bg_stroke
    };
    ui.painter().rect_stroke(rect, 8.0, stroke, egui::StrokeKind::Inside);
    let color = if selected { v.strong_text_color() } else { v.text_color() };
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 13.0), egui::Align2::CENTER_CENTER, label, font, color);
    resp
}

/// 제목이 붙은 카드.
fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(title).strong());
    ui.add_space(2.0);
    egui::Frame::group(ui.style()).inner_margin(egui::Margin::symmetric(12, 10)).corner_radius(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// 왼쪽에 이름과 설명, 오른쪽에 조작 단추를 둔 한 줄.
fn row(ui: &mut egui::Ui, title: &str, description: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let text_width = (ui.available_width() - 320.0).max(140.0);
        ui.vertical(|ui| {
            ui.set_width(text_width);
            ui.label(title);
            if !description.is_empty() {
                ui.label(egui::RichText::new(description).weak().small());
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

impl App {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let screen = ctx.screen_rect().size();
        let size = egui::vec2((screen.x - 60.0).clamp(560.0, 880.0), (screen.y - 100.0).clamp(360.0, 640.0));
        egui::Window::new(tr("설정", "Settings"))
            .id(egui::Id::new("settings_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(150.0);
                        ui.horizontal(|ui| {
                            let gear = winicons::glyph(ui.ctx(), winicons::SETTINGS, 18.0).color(ui.visuals().selection.bg_fill);
                            ui.label(gear);
                            ui.label(egui::RichText::new(tr("설정", "Settings")).heading());
                        });
                        ui.add_space(8.0);
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            for (tab, ko, en) in PAGES {
                                ui.selectable_value(&mut self.settings_tab, tab, tr(ko, en));
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width((size.x - 195.0).max(300.0));
                        self.settings_page(ui);
                    });
                });
            });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let tab = self.settings_tab;
        let title = PAGES.iter().find(|p| p.0 == tab).map_or("", |p| tr(p.1, p.2));
        ui.horizontal(|ui| {
            ui.heading(title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = winicons::glyph(ui.ctx(), winicons::CLOSE, 14.0);
                if ui.add(egui::Button::new(close).frame_when_inactive(false)).on_hover_text(tr("닫기", "Close")).clicked() {
                    self.show_settings = false;
                }
                if matches!(tab, SettingsTab::General | SettingsTab::Look | SettingsTab::Browse | SettingsTab::Keys)
                    && ui.small_button(tr("이 페이지 초기화", "Reset this page")).clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.reset_settings_page(&ctx, tab);
                }
            });
        });
        egui::ScrollArea::vertical().id_salt(("settings_scroll", title)).auto_shrink(false).show(ui, |ui| match tab {
            SettingsTab::General => self.settings_general(ui),
            SettingsTab::Look => self.settings_look(ui),
            SettingsTab::Browse => self.settings_browse(ui),
            SettingsTab::Search => self.settings_search(ui),
            SettingsTab::FileOps => self.settings_fileops(ui),
            SettingsTab::Menu => self.settings_menu(ui),
            SettingsTab::Keys => self.settings_keys(ui),
        });
    }

    /// 페이지의 항목을 처음 값으로 되돌린다.
    pub(crate) fn reset_settings_page(&mut self, ctx: &egui::Context, tab: SettingsTab) {
        match tab {
            SettingsTab::General => {
                self.set_restore_tabs(false);
                self.set_panel_count(DEFAULT_PANEL_COUNT);
                self.set_preview_pos(PreviewPos::Right);
                self.set_vulkan(true);
                self.set_auto_check(true);
            }
            SettingsTab::Look => {
                self.set_theme(ctx, egui::ThemePreference::System);
                self.row_scale = 1.0;
                self.set_info_pinned(false);
                self.info_open = false;
            }
            SettingsTab::Browse => self.set_show_hidden(false),
            SettingsTab::Keys => {
                self.keys = keymap::Keymap::default();
                self.keys_note.clear();
                self.capturing = None;
                self.save_keys();
            }
            SettingsTab::Menu => {
                self.windows_menu_extra = true;
                self.save_setting("windows-menu-extra-v1.txt", "on");
                self.item_menu_layout = menu_layout::Layout::new(menu_layout::ITEM);
                self.folder_menu_layout = menu_layout::Layout::new(menu_layout::FOLDER);
                self.save_menu_layout();
            }
            SettingsTab::Search | SettingsTab::FileOps => {}
        }
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        card(ui, "언어 · Language", |ui| {
            let mut chosen = None;
            row(ui, tr("화면 언어", "Display language"), "", |ui| {
                let builtin = [("en".to_string(), "English".to_string()), ("ko".to_string(), "한국어".to_string())];
                // 이 줄은 오른쪽부터 채워지므로 거꾸로 넣는다.
                for (code, name) in self.packs.clone().into_iter().rev().chain(builtin) {
                    if ui.selectable_label(self.lang_code == code, name).clicked() {
                        chosen = Some(code);
                    }
                }
            });
            ui.separator();
            let mut reload = false;
            row(ui, tr("언어 파일", "Language files"), tr("lang 폴더에 번역 파일을 넣고 다시 읽기를 누릅니다", "Put a translation file in the lang folder, then reload"), |ui| {
                reload = ui.button(tr("다시 읽기", "Reload")).clicked();
                if ui.button(tr("번역 틀 만들기", "Create template")).clicked() {
                    self.make_language_template();
                }
            });
            if !self.lang_note.is_empty() {
                ui.label(egui::RichText::new(&self.lang_note).weak().small());
            }
            if reload {
                self.reload_languages();
            }
            if let Some(code) = chosen {
                self.set_language(&code);
            }
        });
        card(ui, tr("백그라운드", "Background"), |ui| {
            let ctx = ui.ctx().clone();
            let mut on = self.tray_enabled;
            row(ui, tr("트레이에 상주", "Keep in the tray"), tr("창을 닫으면 트레이로 숨고, 검색을 바로 부를 수 있습니다", "Closing hides the window; search stays one key away"), |ui| {
                if switch(ui, &mut on).changed() {
                    self.set_tray(&ctx, on);
                }
            });
            ui.separator();
            let mut auto = tray::autostart_enabled();
            row(ui, tr("Windows 시작 시 실행", "Start with Windows"), tr("창 없이 트레이에서 시작합니다", "Starts in the tray without a window"), |ui| {
                if switch(ui, &mut auto).changed() {
                    self.set_autostart(&ctx, auto);
                }
            });
            ui.separator();
            row(ui, tr("검색 전역 단축키", "Global search hotkey"), tr("트레이에 있을 때 어디서나 검색 창을 부릅니다", "Opens search from anywhere while in the tray"), |ui| {
                ui.add_enabled_ui(self.tray_enabled, |ui| {
                    egui::ComboBox::from_id_salt("hotkey")
                        .selected_text(hotkey_name(self.hotkey))
                        .show_ui(ui, |ui| {
                            for (hotkey, _) in tray::HOTKEYS {
                                if ui.selectable_label(self.hotkey == hotkey, hotkey_name(hotkey)).clicked() {
                                    self.set_hotkey(&ctx, hotkey);
                                }
                            }
                        });
                });
            });
        });
        card(ui, tr("시작", "Startup"), |ui| {
            let mut restore = self.restore_tabs;
            row(ui, tr("시작할 때 이전 탭 복원", "Restore tabs on start"), tr("끄면 항상 '내 PC'에서 시작합니다", "Off: always start at 'This PC'"), |ui| {
                if switch(ui, &mut restore).changed() {
                    self.set_restore_tabs(restore);
                }
            });
        });
        card(ui, tr("화면 구성", "Layout"), |ui| {
            row(ui, tr("화면 분할", "Split view"), tr("한 번에 보는 패널 수", "Number of panels shown"), |ui| {
                for n in (1..=4).rev() {
                    if ui.selectable_label(self.panel_count == n, format!(" {n} ")).clicked() {
                        self.set_panel_count(n);
                    }
                }
            });
            ui.separator();
            row(ui, tr("미리보기 위치", "Preview position"), tr("이미지·PDF를 보여 주는 곳", "Where images and PDFs appear"), |ui| {
                for (label, pos) in [(tr("끄기", "Off"), PreviewPos::Off), (tr("아래", "Bottom"), PreviewPos::Bottom), (tr("오른쪽", "Right"), PreviewPos::Right)] {
                    if ui.selectable_label(self.preview_pos == pos, label).clicked() {
                        self.set_preview_pos(pos);
                    }
                }
            });
        });
        card(ui, tr("메모리", "Memory"), |ui| {
            row(ui, tr("그래픽 방식", "Graphics"), tr("자동은 Vulkan, 없으면 OpenGL, 원격에서는 DirectX 12를 씁니다. 다시 켜면 적용됩니다", "Auto uses Vulkan, else OpenGL, DirectX 12 when remote. Applies on restart"), |ui| {
                for (label, mode) in [(tr("자동", "Auto"), crate::graphics::Mode::Auto), ("Vulkan", crate::graphics::Mode::Vulkan), ("DirectX 12", crate::graphics::Mode::Dx12), ("OpenGL", crate::graphics::Mode::OpenGl)] {
                    if ui.selectable_label(self.wanted_mode == mode, label).clicked() {
                        self.set_graphics_mode(mode);
                    }
                }
            });
            let running = match self.running_mode { crate::graphics::Mode::Vulkan => "Vulkan", crate::graphics::Mode::OpenGl => "OpenGL", crate::graphics::Mode::Dx12 => "DirectX 12", crate::graphics::Mode::Auto => tr("자동", "Auto") };
            ui.label(tf!("지금 실행 중: {}", "Currently running: {}", running));
            if std::env::var_os("WGPU_BACKEND").is_some() {
                ui.label(egui::RichText::new(tr("환경 변수 WGPU_BACKEND가 정한 방식입니다.", "Chosen by the WGPU_BACKEND environment variable.")).weak().small());
            }
            if self.wanted_mode != self.running_mode {
                ui.label(egui::RichText::new(tr("고른 방식은 다음 실행부터 적용됩니다.", "The chosen mode applies from the next start.")).weak().small());
            }
            ui.label(egui::RichText::new(tr("고른 방식으로 시작하지 못하면 다음 실행은 DirectX 12로 돌아갑니다.", "If the chosen mode fails to start, the next start goes back to DirectX 12.")).weak().small());
        });
        card(ui, tr("업데이트", "Updates"), |ui| {
            let mut auto = self.auto_check.enabled;
            row(ui, tr("새 버전 자동 확인", "Check for new versions"), tr("켤 때마다 GitHub에 확인해 알려 줍니다. 설치는 직접 누릅니다", "Asks GitHub at every start and tells you. You choose when to install"), |ui| {
                if switch(ui, &mut auto).changed() {
                    self.set_auto_check(auto);
                }
            });
        });
    }

    fn settings_fileops(&mut self, ui: &mut egui::Ui) {
        card(ui, tr("복사 및 이동", "Copy and move"), |ui| {
            ui.label(tr("이름이 겹칠 때 기본 선택", "Default when names conflict"));
            ui.label(egui::RichText::new(tr("충돌 화면에서 처음 골라져 있는 항목입니다. 항목마다 바꿀 수 있습니다", "Preselected in the conflict dialog; changeable per item")).weak().small());
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [(0u8, tr("둘 다 유지", "Keep both")), (1, tr("바꾸기", "Replace")), (2, tr("건너뛰기", "Skip")), (3, tr("(1) 붙이기", "Add (1)"))] {
                    if ui.selectable_label(self.conflict_default == value, label).clicked() {
                        self.conflict_default = value;
                        self.save_setting("conflict-default-v1.txt", &value.to_string());
                    }
                }
            });
            ui.label(egui::RichText::new(tr("같은 드라이브에서는 이동, 다른 드라이브로는 복사가 기본입니다. Ctrl을 누르고 끌면 복사, Shift를 누르면 이동으로 바뀝니다.", "Same drive moves, other drives copy. Ctrl-drag copies, Shift-drag moves.")).weak().small());
        });
    }

    fn settings_menu(&mut self, ui: &mut egui::Ui) {
        card(ui, tr("우클릭 메뉴", "Right-click menu"), |ui| {
            let mut extra = self.windows_menu_extra;
            row(ui, tr("'Windows 메뉴 더 보기' 표시", "Show 'More Windows options'"), tr("자체 기능을 먼저 보여 주고, Windows 및 다른 프로그램 항목은 구분선 아래에 둡니다", "Own features first; Windows and other programs below a separator"), |ui| {
                if switch(ui, &mut extra).changed() {
                    self.windows_menu_extra = extra;
                    self.save_setting("windows-menu-extra-v1.txt", if extra { "on" } else { "off" });
                }
            });
            ui.label(egui::RichText::new(tr("열기, 복사, 잘라내기, 붙여넣기, 이름 변경, 삭제는 항상 표시됩니다.", "Open, copy, cut, paste, rename and delete are always shown.")).weak().small());
        });
        let mut changed = false;
        for (title, layout) in [
            (tr("파일·폴더를 우클릭할 때", "Right-clicking a file or folder"), &mut self.item_menu_layout),
            (tr("빈 곳을 우클릭할 때", "Right-clicking empty space"), &mut self.folder_menu_layout),
        ] {
            card(ui, title, |ui| changed |= menu_editor(ui, title, layout));
        }
        if changed {
            self.save_menu_layout();
        }
    }

    pub(crate) fn save_menu_layout(&mut self) {
        let text = self.item_menu_layout.serialize("item") + &self.folder_menu_layout.serialize("folder");
        self.save_setting(MENU_FILE_NAME, &text);
    }

    fn settings_look(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        card(ui, tr("인터페이스 배율", "Interface scale"), |ui| {
            row(ui, tr("배율", "Scale"), tr("글자와 버튼 크기를 고정 배율로 바꿉니다", "Fixed scale for text and buttons"), |ui| {
                for pct in [80u32, 90, 100, 110, 125, 150] {
                    let current = (ctx.zoom_factor() * 100.0).round() as u32;
                    if ui.selectable_label(current == pct, format!("{pct}%")).clicked() {
                        ctx.set_zoom_factor(pct as f32 / 100.0);
                        self.save_setting("ui-scale-v1.txt", &pct.to_string());
                    }
                }
            });
        });
        card(ui, tr("테마", "Theme"), |ui| {
            ui.label(egui::RichText::new(tr("시스템은 Windows 설정을 따릅니다", "System follows the Windows setting")).weak().small());
            let current = ctx.options(|o| o.theme_preference);
            ui.horizontal(|ui| {
                for (label, value) in [
                    (tr("밝게", "Light"), egui::ThemePreference::Light),
                    (tr("어둡게", "Dark"), egui::ThemePreference::Dark),
                    (tr("시스템", "System"), egui::ThemePreference::System),
                ] {
                    if theme_card(ui, label, value, current == value).clicked() {
                        self.set_theme(&ctx, value);
                    }
                }
            });
        });
        card(ui, tr("목록과 미리보기", "List and preview"), |ui| {
            let percent = tf!("지금 {:.0}% · 목록에서 Ctrl+휠로도 바꿉니다", "Now {:.0}% · also Ctrl+wheel over the list", self.row_scale * 100.0);
            row(ui, tr("목록 크기", "List size"), &percent, |ui| {
                ui.add(egui::Slider::new(&mut self.row_scale, views::MIN_SCALE..=views::MAX_SCALE).show_value(false));
            });
            ui.separator();
            let mut pinned = self.info_pinned;
            row(ui, tr("상세 정보 항상 펼치기", "Always expand details"), tr("미리보기 아래의 파일 정보", "File information below the preview"), |ui| {
                if switch(ui, &mut pinned).changed() {
                    self.set_info_pinned(pinned);
                    if !pinned {
                        self.info_open = false;
                    }
                }
            });
        });
    }

    fn settings_browse(&mut self, ui: &mut egui::Ui) {
        card(ui, tr("표시할 항목", "Items to show"), |ui| {
            let mut hidden = self.show_hidden;
            row(ui, tr("숨김·시스템 파일 보기", "Show hidden and system files"), tr("Windows가 숨김으로 표시한 항목", "Items that Windows marks as hidden"), |ui| {
                if switch(ui, &mut hidden).changed() {
                    self.set_show_hidden(hidden);
                }
            });
        });
    }

    fn settings_search(&mut self, ui: &mut egui::Ui) {
        card(ui, tr("검색할 곳", "Where to search"), |ui| {
            ui.label(egui::RichText::new(tr("사용자 폴더는 항상 포함합니다. 더 넣을 드라이브를 켜세요.", "Your user folder is always included. Turn on extra drives.")).weak().small());
            for d in mypc::drives() {
                if !matches!(d.kind, mypc::DriveKind::Local | mypc::DriveKind::Removable) {
                    continue;
                }
                ui.separator();
                let mut on = self.index_drives.contains(&d.root);
                row(ui, &d.display_name(), "", |ui| {
                    if switch(ui, &mut on).changed() {
                        self.set_index_drive(d.root.clone(), on);
                    }
                });
            }
        });
        card(ui, tr("색인", "Index"), |ui| {
            let status = if !self.index_on {
                tr("꺼짐 · 메모리를 덜 쓰고 파일 검색은 안 됩니다", "Off · uses less memory, file search is unavailable").to_string()
            } else {
                let state = if self.indexing_done { tr("색인 완료", "Index ready") } else { tr("색인 중…", "Indexing…") };
                tf!("{state} · 항목 {}개", "{state} · {} items", self.indexed_count; state)
            };
            let status = match self.index_secs {
                Some(secs) if self.index_on && self.indexing_done => {
                    let how = if self.ntfs_index && !self.ntfs_failed { " · NTFS" } else { "" };
                    status + &tf!(" · 걸린 시간 {:.1}초{how}", " · took {:.1}s{how}", secs; how)
                }
                _ => status,
            };
            row(ui, tr("검색 색인", "Search index"), &status, |ui| {
                let mut on = self.index_on;
                if switch(ui, &mut on).changed() {
                    self.set_index_on(on);
                }
                if self.index_on && ui.button(tr("지금 다시 색인", "Reindex now")).clicked() {
                    self.reindex();
                }
            });
            if !self.index_on {
                return;
            }
            let mut ntfs = self.ntfs_index;
            row(ui, tr("NTFS 빠른 색인", "Fast NTFS index"), tr("켤 때, 시작할 때, 다시 색인할 때 Windows 관리자 확인 창이 뜹니다", "Windows asks for administrator approval when turned on, at startup and on reindex"), |ui| {
                if switch(ui, &mut ntfs).changed() {
                    self.set_ntfs_index(ntfs);
                }
            });
            if self.ntfs_failed {
                ui.label(egui::RichText::new(tr("권한이 없어 일반 방식으로 색인했습니다.", "Not approved; indexed the ordinary way.")).weak().small());
            }
            ui.label(egui::RichText::new(tr("추가한 드라이브의 변경은 다시 색인할 때 반영됩니다.", "Changes on extra drives appear after reindexing.")).weak().small());
            ui.separator();
            row(ui, tr("색인 최대 개수", "Index limit"), tr("늘리면 메모리를 더 씁니다", "A higher limit uses more memory"), |ui| {
                for (label, limit) in [(tr("300만", "3M"), 3_000_000), (tr("150만", "1.5M"), 1_500_000), (tr("60만", "600K"), indexer::MAX_INDEXED_FILES)] {
                    if ui.selectable_label(self.index_limit == limit, label).clicked() && self.index_limit != limit {
                        self.set_index_limit(limit);
                    }
                }
            });
        });
        card(ui, tr("검색에서 뺄 폴더", "Folders excluded from search"), |ui| {
            ui.label(egui::RichText::new(tr("폴더 이름(예: backup)이나 전체 경로를 넣습니다.", "Enter a folder name (e.g. backup) or a full path.")).weak().small());
            let mut remove = None;
            for rule in &self.excluded {
                ui.horizontal(|ui| {
                    if ui.small_button("×").on_hover_text(tr("다시 검색에 넣기", "Include in search again")).clicked() {
                        remove = Some(rule.clone());
                    }
                    ui.label(rule);
                });
            }
            if let Some(rule) = remove {
                self.set_excluded(&rule, false);
            }
            let mut add = None;
            ui.horizontal(|ui| {
                let resp = ui.add(egui::TextEdit::singleline(&mut self.exclude_input).desired_width(240.0));
                self.exclude_box_id = Some(resp.id);
                let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(tr("추가", "Add")).clicked() || entered {
                    add = Some(std::mem::take(&mut self.exclude_input));
                }
                if ui.button(tr("폴더 고르기…", "Choose folder…")).clicked() {
                    add = rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
                }
            });
            if let Some(rule) = add {
                self.set_excluded(&rule, true);
            }
            ui.add_space(4.0);
            ui.collapsing(tr("항상 빼는 폴더 (프로그램이 쉬지 않고 쓰는 곳)", "Always excluded (folders that programs write constantly)"), |ui| {
                ui.label(egui::RichText::new(indexer::SKIP_DIRS.join(", ")).weak());
                ui.label(egui::RichText::new(tr("추가 드라이브에서는 맨 위의 Windows 폴더도 뺍니다.", "On extra drives the top-level Windows folder is excluded too.")).weak());
            });
        });
    }

    fn settings_keys(&mut self, ui: &mut egui::Ui) {
        card(ui, tr("바꿀 수 있는 단축키", "Shortcuts you can change"), |ui| {
            ui.label(egui::RichText::new(tr("키 단추를 누른 뒤 새 키를 누릅니다. Esc는 취소, ×는 지우기.", "Click a key button, then press the new key. Esc cancels, × clears.")).weak().small());
            if !self.keys_note.is_empty() {
                ui.colored_label(ui.visuals().warn_fg_color, &self.keys_note);
            }
            for &(cmd, _, ko, en) in keymap::ALL.iter() {
                let name = tr(ko, en);
                ui.separator();
                let waiting = self.capturing == Some(cmd);
                let current = self.keys.label(cmd);
                let text = if waiting {
                    tr("키를 누르세요…", "Press a key…").to_string()
                } else if current.is_empty() {
                    tr("설정 안 됨", "Not set").to_string()
                } else {
                    current
                };
                row(ui, name, "", |ui| {
                    if ui.small_button("×").on_hover_text(tr("단축키 지우기", "Clear shortcut")).clicked() {
                        self.keys.set(cmd, None);
                        self.save_keys();
                    }
                    if ui.selectable_label(waiting, egui::RichText::new(text).monospace()).clicked() {
                        self.capturing = Some(cmd);
                        self.keys_note.clear();
                    }
                });
            }
        });
        card(ui, tr("고정된 키", "Fixed keys"), |ui| {
            for (i, &(name, name_en, keys, keys_en)) in FIXED_KEYS.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                row(ui, tr(name, name_en), "", |ui| {
                    ui.label(egui::RichText::new(tr(keys, keys_en)).monospace());
                });
            }
        });
    }
}

/// 메뉴 항목의 표시 여부와 순서를 바꾸는 목록. 바꿨으면 true.
fn menu_editor(ui: &mut egui::Ui, id: &str, layout: &mut menu_layout::Layout) -> bool {
    let mut changed = false;
    let mut shift = None;
    ui.label(egui::RichText::new(tr("체크를 끄면 메뉴에서 숨기고, ▲▼로 순서를 바꿉니다", "Untick to hide; use ▲▼ to reorder")).weak().small());
    ui.push_id(id, |ui| {
        let last = layout.0.len().saturating_sub(1);
        for (at, (item, on)) in layout.0.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(at > 0, egui::Button::new("▲").small()).clicked() {
                    shift = Some((at, true));
                }
                if ui.add_enabled(at < last, egui::Button::new("▼").small()).clicked() {
                    shift = Some((at, false));
                }
                // 'Windows 메뉴 더 보기'는 위의 스위치로 켜고 끈다.
                let fixed = menu_layout::locked(item) || *item == "windows";
                changed |= ui.add_enabled(!fixed, egui::Checkbox::new(on, menu_label(item))).changed();
            });
        }
    });
    if let Some((at, up)) = shift {
        layout.shift(at, up);
        changed = true;
    }
    changed
}
