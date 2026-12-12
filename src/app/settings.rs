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

impl App {
    /// 새 버전이 있는지 GitHub에 묻는다. 사용자가 눌렀을 때만 부른다.
    pub(crate) fn check_for_update(&mut self, ctx: &egui::Context) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint();
        });
        self.update_rx = Some(rx);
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
            self.fileop_msg = Some(tf!("미리보기 설정 저장 실패: {e}", "Could not save the preview setting: {e}"));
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
            self.fileop_msg = Some(tf!("테마 설정 저장 실패: {e}", "Could not save the theme setting: {e}"));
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
            self.fileop_msg = Some(tf!("분할 설정 저장 실패: {e}", "Could not save the split setting: {e}"));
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
            self.fileop_msg = Some(tf!("검색 드라이브 저장 실패: {e}", "Could not save search drives: {e}"));
        }
        self.reindex();
    }

    pub(crate) fn set_index_limit(&mut self, limit: usize) {
        self.index_limit = limit;
        self.save_setting(LIMIT_FILE_NAME, &limit.to_string());
        self.reindex();
    }

    /// 화면 언어를 바꾸고 기억한다.
    pub(crate) fn set_language(&mut self, english: bool) {
        lang::set_english(english);
        self.save_setting(LANGUAGE_FILE_NAME, if english { "en" } else { "ko" });
        // "내 PC" 목록의 제목과 종류는 만들 때 정해지므로 다시 만든다.
        self.refresh_all_panels();
        self.path_popup = None;
    }

    pub(crate) fn save_setting(&mut self, name: &str, text: &str) {
        let file = self.cache_file.with_file_name(name);
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
        if let Err(e) = written {
            self.fileop_msg = Some(tf!("설정 저장 실패: {e}", "Could not save the setting: {e}"));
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
                tf!("'{name}'에서 쓰던 키라서 그쪽은 비웠습니다.", "That key was used by '{name}', so it was cleared there.")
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
        }
        self.cache_loaded_count = 0;
        self.find.results = Vec::new();
        self.find.key = Default::default();
        self.recompute_search();
    }

    /// 색인을 처음부터 다시 읽는다. 끝날 때까지는 기존 색인으로 검색된다.
    pub(crate) fn reindex(&mut self) {
        if !self.index_on {
            return;
        }
        self.index_rx = indexer::start_indexing(self.home.clone(), self.index_drives.clone(), self.excluded.clone(), self.index_limit);
        self.index.begin_scan();
        self.indexing_done = false;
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
            self.fileop_msg = Some(tf!("보기 설정 저장 실패: {e}", "Could not save the view setting: {e}"));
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
            self.fileop_msg = Some(tf!("제외 폴더 저장 실패: {e}", "Could not save excluded folders: {e}"));
        }
        self.drop_excluded();
        self.reindex();
    }

    /// 도움말·프로그램 정보 창.
    pub(crate) fn info_windows(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new(tr("사용 방법", "How to use")).id(egui::Id::new("help_window")).open(&mut open).collapsible(false).resizable(true).default_width(420.0).show(ctx, |ui| {
            ui.label(egui::RichText::new(tr("선택", "Selection")).strong());
            ui.label(tr("Ctrl+클릭: 하나씩 추가·해제 / Shift+클릭: 범위 선택 / Ctrl+A: 모두 선택", "Ctrl+click: add or remove one / Shift+click: range / Ctrl+A: all"));
            ui.label(tr("↑ ↓: 이동 (Shift와 함께면 범위 선택) / Home·End·PageUp·PageDown / Enter: 열기 / Backspace: 상위 폴더", "↑ ↓: move (with Shift: range) / Home·End·PageUp·PageDown / Enter: open / Backspace: up"));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr("파일 작업", "File operations")).strong());
            ui.label(tr("Ctrl+C·X·V: 복사·잘라내기·붙여넣기 / F2: 이름 변경 / Delete: 삭제 / 우클릭: 같은 명령 메뉴", "Ctrl+C·X·V: copy, cut, paste / F2: rename / Delete: delete / right-click: same commands"));
            ui.label(tr("다른 패널로 끌어놓으면 이동, Ctrl을 누르고 끌면 복사합니다.", "Drag to another panel to move. Hold Ctrl to copy."));
            ui.label(tr("탐색기 등 다른 프로그램에서 파일을 끌어다 놓으면 활성 패널에 복사됩니다.", "Files dropped from Explorer or other apps are copied to the active panel."));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr("탭과 패널", "Tabs and panels")).strong());
            ui.label(tr("Ctrl+T: 새 탭 / Ctrl+W: 탭 닫기 / Ctrl+Tab: 다음 탭 / 폴더를 휠 클릭: 새 탭으로 열기", "Ctrl+T: new tab / Ctrl+W: close tab / Ctrl+Tab: next tab / middle-click a folder: open in new tab"));
            ui.label(tr("보기 메뉴에서 화면 분할(1~4)·미리보기 위치·좌우 비교를 바꿉니다.", "Use the View menu for split view (1–4), preview position and compare."));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr("주소창과 압축 파일", "Address bar and archives")).strong());
            ui.label(tr("주소줄 오른쪽 ▼에서 즐겨찾기·내 PC·드라이브를 고르고, 주소줄에는 경로를 직접 입력할 수 있습니다.", "Pick favorites, This PC or a drive with ▼ beside the address bar, or type a path."));
            ui.label(tf!("{}: 빠른 검색 / {}: 검색 창 / {}: 설정 (설정 → 단축키에서 바꿉니다)", "{}: quick search / {}: search window / {}: settings (change in Settings → Shortcuts)",
                self.keys.label(keymap::Cmd::QuickSearch),
                self.keys.label(keymap::Cmd::FindWindow),
                self.keys.label(keymap::Cmd::Settings),
            ));
            ui.label(tr("zip·cbz·7z 파일은 더블클릭으로 열고, 우클릭으로 풀고, 다른 패널로 끌어 꺼냅니다.", "Open zip, cbz and 7z with a double-click, extract with right-click, or drag items to another panel."));
        });
        self.show_help = open;
        if let Some(status) = self.update_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.update_status = Some(status);
            self.update_rx = None;
        }
        let mut open = self.show_about;
        egui::Window::new(tr("프로그램 정보", "About")).id(egui::Id::new("about_window")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading("R.S AllDir");
            ui.label(tf!("버전 {}", "Version {}", env!("CARGO_PKG_VERSION")));
            ui.horizontal(|ui| {
                let checking = self.update_rx.is_some();
                if ui.add_enabled(!checking, egui::Button::new(tr("업데이트 확인", "Check for updates"))).clicked() {
                    self.check_for_update(ui.ctx());
                }
                if checking {
                    ui.label(tr("확인 중…", "Checking…"));
                } else {
                    match &self.update_status {
                        Some(update::Status::Newer(v)) => {
                            ui.label(tf!("새 버전 {v}이 있습니다.", "Version {v} is available."));
                            ui.hyperlink_to(tr("내려받기 페이지", "Download page"), update::LATEST_URL);
                        }
                        Some(update::Status::Latest) => {
                            ui.label(tr("최신 버전입니다.", "You have the latest version."));
                        }
                        Some(update::Status::Failed) => {
                            ui.label(tr("확인하지 못했습니다. 인터넷 연결을 확인해 주세요.", "Could not check. See your internet connection."));
                        }
                        None => {}
                    }
                }
            });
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
            self.fileop_msg = Some(tf!("미리보기 설정 저장 실패: {e}", "Could not save the preview setting: {e}"));
        }
    }
}
