//! 목록의 우클릭 메뉴: 항목 위와 빈 곳.

use crate::lang::tr;
use crate::*;

/// 우클릭 메뉴에서 고른 것.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MenuCmd {
    Open,
    OpenWith,
    OpenTab,
    Reveal,
    CopyPath,
    Shortcut,
    Zip,
    Properties,
    /// Windows 탐색기의 우클릭 메뉴를 그대로 띄운다.
    WindowsMenu,
    NewFolder,
    NewTextFile,
    Refresh,
    Terminal,
    Sort(panel::SortKey),
    Edit(EditCmd),
}

/// 메뉴를 그릴 때 알아야 하는 것.
pub(crate) struct ItemMenu {
    pub is_dir: bool,
    /// 압축 파일 안: 셸이 모르는 경로라 셸 명령은 뺀다.
    pub inside_archive: bool,
    pub my_pc: bool,
    pub selected: usize,
    pub can_paste: bool,
    pub windows_extra: bool,
    /// 보일 항목을 순서대로.
    pub layout: Vec<&'static str>,
}

fn item(ui: &mut egui::Ui, enabled: bool, label: &str, cmd: MenuCmd, picked: &mut Option<MenuCmd>) {
    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
        *picked = Some(cmd);
        ui.close();
    }
}

/// 설정 화면과 메뉴에서 같이 쓰는 항목 이름 (단축키 표시는 메뉴에서 붙인다).
pub(crate) fn menu_label(id: &str) -> &'static str {
    match id {
        "open" => tr("열기", "Open"),
        "open_tab" => tr("새 탭에서 열기", "Open in new tab"),
        "open_with" => tr("연결 프로그램", "Open with"),
        "reveal" => tr("탐색기에서 보기", "Show in Explorer"),
        "copy" => tr("복사", "Copy"),
        "cut" => tr("잘라내기", "Cut"),
        "paste" => tr("붙여넣기", "Paste"),
        "copy_path" => tr("경로 복사", "Copy path"),
        "shortcut" => tr("바로가기 만들기", "Create shortcut"),
        "zip" => tr("zip으로 압축", "Compress to zip"),
        "rename" => tr("이름 변경", "Rename"),
        "delete" => tr("삭제", "Delete"),
        "select_all" => tr("모두 선택", "Select all"),
        "properties" => tr("속성", "Properties"),
        "windows" => tr("Windows 메뉴 더 보기", "More Windows options"),
        "new_folder" => tr("새 폴더", "New folder"),
        "new_text" => tr("새 텍스트 파일", "New text file"),
        "refresh" => tr("새로 고침", "Refresh"),
        "sort" => tr("정렬", "Sort by"),
        "terminal" => tr("터미널 열기", "Open terminal"),
        _ => tr("── 구분선 ──", "── Separator ──"),
    }
}

/// 구분선은 앞뒤에 실제로 그려진 항목이 있을 때만 긋는다.
struct Lines {
    drawn: bool,
    pending: bool,
}

impl Lines {
    fn before_item(&mut self, ui: &mut egui::Ui) {
        if std::mem::take(&mut self.pending) && self.drawn {
            ui.separator();
        }
        self.drawn = true;
    }
}

/// 파일·폴더 위에서 띄우는 메뉴.
pub(crate) fn item_menu(ui: &mut egui::Ui, m: &ItemMenu, picked: &mut Option<MenuCmd>) {
    let one = m.selected <= 1;
    let real = !m.inside_archive && !m.my_pc;
    let files = !m.my_pc;
    let mut lines = Lines { drawn: false, pending: false };
    for &id in &m.layout {
        // (보이기, 켜기, 단축키, 명령)
        let (visible, enabled, key, cmd) = match id {
            "open" => (true, one, "", MenuCmd::Open),
            "open_tab" => (m.is_dir, one, "", MenuCmd::OpenTab),
            "open_with" => (!m.is_dir && real, one, "", MenuCmd::OpenWith),
            "reveal" => (real, one, "", MenuCmd::Reveal),
            "copy" => (files, true, "Ctrl+C", MenuCmd::Edit(EditCmd::Copy)),
            "cut" => (files, true, "Ctrl+X", MenuCmd::Edit(EditCmd::Cut)),
            "paste" => (files, m.can_paste, "Ctrl+V", MenuCmd::Edit(EditCmd::Paste)),
            "copy_path" => (files, true, "", MenuCmd::CopyPath),
            "shortcut" => (real, one, "", MenuCmd::Shortcut),
            // 압축 풀기는 압축 파일일 때만 메뉴 맨 위에 따로 나온다 (panel_ui).
            "zip" => (real, true, "", MenuCmd::Zip),
            "rename" => (files, true, "F2", MenuCmd::Edit(EditCmd::Rename)),
            "delete" => (files, true, "Delete", MenuCmd::Edit(EditCmd::Delete)),
            "select_all" => (files, true, "Ctrl+A", MenuCmd::Edit(EditCmd::SelectAll)),
            "properties" => (!m.inside_archive, true, "", MenuCmd::Properties),
            "windows" => (!m.inside_archive && m.windows_extra, true, "", MenuCmd::WindowsMenu),
            _ => {
                lines.pending = true;
                continue;
            }
        };
        if visible {
            lines.before_item(ui);
            item(ui, enabled, &with_key(id, key), cmd, picked);
        }
    }
}

fn with_key(id: &str, key: &str) -> String {
    let label = menu_label(id);
    if key.is_empty() {
        label.to_string()
    } else {
        format!("{label}    {key}")
    }
}

/// 목록의 빈 곳에서 띄우는 메뉴.
pub(crate) fn folder_menu(ui: &mut egui::Ui, m: &ItemMenu, picked: &mut Option<MenuCmd>) {
    let real = !m.inside_archive && !m.my_pc;
    let mut lines = Lines { drawn: false, pending: false };
    for &id in &m.layout {
        let (visible, enabled, key, cmd) = match id {
            "new_folder" => (real, true, "", MenuCmd::NewFolder),
            "new_text" => (real, true, "", MenuCmd::NewTextFile),
            "paste" => (real, m.can_paste, "Ctrl+V", MenuCmd::Edit(EditCmd::Paste)),
            "refresh" => (true, true, "", MenuCmd::Refresh),
            "select_all" => (true, !m.my_pc, "Ctrl+A", MenuCmd::Edit(EditCmd::SelectAll)),
            "terminal" => (real, true, "", MenuCmd::Terminal),
            "properties" => (real, true, "", MenuCmd::Properties),
            "windows" => (real && m.windows_extra, true, "", MenuCmd::WindowsMenu),
            "sort" => {
                lines.before_item(ui);
                ui.menu_button(menu_label(id), |ui| {
                    for (key, label) in [
                        (panel::SortKey::Name, tr("이름", "Name")),
                        (panel::SortKey::Size, tr("크기", "Size")),
                        (panel::SortKey::Date, tr("수정일", "Date")),
                        (panel::SortKey::Kind, tr("종류", "Type")),
                    ] {
                        item(ui, true, label, MenuCmd::Sort(key), picked);
                    }
                });
                continue;
            }
            _ => {
                lines.pending = true;
                continue;
            }
        };
        if visible {
            lines.before_item(ui);
            item(ui, enabled, &with_key(id, key), cmd, picked);
        }
    }
}

impl App {
    /// `target`은 우클릭한 항목. 없으면 패널의 폴더(빈 곳)가 대상이다.
    pub(crate) fn run_menu(&mut self, ctx: &egui::Context, idx: usize, target: Option<PathBuf>, cmd: MenuCmd) {
        self.active_panel = idx;
        let dir = self.panels[idx].current_dir.clone();
        // 선택한 것 위에서 누르면 선택 전체, 아니면 누른 것 하나.
        let paths: Vec<PathBuf> = match &target {
            Some(t) if self.panels[idx].selection.contains(t) => self.panels[idx].selection.clone(),
            Some(t) => vec![t.clone()],
            None => vec![dir.clone()],
        };
        let one = target.clone().unwrap_or_else(|| dir.clone());
        match cmd {
            MenuCmd::Open => {
                let is_dir = self.panels[idx].entries.iter().any(|e| e.path == one && e.is_dir);
                match open_target(&one, is_dir) {
                    Some(folder) => {
                        self.panels[idx].go_to(&folder);
                    }
                    None => {
                        self.select_in_panel(idx, one.clone());
                        self.open_file(one);
                    }
                }
            }
            MenuCmd::OpenTab => self.tabs[idx].open(&mut self.panels[idx], one),
            MenuCmd::OpenWith => self.shell_request(ctx, shell::Request::OpenWith(one)),
            MenuCmd::Reveal => self.shell_request(ctx, shell::Request::Reveal(one)),
            MenuCmd::CopyPath => {
                let text: Vec<String> = paths.iter().map(|p| display_path(p)).collect();
                ctx.copy_text(text.join("\r\n"));
                self.fileop_msg = Some(tf!("경로를 복사했습니다: {}개", "Copied {} path(s)", text.len()));
            }
            MenuCmd::Shortcut => {
                let name = one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let suffix = tr("바로 가기", "shortcut");
                let mut link = dir.join(format!("{name} - {suffix}.lnk"));
                let mut n = 2;
                while link.exists() {
                    link = dir.join(format!("{name} - {suffix} ({n}).lnk"));
                    n += 1;
                }
                self.shell_request(ctx, shell::Request::Shortcut { target: one, link });
            }
            MenuCmd::Zip => {
                if self.zip_rx.is_some() {
                    self.fileop_msg = Some(tr("압축이 아직 진행 중입니다.", "Still compressing.").to_string());
                    return;
                }
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(fileops::compress(&paths));
                    ctx.request_repaint();
                });
                self.zip_rx = Some(rx);
                self.fileop_msg = Some(tr("압축 중…", "Compressing…").to_string());
            }
            MenuCmd::Properties => self.shell_request(ctx, shell::Request::Properties(paths)),
            MenuCmd::WindowsMenu => self.shell_request(ctx, shell::Request::Menu { paths, background: target.is_none() }),
            MenuCmd::NewFolder => self.new_folder(idx),
            MenuCmd::NewTextFile => match fileops::create_text_file(&dir) {
                Ok(path) => {
                    self.update_index_add(&path);
                    self.refresh_all_panels();
                    self.panels[idx].click_select(&path, false, false);
                    self.rename_text = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.fileop_msg = None;
                    self.rename_target = Some(path);
                }
                Err(e) => self.fileop_msg = Some(e),
            },
            MenuCmd::Refresh => self.panels[idx].refresh(),
            MenuCmd::Terminal => self.shell_request(ctx, shell::Request::Terminal(dir)),
            MenuCmd::Sort(key) => self.panels[idx].set_sort(key),
            MenuCmd::Edit(edit) => self.run_edit(ctx, edit),
        }
    }

    /// 시험에서는 Windows 창을 띄우지 않고 요청만 적는다.
    #[cfg(test)]
    fn shell_request(&mut self, _: &egui::Context, request: shell::Request) {
        self.shell_log.push(request);
    }

    #[cfg(not(test))]
    fn shell_request(&mut self, ctx: &egui::Context, request: shell::Request) {
        if self.shell.is_none() {
            let ctx = ctx.clone();
            self.shell = shell::Shell::start(move || ctx.request_repaint());
        }
        match &self.shell {
            Some(shell) => shell.send(request),
            None => self.fileop_msg = Some(tr("Windows 셸 기능을 쓸 수 없습니다.", "Windows shell features are unavailable.").to_string()),
        }
    }

    /// 압축과 셸 작업의 결과를 반영한다.
    pub(crate) fn poll_file_jobs(&mut self) {
        self.sync_clipboard();
        if let Some(done) = self.zip_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.zip_rx = None;
            match done {
                Ok(path) => {
                    self.update_index_add(&path);
                    self.refresh_all_panels();
                    self.fileop_msg = Some(tf!("압축했습니다: {}", "Compressed: {}", path.display()));
                }
                Err(e) => self.fileop_msg = Some(e),
            }
        }
        if let Some(done) = self.unzip_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.unzip_rx = None;
            match done {
                Ok(path) => {
                    self.update_index_add(&path);
                    self.refresh_all_panels();
                    self.fileop_msg = Some(tf!("압축을 풀었습니다: {}", "Extracted: {}", path.display()));
                }
                Err(e) => self.fileop_msg = Some(e),
            }
        }
        let events: Vec<shell::Event> = self.shell.as_ref().map_or_else(Vec::new, |s| s.events.try_iter().collect());
        for event in events {
            match event {
                shell::Event::Rename(path) => {
                    self.rename_text = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.fileop_msg = None;
                    self.rename_target = Some(path);
                }
                shell::Event::Changed => self.refresh_all_panels(),
                shell::Event::OwnZip(paths) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(fileops::compress(&paths));
                    });
                    self.zip_rx = Some(rx);
                }
                shell::Event::OwnUnzip(path) => {
                    if let Some(dir) = path.parent().map(|p| p.to_path_buf()) {
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::archive::extract_to(&path, "", &dir));
                        });
                        self.unzip_rx = Some(rx);
                        self.fileop_msg = Some(tr("압축 푸는 중…", "Extracting…").to_string());
                    }
                }
                shell::Event::Failed(e) => self.fileop_msg = Some(tf!("Windows 작업에 실패했습니다: {e}", "The Windows action failed: {e}"; e)),
            }
        }
    }
}
