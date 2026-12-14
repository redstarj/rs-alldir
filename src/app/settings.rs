//! 설정 값 바꾸기와 저장, 도움말·프로그램 정보 창.

use crate::lang::tr;
use crate::*;

const REPOSITORY: &str = "https://github.com/redstarj/rs-alldir";

/// `CHANGELOG.md`를 실행 파일에 넣어 그대로 보여준다.
pub(crate) fn version_history(ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("version_history").max_height(260.0).show(ui, |ui| {
            for line in include_str!("../../CHANGELOG.md").lines().skip(1) {
                if let Some(version) = line.strip_prefix("## ") {
                    ui.add_space(4.0);
                    ui.strong(version);
                } else if let Some(item) = line.strip_prefix("- ") {
                    ui.label(format!("• {item}"));
                }
            }
        });
    });
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 도움말 메뉴에서 여는 창.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum InfoWindow {
    Help,
    Update,
    About,
}

impl App {
    /// 새 버전이 있는지 GitHub에 묻는다. 사용자가 눌렀을 때만 부른다.
    pub(crate) fn check_for_update(&mut self, ctx: &egui::Context) {
        if matches!(self.update, update::Flow::Checking(_) | update::Flow::Installing(_) | update::Flow::Installed(Ok(()))) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint();
        });
        self.update = update::Flow::Checking(rx);
    }

    fn install_update(&mut self, ctx: &egui::Context, version: String) {
        let Ok(exe) = std::env::current_exe() else {
            self.update = update::Flow::Installed(Err("current_exe".to_string()));
            return;
        };
        let portable = exe.parent().is_some_and(|d| d.join("portable.txt").exists());
        self.update_exe = Some(exe.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::install(&version, &exe, portable));
            ctx.request_repaint();
        });
        self.update = update::Flow::Installing(rx);
    }

    /// 오늘 아직 안 했으면 새 버전을 조용히 확인한다. 실패하면 한 시간 뒤에 다시.
    pub(crate) fn run_auto_check(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.auto_rx {
            if let Ok(status) = rx.try_recv() {
                self.auto_rx = None;
                self.auto_checked(status, &today());
            }
            return;
        }
        let recently = self.auto_tried.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(3600));
        // 시험은 네트워크를 쓰지 않는다.
        if cfg!(test) || recently || !self.auto_check.due(&today(), self.auto_done) {
            return;
        }
        self.auto_tried = Some(std::time::Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint();
        });
        self.auto_rx = Some(rx);
    }

    /// 확인 결과를 기억한다.
    pub(crate) fn auto_checked(&mut self, status: update::Status, today: &str) {
        if let update::Status::Newer(v) | update::Status::Latest(v) = status {
            self.auto_done = true;
            self.auto_check.day = today.to_string();
            self.auto_check.seen = v;
            self.save_auto_check();
        }
    }

    pub(crate) fn set_auto_check(&mut self, on: bool) {
        self.auto_check.enabled = on;
        self.save_auto_check();
    }

    fn save_auto_check(&mut self) {
        let file = self.cache_file.with_file_name(UPDATE_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.auto_check.serialize()));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("설정 저장 실패: {e}", "Could not save the setting: {e}"; e));
        }
    }

    /// 알림을 눌렀을 때: 업데이트 창을 새 버전이 보이는 상태로 연다.
    pub(crate) fn open_update_notice(&mut self, version: String) {
        self.open_info(InfoWindow::Update);
        if matches!(self.update, update::Flow::Idle | update::Flow::Done(_)) {
            self.update = update::Flow::Done(update::Status::Newer(version));
        }
    }

    /// 새 버전으로 다시 켠다. 새 프로그램은 이 프로그램이 끝나기를 기다린다.
    fn restart_after_update(&mut self, ctx: &egui::Context) {
        let Some(exe) = self.update_exe.clone() else { return };
        match std::process::Command::new(exe).args(["--wait-pid", &std::process::id().to_string()]).spawn() {
            Ok(_) => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.update = update::Flow::Installed(Err(e.to_string())),
        }
    }

    fn update_window(&mut self, ctx: &egui::Context) {
        let arrived = match &self.update {
            update::Flow::Checking(rx) => rx.try_recv().ok().map(update::Flow::Done),
            update::Flow::Installing(rx) => rx.try_recv().ok().map(update::Flow::Installed),
            _ => None,
        };
        if let Some(next) = arrived {
            self.update = next;
        }
        let mut open = self.show_update;
        let (mut check, mut install, mut restart) = (false, None, false);
        egui::Window::new(tr("업데이트 확인", "Check for updates")).id(egui::Id::new("update_window")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_min_width(340.0);
            let here = env!("CARGO_PKG_VERSION");
            let published = match &self.update {
                update::Flow::Done(update::Status::Newer(v)) => v.clone(),
                update::Flow::Done(update::Status::Latest(v)) => v.clone(),
                update::Flow::Checking(_) => tr("확인 중…", "Checking…").to_string(),
                _ => "—".to_string(),
            };
            egui::Grid::new("update_versions").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                ui.label(tr("설치된 버전", "Installed version"));
                ui.strong(here);
                ui.end_row();
                ui.label(tr("GitHub 최신 버전", "Latest on GitHub"));
                ui.strong(published);
                ui.end_row();
            });
            ui.separator();
            match &self.update {
                update::Flow::Idle => check = ui.button(tr("확인하기", "Check now")).clicked(),
                update::Flow::Checking(_) => {
                    ui.spinner();
                }
                update::Flow::Done(update::Status::Newer(v)) => {
                    ui.colored_label(ui.visuals().warn_fg_color, tr("새 버전이 있습니다.", "A new version is available."));
                    ui.horizontal(|ui| {
                        if ui.button(tr("지금 업데이트", "Update now")).clicked() {
                            install = Some(v.clone());
                        }
                        ui.hyperlink_to(tr("릴리스 페이지 열기", "Open the release page"), update::LATEST_URL);
                    });
                    ui.label(egui::RichText::new(tr("내려받아 설치합니다. 설정은 그대로 남습니다.", "Downloads and installs it. Your settings are kept.")).weak().small());
                }
                update::Flow::Done(update::Status::Latest(_)) => {
                    ui.label(tr("최신 버전입니다.", "You have the latest version."));
                    ui.hyperlink_to(tr("릴리스 페이지 열기", "Open the release page"), update::LATEST_URL);
                }
                update::Flow::Done(update::Status::Failed) => {
                    ui.colored_label(ui.visuals().error_fg_color, tr("확인하지 못했습니다. 인터넷 연결을 확인해 주세요.", "Could not check. See your internet connection."));
                    check = ui.button(tr("다시 확인", "Check again")).clicked();
                }
                update::Flow::Installing(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("내려받아 설치하는 중…", "Downloading and installing…"));
                    });
                }
                update::Flow::Installed(Ok(())) => {
                    ui.label(tr("설치했습니다. 다시 시작하면 적용됩니다.", "Installed. It takes effect after a restart."));
                    restart = ui.button(tr("지금 다시 시작", "Restart now")).clicked();
                }
                update::Flow::Installed(Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, tf!("설치하지 못했습니다: {e}", "Could not install: {e}"; e));
                    ui.hyperlink_to(tr("릴리스 페이지에서 직접 받기", "Download from the release page"), update::LATEST_URL);
                }
            }
        });
        self.show_update = open;
        if check {
            self.check_for_update(ctx);
        }
        if let Some(version) = install {
            self.install_update(ctx, version);
        }
        if restart {
            self.restart_after_update(ctx);
        }
    }

    /// 미리보기를 끄거나, 끈 상태면 직전 위치로 다시 켠다.
    pub(crate) fn toggle_preview(&mut self) {
        if self.preview_pos == PreviewPos::Off {
            let back = self.preview_prev;
            self.set_preview_pos(back);
        } else {
            self.preview_prev = self.preview_pos;
            self.set_preview_pos(PreviewPos::Off);
        }
    }

    /// '시작할 때 이전 탭 복원' 선택을 바꾸고 저장한다.
    pub(crate) fn set_restore_tabs(&mut self, on: bool) {
        self.restore_tabs = on;
        let file = self.cache_file.with_file_name(STARTUP_FILE_NAME);
        let _ = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "restore" } else { "mypc" }));
    }

    /// 미리보기 위치를 바꾸고 저장한다.
    pub(crate) fn set_preview_pos(&mut self, pos: PreviewPos) {
        self.preview_pos = pos;
        let text = match pos {
            PreviewPos::Right => "right",
            PreviewPos::Bottom => "bottom",
            PreviewPos::Off => "off",
        };
        let file = self.cache_file.with_file_name(PREVIEW_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("미리보기 설정 저장 실패: {e}", "Could not save the preview setting: {e}"; e));
        }
    }

    /// 테마를 바꾸고 저장한다.
    pub(crate) fn set_theme(&mut self, ctx: &egui::Context, theme: egui::ThemePreference) {
        ctx.set_theme(theme);
        let text = match theme {
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::System => "system",
        };
        let file = self.cache_file.with_file_name(THEME_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("테마 설정 저장 실패: {e}", "Could not save the theme setting: {e}"; e));
        }
    }

    /// 보이는 패널 수를 바꾸고 저장한다.
    pub(crate) fn set_panel_count(&mut self, count: usize) {
        self.panel_count = count.clamp(1, 4);
        for i in self.panel_count..4 {
            self.panels[i].clear_selection();
            self.panel_rects[i] = egui::Rect::NOTHING;
        }
        if self.active_panel >= self.panel_count {
            self.active_panel = 0;
        }
        if self.target_panel >= self.panel_count {
            self.target_panel = self.panel_count - 1;
        }
        let file = self.cache_file.with_file_name(LAYOUT_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, self.panel_count.to_string()));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("분할 설정 저장 실패: {e}", "Could not save the split setting: {e}"; e));
        }
    }

    /// 검색에 드라이브를 넣거나 빼고 다시 색인한다.
    pub(crate) fn set_index_drive(&mut self, root: PathBuf, on: bool) {
        self.index_drives.retain(|p| *p != root);
        if on {
            self.index_drives.push(root);
        }
        let file = self.cache_file.with_file_name(DRIVES_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&self.index_drives)));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("검색 드라이브 저장 실패: {e}", "Could not save search drives: {e}"; e));
        }
        self.reindex();
    }

    pub(crate) fn set_index_limit(&mut self, limit: usize) {
        self.index_limit = limit;
        self.save_setting(LIMIT_FILE_NAME, &limit.to_string());
        self.reindex();
    }

    /// 화면 언어를 바꾸고 기억한다. `code`는 `ko`, `en` 또는 언어 파일 이름.
    pub(crate) fn set_language(&mut self, code: &str) {
        self.lang_code = lang::apply(&self.lang_dir, code);
        self.save_setting(LANGUAGE_FILE_NAME, code);
        self.language_changed();
    }

    /// 언어 파일을 다시 읽는다 (파일을 고치거나 넣은 뒤).
    pub(crate) fn reload_languages(&mut self) {
        self.packs = lang::available(&self.lang_dir);
        if !["ko", "en"].contains(&self.lang_code.as_str()) {
            let code = self.lang_code.clone();
            self.lang_code = lang::apply(&self.lang_dir, &code);
        }
        self.language_changed();
    }

    fn language_changed(&mut self) {
        // "내 PC" 목록의 제목과 종류는 만들 때 정해지므로 다시 만든다.
        self.refresh_all_panels();
        self.path_popup = None;
        self.lang_note.clear();
        // 일본어·중국어 글꼴은 다음 화면에서 다시 등록한다.
        self.fonts_stale = true;
    }

    /// 번역할 사람에게 줄 틀 파일을 언어 폴더에 만든다.
    pub(crate) fn make_language_template(&mut self) {
        let file = self.lang_dir.join("template.txt");
        let written = std::fs::create_dir_all(&self.lang_dir)
            .and_then(|()| std::fs::write(&file, include_str!("../../assets/lang-template.txt")));
        self.lang_note = match written {
            Ok(()) => tf!("만들었습니다: {}", "Created: {}", file.display()),
            Err(e) => tf!("번역 파일을 만들 수 없습니다: {e}", "Cannot create the language file: {e}"; e),
        };
    }

    pub(crate) fn save_setting(&mut self, name: &str, text: &str) {
        let file = self.cache_file.with_file_name(name);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("설정 저장 실패: {e}", "Could not save the setting: {e}"; e));
        }
    }

    pub(crate) fn save_keys(&mut self) {
        let text = self.keys.serialize();
        self.save_setting(KEYS_FILE_NAME, &text);
    }

    /// 설정에서 새 단축키를 기다리는 동안 키 입력을 가져간다.
    pub(crate) fn capture_shortcut(&mut self, ctx: &egui::Context) {
        let Some(cmd) = self.capturing else { return };
        if !self.show_settings {
            // 테스트처럼 창 없이 지정한 경우가 아니면, 창을 닫으면 취소한다.
            if !cfg!(test) {
                self.capturing = None;
                return;
            }
        }
        let pressed = ctx.input_mut(|i| {
            let found = i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            });
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
            found
        });
        let Some((key, m)) = pressed else { return };
        use egui::Key;
        if key == Key::Escape {
            self.capturing = None;
            return;
        }
        if matches!(key, Key::Enter | Key::Backspace | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown) {
            self.keys_note = tr("방향키·Enter·Backspace는 목록 이동에 고정되어 있습니다.", "Arrow keys, Enter and Backspace are reserved for list navigation.").to_string();
            return;
        }
        let plain = !m.command && !m.ctrl && !m.alt;
        let function_key = key.name().len() > 1 && key.name().starts_with('F');
        if plain && !function_key && key != Key::Delete {
            self.keys_note = tr("글자 키는 Ctrl 또는 Alt와 함께 눌러야 합니다.", "Letter keys need Ctrl or Alt.").to_string();
            return;
        }
        let mut modifiers = egui::Modifiers::NONE;
        if m.command || m.ctrl {
            modifiers |= egui::Modifiers::COMMAND;
        }
        if m.alt {
            modifiers |= egui::Modifiers::ALT;
        }
        if m.shift {
            modifiers |= egui::Modifiers::SHIFT;
        }
        let taken = self.keys.set(cmd, Some(egui::KeyboardShortcut::new(modifiers, key)));
        self.keys_note = match taken {
            Some(other) => {
                let name = keymap::ALL.iter().find(|a| a.0 == other).map_or("", |a| tr(a.2, a.3));
                tf!("'{name}'에서 쓰던 키라서 그쪽은 비웠습니다.", "That key was used by '{name}', so it was cleared there."; name)
            }
            None => String::new(),
        };
        self.capturing = None;
        self.save_keys();
    }

    /// 메모리를 덜 쓰는 Vulkan으로 그릴지 고른다. 다음에 켤 때부터 적용된다.
    pub(crate) fn set_vulkan(&mut self, on: bool) {
        self.vulkan = on;
        self.save_setting(crate::graphics::SETTING, if on { "vulkan" } else { "dx12" });
    }

    pub(crate) fn set_graphics_mode(&mut self, mode: crate::graphics::Mode) {
        self.wanted_mode = mode;
        self.vulkan = matches!(mode, crate::graphics::Mode::Auto | crate::graphics::Mode::Vulkan);
        self.save_setting(crate::graphics::SETTING, mode.as_str());
    }

    /// 색인을 켜고 끈다. 끄면 색인이 쓰던 메모리를 놓고, 저장해 둔 캐시 파일은 남긴다.
    pub(crate) fn set_index_on(&mut self, on: bool) {
        self.index_on = on;
        self.save_setting(INDEX_ON_FILE_NAME, if on { "on" } else { "off" });
        if on {
            self.reindex();
        } else {
            self.index = Default::default();
            // 받는 쪽을 버리면 색인 스레드가 스스로 멈춘다.
            self.index_rx = std::sync::mpsc::channel().1;
            self.indexing_done = true;
            self.indexed_count = 0;
            self.sync_drive_watches();
        }
        self.cache_loaded_count = 0;
        self.find.results = Vec::new();
        self.find.key = Default::default();
        self.recompute_search();
    }

    pub(crate) fn set_ntfs_index(&mut self, on: bool) {
        self.ntfs_index = on;
        self.ntfs_failed = false;
        self.save_setting(NTFS_FILE_NAME, if on { "on" } else { "off" });
        // 끌 때는 이미 읽은 색인을 그대로 쓴다.
        if on {
            self.reindex();
        }
    }

    /// 색인을 처음부터 다시 읽는다. 끝날 때까지는 기존 색인으로 검색된다.
    pub(crate) fn reindex(&mut self) {
        self.sync_drive_watches();
        if !self.index_on {
            return;
        }
        self.index_rx = indexer::start_indexing(self.home.clone(), self.index_drives.clone(), self.excluded.clone(), self.index_limit, self.ntfs_index);
        self.ntfs_failed = false;
        self.index.begin_scan();
        self.indexing_done = false;
        self.index_started = std::time::Instant::now();
        self.index_secs = None;
    }

    pub(crate) fn set_show_hidden(&mut self, on: bool) {
        self.show_hidden = on;
        for p in self.panels.iter_mut() {
            p.show_hidden = on;
            p.refresh();
        }
        let file = self.cache_file.with_file_name(HIDDEN_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "show" } else { "hide" }));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("보기 설정 저장 실패: {e}", "Could not save the view setting: {e}"; e));
        }
    }

    /// 색인에서 이 경로가 빠져야 하는지 (홈과 추가 드라이브 기준).
    pub(crate) fn is_excluded(&self, path: &std::path::Path) -> bool {
        let root = if path.starts_with(&self.home) {
            self.home.as_path()
        } else {
            self.index_drives.iter().find(|r| path.starts_with(r)).map_or(self.home.as_path(), |r| r.as_path())
        };
        indexer::excluded(&self.excluded, root, path)
    }

    /// 지금 색인에서 제외 대상을 바로 걷어낸다.
    pub(crate) fn drop_excluded(&mut self) {
        if self.excluded.is_empty() {
            return;
        }
        // `is_excluded`가 `self`를 읽으므로 색인을 잠시 꺼내 둔다.
        let mut index = std::mem::take(&mut self.index);
        let changed = index.retain(|item| !self.is_excluded(&item.path()));
        self.index = index;
        if !changed {
            return;
        }
        self.indexed_count = self.index.len();
        self.recompute_search();
    }

    /// 검색에서 뺄 폴더를 넣거나 뺀다.
    pub(crate) fn set_excluded(&mut self, rule: &str, on: bool) {
        let rule = rule.trim().trim_matches('"').to_string();
        if rule.is_empty() {
            return;
        }
        self.excluded.retain(|r| !r.eq_ignore_ascii_case(&rule));
        if on {
            self.excluded.push(rule);
        }
        let lines: Vec<PathBuf> = self.excluded.iter().map(PathBuf::from).collect();
        let file = self.cache_file.with_file_name(EXCLUDED_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, favorites::serialize(&lines)));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("제외 폴더 저장 실패: {e}", "Could not save excluded folders: {e}"; e));
        }
        self.drop_excluded();
        self.reindex();
    }

    /// 도움말 메뉴의 창을 연다. 한 번에 하나만 보이게 나머지는 닫는다.
    pub(crate) fn open_info(&mut self, window: InfoWindow) {
        self.show_help = window == InfoWindow::Help;
        self.show_update = window == InfoWindow::Update;
        self.show_about = window == InfoWindow::About;
    }

    /// 도움말·프로그램 정보 창.
    pub(crate) fn info_windows(&mut self, ctx: &egui::Context) {
        self.help_window(ctx);
        self.update_window(ctx);
        let mut open = self.show_about;
        egui::Window::new(tr("프로그램 정보", "About")).id(egui::Id::new("about_window")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading("R.S AllDir");
            ui.label(tf!("버전 {}", "Version {}", env!("CARGO_PKG_VERSION")));
            let label = if self.show_history { tr("버전 기록 닫기", "Close version history") } else { tr("버전 기록 보기", "Version history") };
            if ui.button(label).clicked() {
                self.show_history = !self.show_history;
            }
            if self.show_history {
                version_history(ui);
            }
            ui.add_space(4.0);
            ui.label(tr("멀티 패널·탭 파일 탐색기 + 이미지/PDF 미리보기 + 즉시 파일 검색", "Multi-panel, tabbed file explorer + image/PDF preview + instant file search"));
            ui.add_space(4.0);
            ui.label(tr("라이선스: MIT + Commons Clause (무료 사용, 판매 금지)", "License: MIT + Commons Clause (free to use, not to be sold)"));
            ui.label(tr("PDF 표시: PDFium  ·  화면: egui/eframe  ·  압축: zip, 7z", "PDF: PDFium  ·  UI: egui/eframe  ·  Archives: zip, 7z"));
            ui.label(egui::RichText::new(tr("설정은 사용자 폴더의 앱 데이터에 저장됩니다.", "Settings are saved in your user app data folder.")).weak());
            ui.hyperlink_to(tr("소스 코드 (GitHub)", "Source code (GitHub)"), REPOSITORY);
        });
        self.show_about = open;
    }

    pub(crate) fn set_info_pinned(&mut self, on: bool) {
        self.info_pinned = on;
        if on {
            self.info_open = true;
        }
        let file = self.cache_file.with_file_name(INFO_FILE_NAME);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, if on { "pinned" } else { "folded" }));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("미리보기 설정 저장 실패: {e}", "Could not save the preview setting: {e}"; e));
        }
    }
}
