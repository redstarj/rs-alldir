//! 사용 방법 창: 주제를 고르면 설명과 화면 그림을 보여 준다.

use crate::lang::tr;
use crate::*;

/// 도움말 그림. 예시 폴더로 찍어 실행 파일에 넣는다.
pub(crate) const PICTURES: [(&str, &[u8]); 5] = [
    ("main", include_bytes!("../../assets/help/main.png")),
    ("split", include_bytes!("../../assets/help/split.png")),
    ("view", include_bytes!("../../assets/help/view.png")),
    ("search", include_bytes!("../../assets/help/search.png")),
    ("archive", include_bytes!("../../assets/help/archive.png")),
];

struct Page {
    title: &'static str,
    lead: &'static str,
    pictures: &'static [&'static str],
    /// (누르는 것, 하는 일)
    rows: Vec<(String, &'static str)>,
}

fn row(keys: impl Into<String>, what: &'static str) -> (String, &'static str) {
    (keys.into(), what)
}

impl App {
    fn help_pages(&self) -> Vec<Page> {
        let key = |cmd| self.keys.label(cmd);
        vec![
            Page {
                title: tr("시작하기", "Getting started"),
                lead: tr("패널에서 폴더를 고르고, 파일을 누르면 오른쪽에 미리보기가 나옵니다.", "Browse folders in the panels. Click a file to see its preview on the right."),
                pictures: &["main"],
                rows: vec![
                    row(tr("클릭", "Click"), tr("선택하고 미리보기", "Select and preview")),
                    row(tr("더블클릭 · Enter", "Double-click · Enter"), tr("폴더나 파일 열기", "Open a folder or file")),
                    row("Backspace", tr("상위 폴더로", "Go up one folder")),
                    row(tr("▼ (주소줄 옆)", "▼ (beside the address)"), tr("즐겨찾기, 내 PC, 드라이브 고르기", "Favorites, This PC and drives")),
                ],
            },
            Page {
                title: tr("탭과 화면 분할", "Tabs and split view"),
                lead: tr("패널은 1개에서 4개까지 나누고, 패널마다 탭을 여러 개 둡니다.", "Show one to four panels, each with its own tabs."),
                pictures: &["split", "view"],
                rows: vec![
                    row("Ctrl+T · Ctrl+W", tr("새 탭 · 탭 닫기", "New tab · close tab")),
                    row("Ctrl+Tab", tr("다음 탭", "Next tab")),
                    row(tr("폴더를 휠 클릭", "Middle-click a folder"), tr("새 탭으로 열기", "Open in a new tab")),
                    row(tr("보기 메뉴", "View menu"), tr("화면 분할, 미리보기 위치, 좌우 비교, 목록 크기", "Split, preview position, compare, list size")),
                ],
            },
            Page {
                title: tr("파일 작업", "Working with files"),
                lead: tr("탐색기와 같은 방식으로 고르고 옮깁니다. 파일이나 빈 곳을 우클릭하면 메뉴가 나오고, 'Windows 메뉴 더 보기'는 탐색기 메뉴를 그대로 띄웁니다. 복사·붙여넣기는 탐색기와도 통합니다.", "Select and move files as in Explorer. Right-click a file or empty space; 'More Windows options' opens the Explorer menu. Copy and paste work with Explorer too."),
                pictures: &[],
                rows: vec![
                    row(tr("Ctrl+클릭 · Shift+클릭", "Ctrl+click · Shift+click"), tr("하나씩 고르기 · 범위 고르기", "Pick one by one · pick a range")),
                    row("Ctrl+A", tr("모두 선택", "Select all")),
                    row("Ctrl+C · X · V", tr("복사 · 잘라내기 · 붙여넣기", "Copy · cut · paste")),
                    row("F2 · Delete", tr("이름 변경 · 삭제", "Rename · delete")),
                    row("Home · End · PageUp · PageDown", tr("목록에서 빠르게 이동", "Jump through the list")),
                    row(tr("다른 패널로 끌기", "Drag to another panel"), tr("이동 (Ctrl을 누르면 복사)", "Move (hold Ctrl to copy)")),
                    row(tr("탐색기에서 끌어 놓기", "Drop from Explorer"), tr("활성 패널에 복사", "Copy into the active panel")),
                ],
            },
            Page {
                title: tr("검색", "Search"),
                lead: tr("이름 일부만 입력하면 색인에서 바로 찾습니다.", "Type part of a name to find it instantly."),
                pictures: &["search"],
                rows: vec![
                    row(key(keymap::Cmd::QuickSearch), tr("위쪽 검색창에서 빠른 검색", "Quick search in the top box")),
                    row(key(keymap::Cmd::FindWindow), tr("검색 창 열기", "Open the search window")),
                    row("ext:jpg;png", tr("확장자로 찾기", "Find by extension")),
                    row("*.pdf", tr("와일드카드로 찾기", "Find with wildcards")),
                    row("↑ ↓ · Enter · Esc", tr("결과 고르기 · 그 위치로 이동 · 닫기", "Choose · go there · close")),
                ],
            },
            Page {
                title: tr("압축 파일", "Archives"),
                lead: tr("zip, cbz, 7z 파일은 폴더처럼 열어 봅니다.", "Open zip, cbz and 7z files like folders."),
                pictures: &["archive"],
                rows: vec![
                    row(tr("더블클릭", "Double-click"), tr("압축 파일 안 보기", "Look inside")),
                    row(tr("우클릭", "Right-click"), tr("압축 풀기", "Extract")),
                    row(tr("다른 패널로 끌기", "Drag to another panel"), tr("원하는 파일만 꺼내기", "Take out just what you need")),
                ],
            },
            Page {
                title: tr("트레이와 업데이트", "Tray and updates"),
                lead: tr("트레이에 상주시키면 어디서든 검색 창을 바로 부를 수 있습니다.", "Keep it in the tray to call up search from anywhere."),
                pictures: &[],
                rows: vec![
                    row(tr("설정 → 일반", "Settings → General"), tr("트레이 상주, Windows 시작 시 실행, 검색 단축키", "Tray, start with Windows, search hotkey")),
                    row("Ctrl+Alt+F", tr("어디서든 검색 (기본 단축키, 바꿀 수 있음)", "Search from anywhere (default, changeable)")),
                    row("Esc", tr("트레이에서 부른 창 다시 숨기기", "Hide the window again")),
                    row(tr("도움말 → 업데이트 확인", "Help → Check for updates"), tr("새 버전 확인과 바로 업데이트", "See and install a new version")),
                    row(key(keymap::Cmd::Settings), tr("설정 열기 (단축키는 설정 → 단축키에서 바꿈)", "Settings (change keys under Settings → Shortcuts)")),
                ],
            },
        ]
    }

    /// 그림은 처음 보일 때 한 번만 읽는다.
    fn help_picture(&mut self, ctx: &egui::Context, name: &'static str) -> Option<egui::TextureHandle> {
        if self.hiding() {
            return None;
        }
        if let Some(texture) = self.help_images.get(name) {
            return Some(texture.clone());
        }
        let bytes = PICTURES.iter().find(|(n, _)| *n == name)?.1;
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let texture = ctx.load_texture(format!("help_{name}"), color, egui::TextureOptions::LINEAR);
        self.help_images.insert(name, texture.clone());
        Some(texture)
    }

    pub(crate) fn help_window(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            // 닫으면 그림이 쓰던 메모리를 돌려준다.
            self.help_images.clear();
            return;
        }
        let pages = self.help_pages();
        let current = if self.help_page < pages.len() { self.help_page } else { 0 };
        let pictures: Vec<egui::TextureHandle> = pages[current].pictures.iter().filter_map(|n| self.help_picture(ctx, n)).collect();
        let screen = ctx.screen_rect();
        let size = egui::vec2((screen.width() - 80.0).clamp(420.0, 780.0), (screen.height() - 140.0).clamp(300.0, 560.0));
        let mut open = true;
        let mut chosen = None;
        egui::Window::new(tr("사용 방법", "How to use")).id(egui::Id::new("help_window")).open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(screen.center()).show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(150.0, size.y), egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    ui.set_min_width(150.0);
                    ui.add_space(4.0);
                    for (i, page) in pages.iter().enumerate() {
                        if ui.selectable_label(i == current, page.title).clicked() {
                            chosen = Some(i);
                        }
                        ui.add_space(2.0);
                    }
                });
                ui.separator();
                let page = &pages[current];
                egui::ScrollArea::vertical().id_salt(("help_page", current)).auto_shrink([false, false]).max_height(size.y).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(page.title).heading().strong());
                        ui.label(page.lead);
                        ui.add_space(8.0);
                        egui::Grid::new(("help_rows", current)).num_columns(2).spacing([14.0, 6.0]).striped(true).show(ui, |ui| {
                            for (keys, what) in &page.rows {
                                egui::Frame::group(ui.style()).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
                                    ui.add(egui::Label::new(egui::RichText::new(keys).monospace()).extend());
                                });
                                ui.label(*what);
                                ui.end_row();
                            }
                        });
                        for texture in &pictures {
                            ui.add_space(10.0);
                            egui::Frame::group(ui.style()).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                                ui.add(egui::Image::new(texture).max_width(ui.available_width() - 12.0).maintain_aspect_ratio(true));
                            });
                        }
                    });
                });
            });
        });
        if let Some(i) = chosen {
            self.help_page = i;
        }
        self.show_help = open;
    }
}
