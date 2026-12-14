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
}

fn item(ui: &mut egui::Ui, enabled: bool, label: &str, cmd: MenuCmd, picked: &mut Option<MenuCmd>) {
    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
        *picked = Some(cmd);
        ui.close();
    }
}

/// 파일·폴더 위에서 띄우는 메뉴.
pub(crate) fn item_menu(ui: &mut egui::Ui, m: &ItemMenu, picked: &mut Option<MenuCmd>) {
    let one = m.selected <= 1;
    let real = !m.inside_archive && !m.my_pc;
    item(ui, one, tr("열기", "Open"), MenuCmd::Open, picked);
    if m.is_dir {
        item(ui, one, tr("새 탭에서 열기", "Open in new tab"), MenuCmd::OpenTab, picked);
    } else if real {
        item(ui, one, tr("연결 프로그램", "Open with"), MenuCmd::OpenWith, picked);
    }
    if real {
        item(ui, one, tr("탐색기에서 보기", "Show in Explorer"), MenuCmd::Reveal, picked);
    }
    if !m.my_pc {
        ui.separator();
        item(ui, true, tr("복사    Ctrl+C", "Copy    Ctrl+C"), MenuCmd::Edit(EditCmd::Copy), picked);
        item(ui, true, tr("잘라내기    Ctrl+X", "Cut    Ctrl+X"), MenuCmd::Edit(EditCmd::Cut), picked);
        item(ui, m.can_paste, tr("붙여넣기    Ctrl+V", "Paste    Ctrl+V"), MenuCmd::Edit(EditCmd::Paste), picked);
        ui.separator();
        item(ui, true, tr("경로 복사", "Copy path"), MenuCmd::CopyPath, picked);
        if real {
            item(ui, one, tr("바로가기 만들기", "Create shortcut"), MenuCmd::Shortcut, picked);
            item(ui, true, tr("zip으로 압축", "Compress to zip"), MenuCmd::Zip, picked);
            // 압축 풀기는 압축 파일일 때만 메뉴 맨 위에 따로 나온다 (panel_ui).
        }
        ui.separator();
        item(ui, true, tr("이름 변경    F2", "Rename    F2"), MenuCmd::Edit(EditCmd::Rename), picked);
        item(ui, true, tr("삭제    Delete", "Delete    Delete"), MenuCmd::Edit(EditCmd::Delete), picked);
        item(ui, true, tr("모두 선택    Ctrl+A", "Select all    Ctrl+A"), MenuCmd::Edit(EditCmd::SelectAll), picked);
    }
    if !m.inside_archive {
        ui.separator();
        item(ui, true, tr("속성", "Properties"), MenuCmd::Properties, picked);
        if m.windows_extra {
            item(ui, true, tr("Windows 메뉴 더 보기", "More Windows options"), MenuCmd::WindowsMenu, picked);
        }
    }
}

/// 목록의 빈 곳에서 띄우는 메뉴.
pub(crate) fn folder_menu(ui: &mut egui::Ui, m: &ItemMenu, picked: &mut Option<MenuCmd>) {
    let real = !m.inside_archive && !m.my_pc;
    if real {
        item(ui, true, tr("새 폴더", "New folder"), MenuCmd::NewFolder, picked);
        item(ui, true, tr("새 텍스트 파일", "New text file"), MenuCmd::NewTextFile, picked);
        ui.separator();
        item(ui, m.can_paste, tr("붙여넣기    Ctrl+V", "Paste    Ctrl+V"), MenuCmd::Edit(EditCmd::Paste), picked);
    }
    item(ui, true, tr("새로 고침", "Refresh"), MenuCmd::Refresh, picked);
    item(ui, !m.my_pc, tr("모두 선택    Ctrl+A", "Select all    Ctrl+A"), MenuCmd::Edit(EditCmd::SelectAll), picked);
    ui.menu_button(tr("정렬", "Sort by"), |ui| {
        for (key, label) in [
            (panel::SortKey::Name, tr("이름", "Name")),
            (panel::SortKey::Size, tr("크기", "Size")),
            (panel::SortKey::Date, tr("수정일", "Date")),
            (panel::SortKey::Kind, tr("종류", "Type")),
        ] {
            item(ui, true, label, MenuCmd::Sort(key), picked);
        }
    });
    if real {
        ui.separator();
        item(ui, true, tr("터미널 열기", "Open terminal"), MenuCmd::Terminal, picked);
        item(ui, true, tr("속성", "Properties"), MenuCmd::Properties, picked);
        if m.windows_extra {
            item(ui, true, tr("Windows 메뉴 더 보기", "More Windows options"), MenuCmd::WindowsMenu, picked);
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
