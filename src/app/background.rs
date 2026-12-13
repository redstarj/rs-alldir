//! 트레이 상주: 닫으면 숨기고, 전역 단축키로 검색만 띄운다.

use crate::lang::tr;
use crate::*;

/// `state_hold`: 검색 창 크기인 동안 계속 건너뛴다.
pub(crate) const HELD: u8 = u8::MAX;

const SEARCH_SIZE: egui::Vec2 = egui::vec2(1040.0, 640.0);

impl App {
    /// 저장한 설정대로 트레이를 켜거나 끈다. 창 핸들이 없으면(테스트) 아무것도 하지 않는다.
    pub(crate) fn apply_tray(&mut self, ctx: &egui::Context) {
        self.tray = None;
        if let (true, Some(main)) = (self.tray_enabled, self.main_hwnd) {
            self.tray = tray::start(ctx.clone(), main, self.hotkey);
            if self.tray.is_none() {
                self.fileop_msg = Some(tr("트레이 아이콘을 만들 수 없습니다.", "Could not create the tray icon.").to_string());
            }
        }
    }

    pub(crate) fn set_tray(&mut self, ctx: &egui::Context, on: bool) {
        self.tray_enabled = on;
        self.save_setting(TRAY_FILE_NAME, if on { "on" } else { "off" });
        // 트레이가 없으면 숨어서 시작한 창을 다시 꺼낼 방법이 없다.
        if !on && tray::autostart_enabled() {
            self.set_autostart(ctx, false);
        }
        self.apply_tray(ctx);
    }

    pub(crate) fn set_hotkey(&mut self, ctx: &egui::Context, hotkey: tray::Hotkey) {
        self.hotkey = hotkey;
        self.save_setting(HOTKEY_FILE_NAME, hotkey.id());
        self.apply_tray(ctx);
    }

    /// Windows 시작 시 실행. 켜면 트레이도 함께 켠다.
    pub(crate) fn set_autostart(&mut self, ctx: &egui::Context, on: bool) {
        if let Err(e) = tray::set_autostart(on) {
            self.fileop_msg = Some(tf!("시작 프로그램 설정 실패: {e}", "Could not change the startup entry: {e}"; e));
            return;
        }
        if on && !self.tray_enabled {
            self.set_tray(ctx, true);
        }
    }

    /// 트레이에서 온 일과 창 닫기를 처리한다.
    pub(crate) fn run_background(&mut self, ctx: &egui::Context) {
        if let Some(frames) = self.hide_after.take() {
            // eframe은 첫 화면을 그린 뒤 창을 보이게 하므로 그다음에 숨긴다.
            if frames == 0 {
                self.hide_to_tray(ctx);
            } else {
                self.hide_after = Some(frames - 1);
                ctx.request_repaint();
            }
        }
        let events: Vec<tray::Event> = self.tray.as_ref().map_or_else(Vec::new, |t| t.events.try_iter().collect());
        for event in events {
            self.tray_event(ctx, event);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.tray.is_some() && !self.quitting {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray(ctx);
            } else if !self.file_jobs.is_empty() {
                // 지금 끝내면 복사하던 파일이 반쯤 남는다.
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.quitting = false;
                self.fileop_msg = Some(tr("파일 작업이 끝난 뒤에 닫을 수 있습니다. 진행창에서 취소할 수 있습니다.", "You can close after the file operation ends. You can cancel it in the progress window.").to_string());
            }
        }
    }

    pub(crate) fn tray_event(&mut self, ctx: &egui::Context, event: tray::Event) {
        match event {
            tray::Event::Search { was_hidden } => {
                if was_hidden || self.search_only {
                    self.enter_search_only(ctx);
                } else {
                    self.open_find();
                }
            }
            tray::Event::Open { was_hidden } => {
                if self.search_only {
                    self.find.open = false;
                }
                if self.search_only || self.state_hold == HELD {
                    self.leave_search_only(ctx);
                } else if was_hidden {
                    self.restore_window(ctx);
                }
            }
            tray::Event::Quit => {
                self.leave_search_only(ctx);
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            tray::Event::HotkeyTaken => {
                self.fileop_msg = Some(tr("검색 단축키를 다른 프로그램이 쓰고 있습니다. 설정 → 일반에서 바꾸세요.", "Another program uses the search hotkey. Change it in Settings → General.").to_string());
            }
        }
    }

    pub(crate) fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.search_only = false;
        self.find.open = false;
        self.slideshow_playing = false;
        match self.main_hwnd {
            Some(main) => tray::hide_window(main),
            None => ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false)),
        }
    }

    /// 창 전체를 검색 화면으로 바꾼다.
    pub(crate) fn enter_search_only(&mut self, ctx: &egui::Context) {
        self.search_only = true;
        self.state_hold = HELD;
        self.open_find();
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(SEARCH_SIZE));
        if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
            let at = ((monitor - SEARCH_SIZE) / 2.0).max(egui::Vec2::ZERO);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at.to_pos2()));
        }
    }

    pub(crate) fn leave_search_only(&mut self, ctx: &egui::Context) {
        self.search_only = false;
        // 검색 화면에서 Esc로 숨은 뒤에도 창은 검색 창 크기로 남아 있다.
        if self.state_hold == HELD {
            self.restore_window(ctx);
        }
    }

    /// 마지막으로 알던 탐색기 창의 위치와 크기로 되돌린다.
    fn restore_window(&mut self, ctx: &egui::Context) {
        // 기억한 자리가 없으면(처음부터 트레이로 시작) 기본 크기로 화면 안에 연다.
        let w = self.win_normal.unwrap_or(winstate::WindowState { pos: None, size: (1500.0, 864.0), maximized: false });
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w.size.0, w.size.1)));
        let pos = w.pos.map_or(egui::pos2(60.0, 40.0), |p| egui::pos2(p.0, p.1));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(w.maximized));
        // 크기가 실제로 바뀔 때까지 두 화면을 기다린다.
        self.state_hold = 2;
    }

    /// 검색만 띄운 화면. Esc를 누르면 트레이로 돌아가고, 폴더로 이동하면 탐색기가 된다.
    pub(crate) fn search_only_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| self.find_ui(ui));
        // `find_ui`가 Esc를 받으면 검색을 닫는다.
        if self.search_only && !self.find.open {
            self.hide_to_tray(ctx);
        }
    }
}
