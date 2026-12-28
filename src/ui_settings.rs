//! 설정창: 왼쪽에 분류와 찾기, 오른쪽에 카드로 묶은 항목.
//! 항목마다 이름과 설명을 가진 `Item`으로 만들어 두어, 찾기가 모든 분류에서 같은 글을 본다.

use super::*;
use crate::ui_panel::small_button;

/// (분류 이름, 아이콘 글자). 순서가 화면 순서이며 `settings_page`의 값이다.
pub(crate) const PAGES: &[(&str, &str)] = &[
    ("일반", "\u{E713}"),
    ("모양", "\u{E790}"),
    ("탐색", "\u{E838}"),
    ("탭 및 창", "\u{E7C4}"),
    ("즐겨찾기 및 홈", "\u{E8A9}"),
    ("파일 작업", "\u{E8C8}"),
    ("검색", "\u{E721}"),
    ("바로 가기 메뉴", "\u{E700}"),
    ("키보드 바로 가기", "\u{E765}"),
    ("통합", "\u{E71B}"),
    ("정보 및 업데이트", "\u{E946}"),
];
const MENU_PAGE: usize = 7;
pub(crate) const INFO_PAGE: usize = 10;

/// 검색 전역 단축키 선택지 (egui판과 같다). 빈 글은 사용 안 함.
const HOTKEYS: [&str; 4] = ["Ctrl+Alt+F", "Ctrl+Alt+Space", "Win+Alt+F", ""];

/// 강조 색 선택지. 빈 값은 테마 기본.
const ACCENTS: [&str; 8] = ["", "1f6fcb", "5b5fc7", "8e4ec6", "cc2f84", "1e8449", "0b7f80", "b45f06"];

/// 카드 안의 한 줄. `Row`는 찾기에 걸리고 `Plain`은 안내 글처럼 걸리지 않는다.
pub(crate) enum Item {
    Row { title: String, desc: String, el: AnyElement },
    Plain(AnyElement),
}

pub(crate) struct Card {
    title: String,
    items: Vec<Item>,
}

fn small_button_height() -> f32 {
    crate::ui_panel::button_height()
}

fn small_button_line_height() -> f32 {
    crate::ui_panel::button_line_height()
}

/// 켜고 끄는 스위치.
pub(crate) fn switch(t: &Theme, id: impl Into<SharedString>, on: bool, cx: &mut Context<App>) -> AnyElement {
    let action: SharedString = id.into();
    div()
        .id(ElementId::Name(action.clone()))
        .w(px(40.))
        .h(px(22.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .px(px(3.))
        .rounded(px(11.))
        .border_1()
        .border_color(if on { t.selected_bg } else { t.border })
        .bg(if on { t.selected_bg } else { t.button_bg })
        .when(on, |d| d.justify_end())
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
        .child(div().w(px(15.)).h(px(15.)).rounded(px(8.)).bg(if on { t.selected_text } else { t.muted }))
        .into_any_element()
}

/// 여러 값 가운데 하나를 고르는 단추 줄. (이름, 골라졌는지, 누르면 할 일)
fn choices(t: &Theme, options: Vec<(String, bool, String)>, cx: &mut Context<App>) -> AnyElement {
    let hover = t.hover_bg;
    let mut row = div().flex().flex_row().flex_wrap().justify_end().gap(px(2.)).p(px(2.)).rounded(px(8.)).bg(t.button_bg);
    for (label, selected, action) in options {
        let action: SharedString = action.into();
        row = row.child(
            div()
                .id(ElementId::Name(action.clone()))
                .min_h(px(small_button_height()))
                .px_3()
                .py(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .rounded(px(7.))
                .cursor_pointer()
                .whitespace_nowrap()
                .line_height(px(small_button_line_height()))
                .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
                .child(crate::ui_panel::button_label(label, selected)),
        );
    }
    row.into_any_element()
}

/// 패널 배치 고르기: 지금 패널 수 기준의 미니 레이아웃 도형과 이름으로 보여 준다.
fn layout_choices(t: &Theme, s: &settings::Settings, cx: &mut Context<App>) -> AnyElement {
    let hover = t.hover_bg;
    let mut row = div().flex().flex_row().justify_end().gap_2();
    for (value, label) in [("grid", tx("격자")), ("row", tx("가로 나열")), ("column", tx("세로 나열"))] {
        let selected = settings::panel_layout_of(&s.panel_layout) == value;
        let count = s.panel_count.clamp(1, settings::MAX_PANELS);
        let cols = settings::layout_columns(value, count);
        let rows = settings::layout_rows(value, count);
        let cells = settings::layout_cells(value, count);
        let mut diagram = div().w(px(56.)).h(px(36.)).flex().flex_row().gap(px(2.));
        for col in 0..cols {
            let mut column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(2.));
            let mut at = 0;
            while at < rows {
                match cells.iter().find(|c| c.col == col && c.row == at) {
                    Some(cell) => {
                        column = column.child(
                            div()
                                .flex_grow(cell.row_span as f32)
                                .flex_basis(px(0.))
                                .min_h(px(0.))
                                .rounded(px(2.))
                                .bg(if selected { t.selected_text } else { t.muted }),
                        );
                        at += cell.row_span;
                    }
                    None => {
                        column = column.child(div().flex_1().min_h(px(0.)));
                        at += 1;
                    }
                }
            }
            diagram = diagram.child(column);
        }
        let action: SharedString = format!("layout={value}").into();
        row = row.child(
            div()
                .id(ElementId::Name(action.clone()))
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .px_2()
                .py_2()
                .rounded(px(8.))
                .border_1()
                .border_color(if selected { t.accent } else { t.border })
                .cursor_pointer()
                .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                .when(!selected, |d| d.bg(t.button_bg).hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
                .child(diagram)
                .child(div().text_size(px(12.5)).whitespace_nowrap().child(label)),
        );
    }
    row.into_any_element()
}

/// 누르면 한 가지 일을 하는 단추.
fn button(t: &Theme, label: impl Into<SharedString>, action: &str, cx: &mut Context<App>) -> AnyElement {
    let action: SharedString = action.to_string().into();
    small_button(t, ElementId::Name(action.clone()))
        .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
        .child(crate::ui_panel::button_label(label.into(), false))
        .into_any_element()
}

/// 왼쪽에 이름과 설명, 오른쪽에 조작 단추를 둔 한 줄.
fn row(_t: &Theme, title: impl Into<SharedString>, description: impl Into<SharedString>, control: AnyElement) -> Item {
    Item::Row { title: title.into().to_string(), desc: description.into().to_string(), el: control }
}

/// 흐린 안내 글 한 줄.
fn note(t: &Theme, text: impl Into<SharedString>) -> Item {
    Item::Plain(div().text_size(px(12.5)).text_color(t.muted).child(text.into()).into_any_element())
}

fn plain(el: AnyElement) -> Item {
    Item::Plain(el)
}

fn card(_t: &Theme, title: impl Into<SharedString>, items: Vec<Item>) -> Card {
    Card { title: title.into().to_string(), items }
}

fn render_row(t: &Theme, title: String, desc: String, control: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_4()
        .px_4()
        .py_3()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(title)
                .when(!desc.is_empty(), |d| d.child(div().text_size(px(12.5)).text_color(t.muted).child(desc))),
        )
        .child(div().max_w(px(420.)).child(control))
        .into_any_element()
}

/// 제목이 붙은 카드. 항목 사이에는 가는 선을 긋는다.
fn render_card(t: &Theme, card: Card, page_name: Option<&str>) -> AnyElement {
    let mut body = div().flex().flex_col().rounded(px(10.)).border_1().border_color(t.border).bg(t.header_bg).overflow_hidden();
    for (i, item) in card.items.into_iter().enumerate() {
        if i > 0 {
            body = body.child(div().h(px(1.)).bg(t.border));
        }
        body = body.child(match item {
            Item::Row { title, desc, el } => render_row(t, title, desc, el),
            Item::Plain(el) => div().px_4().py_2().child(el).into_any_element(),
        });
    }
    let heading = match page_name {
        Some(page) => format!("{page}  ›  {}", card.title),
        None => card.title,
    };
    div()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().px_1().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(t.muted).child(heading))
        .child(body)
        .into_any_element()
}

/// 찾는 말이 카드 이름이나 항목의 이름·설명에 들어 있으면 남긴다.
fn filter_card(card: Card, query: &str) -> Option<Card> {
    let whole = card.title.to_lowercase().contains(query);
    let items: Vec<Item> = card
        .items
        .into_iter()
        .filter(|item| match item {
            Item::Row { title, desc, .. } => whole || title.to_lowercase().contains(query) || desc.to_lowercase().contains(query),
            Item::Plain(_) => whole,
        })
        .collect();
    items.iter().any(|i| matches!(i, Item::Row { .. })).then_some(Card { title: card.title, items })
}



/// 표시할 열 칩: 켜진 열은 강조색, 누르면 토글.
fn column_chips(t: &Theme, s: &settings::Settings, cx: &mut Context<App>) -> AnyElement {
    let hover = t.hover_bg;
    let mut row = div().flex().flex_row().flex_wrap().justify_end().gap(px(4.));
    for (label, on, action) in [
        (tx("수정한 날짜"), s.col_date, "col_date"),
        (tx("유형"), s.col_type, "col_type"),
        (tx("크기"), s.col_size, "col_size"),
        (tx("만든 날짜"), s.col_created, "col_created"),
        (tx("링크 대상"), s.col_link, "col_link"),
        (tx("파일 속성"), s.col_attrs, "col_attrs"),
        (tx("태그"), s.col_tags, "col_tags"),
    ] {
        let action: SharedString = action.into();
        row = row.child(
            div()
                .id(ElementId::Name(action.clone()))
                .px_3().py(px(3.)).rounded(px(10.)).border_1().cursor_pointer().whitespace_nowrap()
                .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text).border_color(t.selected_bg))
                .when(!on, |d| d.border_color(t.border).text_color(t.muted).hover(move |st| st.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
                .child(label),
        );
    }
    row.into_any_element()
}

impl App {
    pub(crate) fn render_settings(&self, width: f32, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        let hover = t.hover_bg;
        let finding = self.input_mode == InputMode::SettingsFind;
        let query = if finding { self.input.text.trim().to_lowercase() } else { String::new() };
        let searching = !query.is_empty();
        let dialog_w = (width - 32.).clamp(420., 1100.);
        let dialog_h = (height - 32.).clamp(320., 820.);
        let nav_w = if dialog_w < 760. { 150. } else { 210. };
        let page_w = (dialog_w - nav_w - 56.).max(240.);

        let find_box = div()
            .id("setfind")
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(32.))
            .rounded(px(8.))
            .bg(t.input_bg)
            .border_1()
            .border_color(if finding { t.selected_bg } else { t.border })
            .cursor_text()
            .overflow_hidden()
            .on_click(cx.listener(|this, _, _, cx| {
                if this.input_mode != InputMode::SettingsFind {
                    this.start_input(InputMode::SettingsFind, "");
                }
                cx.notify();
            }))
            .child(div().font_family(winicons::FONT).text_size(px(12.5)).text_color(t.muted).child("\u{E721}"))
            .child(if finding {
                input_line(&self.input, &t)
            } else {
                div().text_color(t.muted).child(tx("설정 찾기")).into_any_element()
            });

        let mut nav = div()
            .w(px(nav_w))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pr_3()
            .border_r_1()
            .border_color(t.border)
            .child(div().pb_2().text_size(px(20.)).font_weight(FontWeight::BOLD).child(tx("설정")))
            .child(div().pb_2().child(find_box));
        for (i, (name, glyph)) in PAGES.iter().enumerate() {
            let selected = self.settings_page == i && !searching;
            nav = nav.child(
                div()
                    .id(("setpage", i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py(px(7.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.input_mode == InputMode::SettingsFind {
                            this.cancel_input();
                        }
                        this.settings_page = i;
                        if i == INFO_PAGE {
                            this.check_update_on_info();
                        }
                        this.capture_shortcut = None;
                        cx.notify();
                    }))
                    .child(div().w(px(18.)).font_family(winicons::FONT).text_size(px(12.5)).child(*glyph))
                    .child(tx(name)),
            );
        }

        let title = if searching { tx("찾기 결과").to_string() } else { tx(PAGES[self.settings_page].0).to_string() };
        let body: AnyElement = if searching {
            let mut found: Vec<AnyElement> = Vec::new();
            for (page, (name, _)) in PAGES.iter().enumerate() {
                for card in self.settings_cards(page, cx) {
                    if let Some(card) = filter_card(card, &query) {
                        found.push(render_card(&t, card, Some(tx(name))));
                    }
                }
            }
            if found.is_empty() {
                found.push(div().p_4().text_color(t.muted).child(tx("맞는 설정이 없습니다")).into_any_element());
            }
            self.settings_scroll(found)
        } else {
            if self.settings_page == MENU_PAGE {
                // 설명 카드를 위에 쌓지 않는다. 한 줄 도구막대 아래 설정 영역이 남은 높이를 모두 쓴다.
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.context_menu_toolbar(cx))
                    .child(self.context_preview(page_w, cx))
                    .into_any_element()
            } else {
                let cards: Vec<AnyElement> = self.settings_cards(self.settings_page, cx).into_iter().map(|c| render_card(&t, c, None)).collect();
                self.settings_scroll(cards)
            }
        };

        let page = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap_3()
            .pl_4()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(title))
                    .child(
                        small_button(&t, "setclose")
                            .font_family(winicons::FONT)
                            .child(winicons::CLOSE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings = false;
                                this.capture_shortcut = None;
                                if this.input_mode == InputMode::SettingsFind {
                                    this.cancel_input();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(body);
        // 뒤의 화면은 눌리지도, 굴려지지도 않는다.
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000060))
            .child(
                div()
                    .w(px(dialog_w))
                    .max_w_full()
                    .h(px(dialog_h))
                    .max_h_full()
                    .flex()
                    .flex_row()
                    .p_4()
                    .rounded(px(14.))
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .child(nav)
                    .child(page),
            )
            .when(self.context_help_open && self.settings_page == MENU_PAGE, |d| d.child(self.context_help_overlay(dialog_w, dialog_h, cx)))
            .when(self.user_commands_open && self.settings_page == MENU_PAGE, |d| d.child(self.user_commands_overlay(dialog_w, dialog_h, cx)))
            .into_any_element()
    }

    fn settings_scroll(&self, cards: Vec<AnyElement>) -> AnyElement {
        div()
            .id(("setrows", self.settings_page * 2 + usize::from(self.input_mode == InputMode::SettingsFind)))
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .pr_2()
            .pb_3()
            .children(cards)
            .into_any_element()
    }


    /// 상황별 미리보기 항목. 고정 메뉴(빈 공간·서버·검색·즐겨찾기)는 실제 메뉴와 같은 목록을 보여 준다.
    fn situation_entries(&self) -> Vec<(String, String)> {
        let owned = |items: Vec<(&str, &str)>| items.into_iter().map(|(l, i)| (l.to_string(), i.to_string())).collect::<Vec<(String, String)>>();
        let mut entries = match self.context_situation {
            1 => self.context_entries(false, false, false, false),
            2 => owned(vec![("새로 만들기", "ctx_new"), ("", ""), ("붙여넣기 (Ctrl+V)", "paste"), ("", ""), ("새로 고침", "refresh"), ("모두 선택 (Ctrl+A)", "select_all"), ("", ""), ("정렬", "ctx_sort"), ("도구", "ctx_tools"), ("", ""), ("사용자 명령", "ctx_user_commands"), ("터미널 열기", "terminal"), ("속성", "folder_properties"), ("Windows 메뉴 더 보기", "folder_shell_menu")]),
            3 => self.context_entries(true, false, false, false),
            4 => self.context_entries(true, true, true, false),
            5 => self.context_entries(true, true, false, true),
            6 => owned(vec![("열기 (Enter)", "open"), ("", ""), ("드라이브로 연결", "net_map"), ("드라이브로 연결 (다시 접속 유지)", "net_map_keep"), ("", ""), ("즐겨찾기에 추가", "fav_add"), ("경로 복사", "copy_path")]),
            7 => owned(vec![("열기 (Enter)", "open"), ("파일 위치 열기", "open_location"), ("", ""), ("복사 (Ctrl+C)", "copy"), ("경로 복사", "copy_path"), ("", ""), ("속성", "properties")]),
            8 => owned(vec![("열기 (Enter)", "open"), ("새 탭에서 열기", "open_new_tab"), ("", ""), ("즐겨찾기에서 빼기", "fav_remove"), ("경로 복사", "copy_path")]),
            _ => self.context_entries(true, false, false, false),
        };
        if self.settings.user_commands.is_empty() {
            entries.retain(|(_, id)| id != "ctx_user_commands");
        }
        entries
    }

    /// 숨긴 항목 칸에 보일 항목: 기본 구성은 감춘 것, 커스텀은 안 넣은 것.
    fn hidden_menu_items(&self) -> Vec<(&'static str, &'static str)> {
        match self.settings.context_profile {
            1..=3 => {
                let list = &self.settings.context_custom[self.settings.context_profile - 1];
                Self::catalog().filter(|(_, id)| !list.iter().any(|x| x == id)).collect()
            }
            4 => Self::catalog().filter(|(_, id)| !theme::SIMPLE_LAYOUT.contains(id)).collect(),
            _ => self.ordered_context_items().into_iter().filter(|(_, id)| self.settings.context_hidden.iter().any(|h| h == id)).collect(),
        }
    }

    /// 메뉴 항목을 끌어다 놓았을 때. target이 있으면 그 항목 자리로, 없으면 미리보기 끝에 넣는다.
    /// 숨긴 칸에 놓으면 감추거나(기본) 목록에서 뺀다(커스텀).
    pub(crate) fn menu_drop(&mut self, drag: &DragMenuItem, target: Option<&str>, to_hidden: bool) {
        let profile = self.settings.context_profile;
        if to_hidden {
            match profile {
                1..=3 => {
                    let list = &mut self.settings.context_custom[profile - 1];
                    if let Some(pos) = list.iter().position(|x| x == &drag.id) {
                        list.remove(pos);
                    }
                }
                4 => {}
                _ => {
                    if drag.id != "shell_menu" && !self.settings.context_hidden.iter().any(|h| h == &drag.id) {
                        self.settings.context_hidden.push(drag.id.clone());
                    }
                }
            }
        } else {
            match profile {
                1..=3 => {
                    // 그룹 줄로 끌어다 놓거나, "여기에 추가" 대상이 정해진 채 빈 곳에 놓으면 그룹 안에 넣는다.
                    let group_at = target
                        .and_then(|t| t.strip_prefix(crate::context_groups::GROUP_ID_PREFIX))
                        .and_then(|n| n.parse::<usize>().ok())
                        .or_else(|| if target.is_none() { self.context_group_target } else { None })
                        .filter(|at| {
                            self.settings.context_custom[profile - 1]
                                .get(*at)
                                .is_some_and(|t| crate::context_groups::is_group_start(t))
                        });
                    if let Some(at) = group_at {
                        if drag.id != "-" {
                            crate::context_groups::put_into_group(&mut self.settings.context_custom[profile - 1], at, &drag.id);
                            self.save_settings();
                            return;
                        }
                    }
                    let list = &mut self.settings.context_custom[profile - 1];
                    if let Some(pos) = list.iter().position(|x| x == &drag.id) {
                        list.remove(pos);
                    }
                    let at = target.and_then(|t| list.iter().position(|x| x == t)).unwrap_or(list.len());
                    list.insert(at, drag.id.clone());
                }
                4 => {}
                _ => {
                    self.settings.context_hidden.retain(|h| h != &drag.id);
                    if let Some(t) = target {
                        if t != drag.id {
                            let mut order: Vec<String> = self.ordered_context_items().iter().map(|(_, i)| i.to_string()).collect();
                            if let Some(from) = order.iter().position(|x| x == &drag.id) {
                                let item = order.remove(from);
                                let at = order.iter().position(|x| x == t).unwrap_or(order.len());
                                order.insert(at, item);
                                self.settings.context_order = order;
                            }
                        }
                    }
                }
            }
        }
        self.save_settings();
    }

    fn context_preview(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let profile = self.settings.context_profile;
        let situations = ["파일", "폴더", "빈 공간", "여러 항목", "압축 파일", "압축 안", "서버", "검색 결과", "즐겨찾기"];
        let mut chips = div().flex().flex_row().flex_wrap().gap(px(4.));
        for (i, name) in situations.iter().enumerate() {
            let on = self.context_situation == i;
            let hover = t.hover_bg;
            chips = chips.child(
                div()
                    .id(("ctxsit", i))
                    .px_2().py(px(2.)).rounded(px(8.)).border_1().cursor_pointer().whitespace_nowrap()
                    .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text).border_color(t.selected_bg))
                    .when(!on, |d| d.border_color(t.border).text_color(t.muted).hover(move |st| st.bg(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| { this.context_situation = i; cx.notify(); }))
                    .child(tx(name)),
            );
        }
        let (has_file, has_archive, has_zip, in_archive) = match self.context_situation {
            1 => (false, false, false, false),
            4 => (true, true, true, false),
            5 => (true, true, false, true),
            _ => (true, false, false, false),
        };
        let mut rows: Vec<(String, String, bool)> = Vec::new();
        for (label, id) in self.situation_entries() {
            let is_group = id.starts_with(crate::context_groups::GROUP_ID_PREFIX);
            rows.push((label, id.clone(), false));
            if is_group || theme::context_submenu(&id).is_some() || id == "ctx_user_commands" {
                for (child_label, child_id) in self.context_children(&id, has_file, has_archive, has_zip, in_archive) {
                    rows.push((child_label, child_id, true));
                }
            }
        }
        // 커스텀 목록에서 항목의 자리. 그룹 줄 단추와 ✕·─가 이 자리를 쓴다.
        let custom_index = |id: &str| -> Option<usize> {
            if (1..=3).contains(&profile) {
                self.settings.context_custom[profile - 1].iter().position(|x| x == id)
            } else {
                None
            }
        };
        let over_bg = t.hover_bg;
        let small = |label: String, action: String, cx: &mut Context<Self>| {
            div()
                .id(ElementId::Name(action.clone().into()))
                .flex_none()
                .px_2().py(px(1.)).rounded(px(6.)).cursor_pointer().whitespace_nowrap()
                .text_size(px(12.5)).text_color(t.muted).border_1().border_color(t.border)
                .hover(move |st| st.bg(over_bg))
                .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
                .child(label)
                .into_any_element()
        };
        let items: Vec<AnyElement> = rows.into_iter().enumerate().map(|(ri, (label, id, child))| {
            if id.is_empty() {
                return div().h(px(1.)).my_1().bg(t.border).into_any_element();
            }
            let group_at = id.strip_prefix(crate::context_groups::GROUP_ID_PREFIX).and_then(|n| n.parse::<usize>().ok());
            let arrow = if theme::context_submenu(&id).is_some() || group_at.is_some() || id == "ctx_user_commands" { "  ›" } else { "" };
            let indent = if child { "　　" } else { "" };
            let text = format!("{indent}{}{arrow}", self.menu_label_with_shortcut(&label, &id));
            let drag = DragMenuItem { id: id.clone(), label: text.clone() };
            let target = id.clone();
            let mut row = div()
                .id(("ctxprev", ri))
                .px_3().py(px(3.)).rounded(px(6.)).cursor_pointer()
                .flex().flex_row().items_center().gap_2()
                .hover(|st| st.bg(over_bg))
                .drag_over::<DragMenuItem>(move |st, _, _, _| st.bg(over_bg))
                .on_drop(cx.listener(move |this, drag: &DragMenuItem, _, cx| { this.menu_drop(drag, Some(&target), false); cx.notify(); }))
                .when(id != "ctx_user_commands" && !id.starts_with("user_cmd:"), |d| {
                    d.on_drag(drag, |info: &DragMenuItem, _, _, cx| cx.new(|_| info.clone()))
                })
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(text));
            if let Some(at) = group_at {
                let chosen = self.context_group_target == Some(at);
                row = row
                    .child(small(tx(if chosen { "추가 대상" } else { "여기에 추가" }).to_string(), format!("cx_group_target:{at}"), cx))
                    .child(small(tx("이름 변경").to_string(), format!("cx_group_rename:{at}"), cx))
                    .child(small(tx("그룹 풀기").to_string(), format!("cx_group_unwrap:{at}"), cx));
            } else if (1..=3).contains(&profile) {
                if let Some(at) = custom_index(&id) {
                    let inside = crate::context_groups::inside_group(&self.settings.context_custom[profile - 1], at);
                    if inside {
                        row = row.child(small(tx("밖으로").to_string(), format!("cx_out:{at}"), cx));
                    }
                    row = row
                        .child(small("─".to_string(), format!("cx_sep:{at}"), cx))
                        .child(small("✕".to_string(), format!("cx_del:{at}"), cx));
                }
            } else if profile == 0 && id != "shell_menu" && id != "ctx_user_commands" && !id.starts_with("user_cmd:") && theme::context_submenu(&id).is_none() {
                row = row.child(small("✕".to_string(), format!("ctx_hide:{id}"), cx));
            }
            row.into_any_element()
        }).collect();
        let hidden: Vec<AnyElement> = self.hidden_menu_items().into_iter().enumerate().map(|(hi, (label, id))| {
            let text = self.menu_label_with_shortcut(label, id);
            let drag = DragMenuItem { id: id.to_string(), label: text.clone() };
            let mut row = div()
                .id(("ctxhidden", hi))
                .px_3().py(px(3.)).rounded(px(6.)).cursor_pointer().text_color(t.muted)
                .flex().flex_row().items_center().gap_2()
                .hover(|st| st.bg(over_bg))
                .on_drag(drag, |info: &DragMenuItem, _, _, cx| cx.new(|_| info.clone()))
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(text));
            if (1..=3).contains(&profile) {
                row = row.child(small("+".to_string(), format!("cx_add:{id}"), cx));
            } else if profile == 0 {
                row = row.child(small("+".to_string(), format!("ctx_hide:{id}"), cx));
            }
            row.into_any_element()
        }).collect();
        let preview_box = div()
            .id("ctxpreview")
            .flex_1().min_w(px(0.)).min_h(px(0.)).overflow_y_scroll()
            .drag_over::<DragMenuItem>(move |st, _, _, _| st.bg(over_bg))
            .on_drop(cx.listener(|this, drag: &DragMenuItem, _, cx| { this.menu_drop(drag, None, false); cx.notify(); }))
            .child(div().flex().flex_col().p_1().rounded(px(10.)).bg(t.menu_bg).border_1().border_color(t.border).shadow_lg().children(items));
        let hidden_box = div()
            .id("ctxhiddenbox")
            .flex_1().min_h(px(0.)).overflow_y_scroll()
            .drag_over::<DragMenuItem>(move |st, _, _, _| st.bg(over_bg))
            .on_drop(cx.listener(|this, drag: &DragMenuItem, _, cx| { this.menu_drop(drag, None, true); cx.notify(); }))
            .child(div().flex().flex_col().p_1().rounded(px(10.)).border_1().border_color(t.border).children(hidden));
        // 좁은 화면에서는 숨긴 항목을 오른쪽에 억지로 끼우지 않고 아래로 쌓는다.
        // 두 칸 모두 남은 높이를 나눠 갖고 각자 굴러, 아래칸이 화면 밖으로 사라지지 않는다.
        let stacked = width < 680.;
        let menu_col = div()
            .flex_1().min_w(px(0.)).min_h(px(90.)).flex().flex_col().gap(px(4.))
            .child(div().px_1().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(t.muted).child(tx("우클릭 메뉴")))
            .child(preview_box)
            .into_any_element();
        let hidden_col = div()
            .when(!stacked, |d| d.w(px((width * 0.34).clamp(220., 300.))).flex_shrink_0())
            .when(stacked, |d| d.flex_1().min_w(px(0.)))
            .min_h(px(90.)).flex().flex_col().gap(px(4.))
            .child(div().px_1().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(t.muted).child(tx("숨긴 항목")))
            .child(hidden_box)
            .into_any_element();
        div()
            .flex_1().min_h(px(0.)).min_w(px(0.)).flex().flex_col().gap(px(6.))
            .child(
                div()
                    .flex().flex_row().flex_wrap().items_center().gap_2()
                    .child(div().flex_none().px_1().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(t.muted).child(tx("미리보기: 상황별로 우클릭했을 때")))
                    .child(chips),
            )
            .child(
                div()
                    .flex_1().min_h(px(0.)).flex().gap_3()
                    .when(stacked, |d| d.flex_col())
                    .when(!stacked, |d| d.flex_row())
                    .child(menu_col)
                    .child(hidden_col),
            )
            .into_any_element()
    }

    /// 바로 가기 메뉴 설정의 한 줄 도구막대. 설명은 도움말 창으로 빼고,
    /// 그룹·구분선·되돌리기·사용자 명령은 여기서 바로 누른다.
    fn context_menu_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let profile = self.settings.context_profile;
        let mut bar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(self.context_profile_choices(cx))
            .child(div().flex_1().min_w(px(4.)));
        if (1..=3).contains(&profile) {
            bar = bar
                .child(button(t, tx("그룹 추가"), "cx_group_new", cx))
                .child(button(t, tx("구분선 추가"), "cx_add:-", cx))
                .child(button(t, tx("기본 구성으로 되돌리기"), "cx_reset", cx));
            if let Some(at) = self.context_group_target.filter(|at| {
                self.settings.context_custom[profile - 1]
                    .get(*at)
                    .is_some_and(|item| crate::context_groups::is_group_start(item))
            }) {
                let name = crate::context_groups::group_name(&self.settings.context_custom[profile - 1][at])
                    .unwrap_or_default()
                    .to_string();
                bar = bar.child(button(
                    t,
                    tf!("추가 대상: {} ✕", name),
                    &format!("cx_group_target:{at}"),
                    cx,
                ));
            }
        }
        bar.child(button(t, tx("사용자 명령"), "user_commands_open", cx))
            .child(button(t, tx("도움말"), "ctx_help_open", cx))
            .into_any_element()
    }

    /// 도움말 창: 설명 글과 함께 끌어 넣기·그룹·사용자 명령 그림을 보여 준다.
    fn context_help_overlay(&self, dialog_w: f32, dialog_h: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let mini = |title: &'static str, rows: Vec<String>| {
            let mut items = vec![
                div()
                    .px_2()
                    .py_1()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.muted)
                    .child(tx(title).to_string())
                    .into_any_element(),
            ];
            for row in rows {
                items.push(
                    div()
                        .mx_1()
                        .px_2()
                        .py(px(3.))
                        .rounded(px(5.))
                        .bg(t.button_bg)
                        .child(row)
                        .into_any_element(),
                );
            }
            div()
                .flex_1()
                .min_w(px(120.))
                .flex()
                .flex_col()
                .gap_1()
                .p_1()
                .rounded(px(9.))
                .border_1()
                .border_color(t.border)
                .bg(t.menu_bg)
                .children(items)
                .into_any_element()
        };
        let arrow = |label: &'static str| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .text_color(t.accent)
                .child(div().text_size(px(20.)).child("⇄"))
                .child(div().text_size(px(12.5)).child(tx(label).to_string()))
                .into_any_element()
        };
        let section = |title: &'static str, desc: String, picture: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(t.border)
                .bg(t.header_bg)
                .child(div().font_weight(FontWeight::BOLD).child(tx(title).to_string()))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(desc))
                .child(picture)
                .into_any_element()
        };
        let drag_picture = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(mini("우클릭 메뉴", vec![tx("열기 (Enter)").into(), tx("복사 (Ctrl+C)").into(), tx("삭제 (Delete)").into()]))
            .child(arrow("끌어 넣고 빼기"))
            .child(mini("숨긴 항목", vec![format!("{}  +", tx("터미널 열기")), format!("{}  +", tx("인쇄"))]))
            .into_any_element();
        let group_picture = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(mini("우클릭 메뉴", vec![format!("{}  ›", tx("내 그룹 1")), tx("열기 (Enter)").into()]))
            .child(arrow("그룹 줄로 끌어다 놓기"))
            .child(mini("내 그룹 1", vec![tx("복사 (Ctrl+C)").into(), tx("경로 복사").into()]))
            .into_any_element();
        let command_picture = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(mini("고른 파일", vec!["photo 1.jpg".into(), "photo 2.jpg".into()]))
            .child(arrow("사용자 명령"))
            .child(mini("실행", vec!["magick {files} -resize 50%".into()]))
            .into_any_element();
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000060))
            .child(
                div()
                    .w(px((dialog_w - 48.).clamp(340., 780.)))
                    .max_w_full()
                    .h(px((dialog_h - 48.).clamp(300., 720.)))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded(px(14.))
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("바로 가기 메뉴 도움말")))
                            .child(button(t, tx("닫기"), "ctx_help_close", cx)),
                    )
                    .child(
                        div()
                            .id("ctx-help-scroll")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .pr_2()
                            .child(section(
                                "항목 넣고 빼기",
                                tx("아래 메뉴에서 항목을 끌어서 순서를 바꾸고, 숨긴 항목 칸으로 끌면 뺍니다. 숨긴 항목을 메뉴로 끌거나 +를 누르면 넣습니다.").to_string(),
                                drag_picture,
                            ))
                            .child(section(
                                "하위메뉴 그룹",
                                tx("하위메뉴 그룹을 만들면 그 안의 항목이 우클릭 메뉴에서 한 묶음으로 접힙니다. 그룹 줄의 \"여기에 추가\"를 고른 뒤 숨긴 항목을 넣으면 그룹 안에 들어갑니다. 그룹 줄로 바로 끌어다 놓아도 됩니다.").to_string(),
                                group_picture,
                            ))
                            .child(section(
                                "사용자 명령",
                                tx("선택한 파일을 스크립트나 프로그램에 넘겨 자동화합니다. {files}는 고른 파일 전체, {file}은 첫 파일, {dir}은 지금 폴더, {name}은 파일 이름입니다. 자리표시자가 없으면 고른 파일 경로를 명령 뒤에 붙입니다.").to_string(),
                                command_picture,
                            )),
                    ),
            )
            .into_any_element()
    }

    /// 사용자 명령 관리 창: 추가·수정·삭제·순서 바꾸기.
    fn user_commands_overlay(&self, dialog_w: f32, dialog_h: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = &self.theme;
        let mut rows: Vec<AnyElement> = Vec::new();
        if self.settings.user_commands.is_empty() {
            rows.push(
                div()
                    .p_3()
                    .text_color(t.muted)
                    .child(tx("아직 사용자 명령이 없습니다. 명령 추가를 눌러 이름과 실행할 명령을 적으세요."))
                    .into_any_element(),
            );
        }
        for (i, command) in self.settings.user_commands.iter().enumerate() {
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().font_weight(FontWeight::BOLD).overflow_hidden().whitespace_nowrap().text_ellipsis().child(command.name.clone()))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.muted)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(command.command.clone()),
                            ),
                    )
                    .child(button(t, "▲", &format!("user_command_up:{i}"), cx))
                    .child(button(t, "▼", &format!("user_command_down:{i}"), cx))
                    .child(button(t, tx("수정"), &format!("user_command_edit:{i}"), cx))
                    .child(button(t, tx("삭제"), &format!("user_command_delete:{i}"), cx))
                    .into_any_element(),
            );
        }
        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000060))
            .child(
                div()
                    .w(px((dialog_w - 48.).clamp(340., 720.)))
                    .max_w_full()
                    .h(px((dialog_h - 48.).clamp(300., 640.)))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded(px(14.))
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("사용자 명령")))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(button(t, tx("명령 추가"), "user_command_add", cx))
                                    .child(button(t, tx("닫기"), "user_commands_close", cx)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.muted)
                            .child(tx("우클릭 메뉴의 사용자 명령 안에 보입니다. {files} 고른 파일 전체 · {file} 첫 파일 · {dir} 지금 폴더 · {name} 파일 이름")),
                    )
                    .child(
                        div()
                            .id("user-commands-scroll")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pr_2()
                            .children(rows),
                    ),
            )
            .into_any_element()
    }

    fn settings_cards(&self, page: usize, cx: &mut Context<Self>) -> Vec<Card> {
        let t = self.theme.clone();
        let s = &self.settings;
        let pick = |label: &str, selected: bool, action: String| (label.to_string(), selected, action);
        match page {
            0 => {
                let language = lang::Lang::parse(&s.language);
                let languages = lang::Lang::ALL
                    .map(|lang| pick(lang.name(), lang == language, format!("language={}", lang.code())));
                let starts = [("pc", tx("내 PC")), ("home", tx("사용자 폴더")), ("last", tx("마지막으로 연 폴더"))].map(|(value, label)| pick(label, s.start_in == value, format!("start={value}")));
                vec![
                    card(&t, lang::t("settings.language"), vec![row(&t, "Language", "", choices(&t, languages.to_vec(), cx))]),
                    card(&t, tx("시작"), vec![row(&t, tx("처음 열 곳"), tx("프로그램을 켤 때와 새 패널이 처음 보여 줄 곳"), choices(&t, starts.to_vec(), cx))]),
                ]
            }
            1 => {
                let themes = [("light", tx("밝게")), ("dark", tx("어둡게")), ("system", tx("시스템 따라가기"))]
                    .map(|(value, label)| pick(label, s.theme == value || (value == "dark" && !matches!(s.theme.as_str(), "light" | "system")), format!("theme={value}")));
                let views = [("grid_l", tx("큰 아이콘")), ("grid", tx("보통 아이콘")), ("grid_s", tx("작은 아이콘")), ("list", tx("자세히")), ("simple", tx("간단히"))]
                    .map(|(value, label)| pick(label, s.view == value || (value == "list" && !crate::settings::VIEW_LEVELS.contains(&s.view.as_str())), format!("view={value}")));
                let sizes = [(11, tx("작게")), (12, tx("보통")), (13, tx("크게")), (15, tx("아주 크게"))].map(|(n, label)| pick(label, s.font_size == n, format!("font_size={n}")));
                let mut swatches = div().flex().flex_row().gap_2();
                for hex in ACCENTS {
                    let shown = theme::parse_hex(if hex.is_empty() { "c83c46" } else { hex }).unwrap_or(t.selected_bg);
                    let chosen = s.accent == hex;
                    let action: SharedString = format!("accent={hex}").into();
                    swatches = swatches.child(
                        div()
                            .id(ElementId::Name(action.clone()))
                            .w(px(26.))
                            .h(px(26.))
                            .rounded(px(13.))
                            .bg(shown)
                            .border_2()
                            .border_color(if chosen { t.text } else { rgba(0) })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx))),
                    );
                }
                vec![
                    card(
                        &t,
                        tx("테마"),
                        vec![
                            row(&t, tx("테마"), tx("색상은 실행 파일 옆 theme.txt로 바꿀 수 있습니다."), choices(&t, themes.to_vec(), cx)),
                            row(&t, tx("글자 크기"), tx("메뉴와 목록, 설정 글자에 모두 적용됩니다"), choices(&t, sizes.to_vec(), cx)),
                            row(&t, tx("강조 색"), tx("선택한 줄, 단추, 스위치에 쓰는 색"), swatches.into_any_element()),
                        ],
                    ),
                    card(
                        &t,
                        tx("목록"),
                        vec![
                            row(&t, tx("보기 방식"), "", choices(&t, views.to_vec(), cx)),
                            row(&t, tx("표시할 열"), tx("이름은 항상 보입니다. 칩을 눌러 켜고 끕니다. 패널이 좁으면 링크 대상, 파일 속성, 태그, 유형, 만든 날짜, 수정한 날짜, 크기 순서로 감춥니다"), column_chips(&t, s, cx)),
                            row(&t, tx("라벨·태그 저장"), tf!("{}개 기록 · 경로 기준으로 앱 설정에 저장합니다. 앱 안 이름 변경·이동은 따라가고, 복사·앱 밖 이동이나 다른 PC에서는 따라가지 않습니다", s.tag_records.len()), div().into_any_element()),
                        ],
                    ),
                ]
            }
            2 => {
                let key = s.sort.strip_suffix("_desc").unwrap_or(&s.sort);
                let sorts = [
                    ("name", tx("이름")),
                    ("size", tx("크기")),
                    ("date", tx("수정한 날짜")),
                    ("ext", tx("유형")),
                    ("created", tx("만든 날짜")),
                    ("link", tx("링크 대상")),
                    ("attrs", tx("파일 속성")),
                    ("tags", tx("태그")),
                ]
                    .map(|(value, label)| pick(label, key == value, format!("sort={value}")));
                vec![
                    card(
                        &t,
                        tx("표시할 항목"),
                        vec![
                            row(&t, tx("숨김 파일 보기"), tx("숨김·시스템 속성 파일과 점(.)으로 시작하는 이름"), switch(&t, "show_hidden", s.show_hidden, cx)),
                            row(&t, tx("파일 확장명 표시"), tx("끄면 report.txt를 report로 보여 줍니다"), switch(&t, "show_ext", s.show_ext, cx)),
                            row(&t, tx("상위 폴더(..) 줄 표시"), tx("끄면 목록 맨 위의 .. 줄이 사라집니다. 위로 가기는 도구줄 단추와 Backspace로 합니다"), switch(&t, "show_parent_row", s.show_parent_row, cx)),
                        ],
                    ),
                    card(&t, tx("열기"), vec![row(&t, tx("한 번 눌러서 열기"), tx("끄면 두 번 눌러야 합니다"), switch(&t, "single_click", s.single_click, cx))]),
                    card(
                        &t,
                        tx("도구"),
                        vec![
                            row(&t, tx("동기 탐색"), tx("한 패널이 옮기면 다른 패널도 같은 상대 위치로 따라갑니다"), switch(&t, "sync_nav", s.sync_nav, cx)),
                            row(&t, tx("폴더 크기 표시"), tx("기본 꺼짐. 켜면 보이는 폴더만 뒤에서 계산합니다. 끄면 돌던 계산도 멈춥니다"), switch(&t, "folder_size", s.folder_size, cx)),
                            row(&t, tx("병렬처리 (고사양 PC 추천)"), tx("기본 꺼짐. 켜면 압축 풀기와 문서 내용 검색을 여러 코어에 나눠 돌립니다. 코어가 많고 SSD인 PC에서 체감이 크고, 오래된 PC나 HDD에서는 오히려 느려지거나 다른 작업이 버벅일 수 있습니다"), switch(&t, "parallel", s.parallel, cx)),
                            row(&t, tx("검사 캐시"), tx("기본 켬. 중복·그림 검사의 해시와 그림 지문을 설정 폴더에 저장해 다시 검사할 때 파일을 또 읽지 않습니다. 파일 경로가 저장되므로 싫으면 끄세요. 최대 50,000개까지만 두고 오래 안 쓴 기록부터 지웁니다"), switch(&t, "scan_cache", s.scan_cache, cx)),
                            row(&t, tx("검사 캐시 지우기"), tx("저장된 파일 경로·해시·그림 지문을 모두 지웁니다. 다음 검사는 처음부터 다시 읽습니다"), button(&t, tx("지우기"), "scan_cache_clear", cx)),
                            row(&t, tx("작업공간·확장자 색상"), tx("저장·복원과 색상 규칙은 도구 창에서"), button(&t, tx("도구 열기"), "tools_open", cx)),
                        ],
                    ),
                    card(&t, tx("정렬"), vec![
                        row(&t, tx("기본 정렬"), tx("열 머리글로 바꾼 정렬이 다음 실행의 기본이 됩니다"), choices(&t, sorts.to_vec(), cx)),
                        row(&t, tx("폴더별 보기 기억"), tx("폴더마다 보기 방식과 정렬을 기억해 다시 열 때 그대로 보여 줍니다"), switch(&t, "remember_folder_view", s.remember_folder_view, cx)),
                        row(&t, tx("기억한 폴더 보기 지우기"), tf!("{}개 폴더", s.folder_views.len()), button(&t, tx("지우기"), "folder_views_clear", cx)),
                    ]),
                ]
            }
            3 => {
                let panels = [1, 2, 3, 4].map(|n| pick(&format!(" {n} "), s.panel_count == n, format!("panels={n}")));
                let side = if s.preview { s.preview_side.as_str() } else { "off" };
                let sides = [("off", tx("끔")), ("bottom", tx("아래")), ("right", tx("오른쪽"))]
                    .map(|(value, label)| pick(label, side == value, format!("side={value}")));
                vec![
                    card(
                        &t,
                        tx("화면 구성"),
                        vec![
                            row(&t, tx("화면 분할 (패널 수)"), "", choices(&t, panels.to_vec(), cx)),
                            row(&t, tx("패널 배치"), tx("패널 수에 맞춰 자동으로 나눕니다"), layout_choices(&t, s, cx)),
                            row(&t, tx("패널 크기 초기화"), tx("패널 경계를 끌어 크기를 바꿉니다"), button(&t, tx("패널 크기 초기화"), "panel_size_reset", cx)),
                            row(&t, tx("미리보기 위치"), tx("이미지·PDF를 보여 주는 곳"), choices(&t, sides.to_vec(), cx)),
                            row(&t, tx("비교 미리보기 (2개 선택)"), "", switch(&t, "compare_preview", s.compare_preview, cx)),
                            row(&t, tx("영상·음성 자동 재생"), tx("기본 꺼짐. 미리보기에서 파일을 고르면 바로 재생합니다"), switch(&t, "media_autoplay", s.media_autoplay, cx)),
                        ],
                    ),
                    card(
                        &t,
                        tx("백그라운드"),
                        vec![
                            row(&t, tx("트레이에 상주"), tx("아이콘을 더블클릭하면 창을 엽니다"), switch(&t, "tray", s.tray, cx)),
                            row(&t, tx("닫으면 트레이로 숨기기"), "", switch(&t, "close_to_tray", s.close_to_tray, cx)),
                        ],
                    ),
                ]
            }
            4 => {
                let starts = [("pc", tx("내 PC")), ("home", tx("사용자 폴더")), ("last", tx("마지막으로 연 폴더"))].map(|(value, label)| pick(label, s.start_in == value, format!("start={value}")));
                let fav_sorts = [("manual", tx("직접 정한 순서")), ("frequent", tx("자주 쓰는 순")), ("recent", tx("최근 쓴 순"))]
                    .map(|(value, label)| pick(label, s.fav_sort == value || (value == "manual" && !matches!(s.fav_sort.as_str(), "frequent" | "recent")), format!("fav_sort={value}")));
                let mut favs: Vec<Item> = vec![
                    row(&t, tx("즐겨찾기 순서"), tx("주소창 ▼ 목록과 이동 메뉴에 보이는 순서"), choices(&t, fav_sorts.to_vec(), cx)),
                    row(&t, tx("현재 폴더를 즐겨찾기에 추가"), "", button(&t, tx("추가"), "fav_add_current", cx)),
                ];
                if s.favorites.is_empty() {
                    favs.push(note(&t, tx("아직 즐겨찾기가 없습니다")));
                }
                for (i, fav) in s.favorites.iter().enumerate() {
                    let controls = div().flex().flex_row().gap_1()
                        .child(button(&t, "↑", &format!("fav_up:{i}"), cx))
                        .child(button(&t, "↓", &format!("fav_down:{i}"), cx))
                        .child(button(&t, "×", &format!("fav_del:{i}"), cx))
                        .into_any_element();
                    favs.push(row(&t, fav.display().to_string(), "", controls));
                }
                vec![
                    card(&t, tx("홈"), vec![row(&t, tx("처음 열 곳"), tx("프로그램을 켤 때와 새 탭이 처음 보여 줄 곳"), choices(&t, starts.to_vec(), cx))]),
                    card(&t, tx("즐겨찾기"), favs),
                ]
            }
            5 => {
                let conflicts = [("ask", tx("겹칠 때 묻기")), ("keep", tx("둘 다 남기기")), ("replace", tx("새 것으로 바꾸기")), ("newer", tx("더 새 파일이면 바꾸기")), ("skip", tx("그대로 두기"))]
                    .map(|(value, label)| {
                        let selected = match value {
                            "ask" => !matches!(s.conflict.as_str(), "keep" | "replace" | "newer" | "skip"),
                            "keep" => s.conflict == "keep",
                            other => s.conflict == other,
                        };
                        pick(label, selected, format!("conflict={value}"))
                    });
                let names = [("copy", tx("보고서 - 복사본.txt")), ("number", tx("보고서 (1).txt"))]
                    .map(|(value, label)| pick(label, (s.copy_name == "number") == (value == "number"), format!("copy_name={value}")));
                vec![
                    card(
                        &t,
                        tx("복사 및 이동"),
                        vec![
                            row(&t, tx("이름이 겹칠 때"), tx("앱에서 정한 대로 처리하고 Windows 확인 창은 다시 띄우지 않습니다"), choices(&t, conflicts.to_vec(), cx)),
                            row(&t, tx("둘 다 남길 때 새 이름"), "", choices(&t, names.to_vec(), cx)),
                        ],
                    ),
                    card(
                        &t,
                        tx("삭제"),
                        vec![
                            row(&t, tx("삭제하면 휴지통에 보관"), tx("끄면 바로 영구 삭제하며 항상 먼저 묻습니다"), switch(&t, "trash", s.trash, cx)),
                            row(&t, tx("휴지통으로 보내기 전에 확인"), "", switch(&t, "confirm_trash", s.confirm_trash, cx)),
                        ],
                    ),
                ]
            }
            6 => {
                let mut places: Vec<Item> = vec![note(&t, tx("사용자 폴더는 항상 포함합니다. 더 넣을 드라이브를 켜세요."))];
                for drive in crate::mypc::drive_roots().into_iter().filter(|d| !d.starts_with(['A', 'B'])) {
                    let used = self.indexing.drives.iter().any(|d| d.as_os_str() == drive.as_str());
                    places.push(row(&t, drive.clone(), "", switch(&t, format!("drive:{drive}"), used, cx)));
                }
                let status = if !s.index_on {
                    tx("끔 (폴더 순회)").to_string()
                } else if self.indexing.is_scanning() {
                    tf!("{}개 · 읽는 중", self.indexing.len())
                } else {
                    tf!("인덱싱 완료: {}개 파일", self.indexing.len())
                };
                let limits = [(crate::indexer::MAX_INDEXED_FILES, "600,000"), (1_500_000, "1,500,000"), (3_000_000, "3,000,000")]
                    .map(|(value, label)| pick(label, s.index_limit == value, format!("limit={value}")));
                let mut index: Vec<Item> = vec![row(
                    &t,
                    tx("검색 색인"),
                    status,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .when(s.index_on, |d| d.child(button(&t, tx("지금 다시 색인"), "reindex", cx)))
                        .child(switch(&t, "index_on", s.index_on, cx))
                        .into_any_element(),
                )];
                if s.index_on {
                    index.push(row(&t, tx("NTFS 빠른 색인 (관리자 확인)"), tx("처음 읽을 때만 확인합니다. 다음부터는 바뀐 폴더만 읽습니다."), switch(&t, "ntfs_index", s.ntfs_index, cx)));
                    index.push(row(&t, tx("색인 최대 개수"), tx("늘리면 메모리를 더 씁니다"), choices(&t, limits.to_vec(), cx)));
                }
                let mut excluded: Vec<Item> = Vec::new();
                for rule in &self.indexing.excluded {
                    excluded.push(row(&t, rule.clone(), "", button(&t, tx("빼기"), &format!("unexclude:{rule}"), cx)));
                }
                excluded.push(plain(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(button(&t, tx("지금 폴더를 색인에서 제외"), "exclude_here", cx))
                        .child(button(&t, tx("폴더 고르기…"), "exclude_pick", cx))
                        .into_any_element(),
                ));
                let content = vec![row(
                    &t,
                    tx("문서 내용 색인"),
                    tx("검색할 때 읽은 문서 글을 설정 폴더에 최대 32MB까지 저장해 다음 문서 내용 검색을 빠르게 합니다. 미리 전체를 읽지는 않으며, 끄면 저장한 글을 지웁니다. 문서 내용 검색은 한 번에 최근 수정한 문서부터 최대 5,000개까지만 읽습니다"),
                    switch(&t, "content_index", s.content_index, cx),
                )];
                vec![
                    card(&t, tx("검색할 곳"), places),
                    card(&t, tx("색인"), index),
                    card(&t, tx("문서 내용"), content),
                    card(&t, tx("검색에서 뺄 폴더"), excluded),
                ]
            }
            MENU_PAGE => {
                // 실제 화면은 도구막대+미리보기로 따로 그리므로, 이 카드는 설정 찾기에서
                // 도움말·사용자 명령·그룹을 찾을 수 있게 하는 용도다.
                let mut items: Vec<Item> = vec![
                    plain(self.context_profile_choices(cx)),
                    row(&t, tx("바로 가기 메뉴 도움말"), tx("항목 넣고 빼기, 하위메뉴 그룹, 사용자 명령을 글과 그림으로 봅니다"), button(&t, tx("도움말"), "ctx_help_open", cx)),
                    row(&t, tx("사용자 명령"), tx("선택한 파일을 스크립트나 프로그램에 넘겨 자동화합니다"), button(&t, tx("사용자 명령"), "user_commands_open", cx)),
                ];
                if (1..=3).contains(&s.context_profile) {
                    items.push(row(
                        &t,
                        tx("새 하위메뉴 그룹"),
                        tx("이름을 정해 그룹을 만들고 원하는 항목을 넣습니다"),
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(button(&t, tx("그룹 추가"), "cx_group_new", cx))
                            .child(button(&t, tx("구분선 추가"), "cx_add:-", cx))
                            .child(button(&t, tx("기본 구성으로 되돌리기"), "cx_reset", cx))
                            .into_any_element(),
                    ));
                }
                vec![card(&t, tx("우클릭 메뉴"), items)]
            }
            8 => {
                let hotkeys = HOTKEYS.map(|key| pick(if key.is_empty() { tx("사용 안 함") } else { key }, s.global_hotkey == key, format!("hotkey={key}")));
                let hover = t.hover_bg;
                let mut items: Vec<Item> = vec![note(&t, tx("항목을 누른 뒤 새 단축키를 누르세요 (Esc 취소)"))];
                for (i, (act, id, _)) in keymap::ALL.iter().enumerate() {
                    let act = *act;
                    let waiting = self.capture_shortcut == Some(act);
                    let current = self.keymap.label(act);
                    let text = if waiting {
                        tx("새 단축키를 누르세요").to_string()
                    } else if current.is_empty() {
                        "-".to_string()
                    } else {
                        current
                    };
                    let control = div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            div()
                                .id(("keyrow", i))
                                .px_2()
                                .py(px(2.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .whitespace_nowrap()
                                .when(waiting, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                                .when(!waiting, |d| d.bg(t.button_bg).hover(move |s| s.bg(hover)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.capture_shortcut = Some(act);
                                    cx.notify();
                                }))
                                .child(text),
                        )
                        .child(small_button(&t, ("keyclear", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                            this.keymap.set(act, None);
                            this.settings.shortcuts = this.keymap.overrides();
                            this.save_settings();
                            cx.notify();
                        })))
                        .into_any_element();
                    items.push(row(&t, lang::t(&format!("key.{id}")), "", control));
                }
                vec![
                    card(&t, tx("전역 단축키"), vec![row(&t, tx("검색 전역 단축키"), tx("다른 프로그램을 쓰는 중에도 이 키로 검색을 엽니다"), choices(&t, hotkeys.to_vec(), cx))]),
                    card(&t, tx("바꿀 수 있는 단축키"), items),
                ]
            }
            9 => {
                let chosen = match s.editor_path.as_str() {
                    "" => tx("내장 편집기").to_string(),
                    "notepad.exe" => tx("메모장").to_string(),
                    other => other.to_string(),
                };
                vec![
                    card(&t, tx("Windows"), vec![row(&t, tx("Windows 시작 시 실행"), tx("창 없이 트레이에서 시작합니다"), switch(&t, "autostart", s.autostart, cx))]),
                    card(
                        &t,
                        tx("다른 프로그램"),
                        vec![row(
                            &t,
                            tx("편집 프로그램"),
                            chosen,
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .child(button(&t, tx("내장 편집기"), "editor_reset", cx))
                                .child(button(&t, tx("메모장"), "editor_notepad", cx))
                                .child(button(&t, tx("고르기…"), "editor_pick", cx))
                                .into_any_element(),
                        )],
                    ),
                ]
            }
            _ => {
                let data = settings::settings_path().parent().map(|p| p.display().to_string()).unwrap_or_default();
                vec![
                    card(
                        &t,
                        tx("버전"),
                        vec![
                            row(&t, "R.S AllDir", updating::VERSION, div().into_any_element()),
                            row(&t, tx("업데이트"), self.update_status_text(), button(&t, self.update_text(), "update", cx)),
                            row(&t, tx("새 버전 자동 확인"), "", switch(&t, "update_check", s.update_check, cx)),
                            row(
                                &t,
                                tx("메모리"),
                                crate::memtrim::usage()
                                    .map(|(ws, private)| {
                                        format!("{:.0} MB / {:.0} MB", ws as f64 / 1_048_576.0, private as f64 / 1_048_576.0)
                                    })
                                    .unwrap_or_default(),
                                button(&t, tx("메모리 반환"), "mem_trim", cx),
                            ),
                            row(
                                &t,
                                tx("메모리 진단 로그"),
                                tx("반환할 때마다 설정 폴더 memory-log.txt에 전후 사용량을 남깁니다"),
                                switch(&t, "mem_log", s.mem_log, cx),
                            ),
                        ],
                    ),
                    card(
                        &t,
                        tx("파일과 링크"),
                        vec![
                            row(&t, tx("설정 폴더"), data, button(&t, tx("열기"), "open_data", cx)),
                            row(&t, tx("GitHub"), tx("소스, 릴리스, 이슈"), button(&t, tx("열기"), "open_site", cx)),
                        ],
                    ),
                ]
            }
        }
    }

    /// 우클릭 메뉴 구성 고르기: 기본, 커스텀 1~3.
    fn context_profile_choices(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.context_profile;
        let labels = [
            (0, tx("기본").to_string()),
            (4, tx("추천 (간소)").to_string()),
            (1, format!("{} 1", tx("커스텀"))),
            (2, format!("{} 2", tx("커스텀"))),
            (3, format!("{} 3", tx("커스텀"))),
        ];
        choices(&self.theme, labels.into_iter().map(|(n, label)| (label, on == n, format!("ctx_profile:{n}"))).collect(), cx)
    }

    /// 우클릭 메뉴 항목을 저장한 순서대로. Windows 기본 메뉴는 늘 맨 아래다.
    pub(crate) fn ordered_context_items(&self) -> Vec<(&'static str, &'static str)> {
        let mut items = theme::CONTEXT_ITEMS.to_vec();
        if !self.settings.context_order.is_empty() {
            // 저장해 둔 순서에 없는 새 항목은 짝이 되는 항목 바로 뒤에 둔다.
            let place = |id: &str| self.settings.context_order.iter().position(|x| x == id);
            items.sort_by_key(|(_, id)| place(id).or_else(|| (*id == "zip_create_named").then(|| place("zip_create")).flatten()).or_else(|| (*id == "terminal").then(|| place("properties")).flatten()).unwrap_or(usize::MAX));
        }
        items.sort_by_key(|(_, id)| *id == "shell_menu");
        items
    }

    /// 파일을 우클릭했을 때 실제로 나오는 줄. 감춘 항목과 상황에 맞지 않는 항목을 빼고,
    /// 묶음이 바뀌는 곳에 구분선(빈 글)을 넣는다. 설정의 미리보기도 같은 함수를 쓴다.
    pub(crate) fn context_entries(&self, has_file: bool, has_archive: bool, has_zip: bool, in_archive: bool) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let fits = |id: &str| match id {
            "zip_extract" | "zip_extract_folder" | "zip_extract_pick" => has_archive,
            "zip_add" => has_zip && !in_archive,
            "edit" => has_file && !in_archive,
            "terminal" => !in_archive,
            _ => true,
        };
        if (1..=4).contains(&self.settings.context_profile) {
            // 커스텀·추천: 늘어놓은 그대로. 구분선은 앞뒤·겹침만 정리한다.
            // 사용자가 만든 그룹은 부모 항목 하나로 접고, 자식은 context_children가 준다.
            // 그룹이 있으면 기본 묶음(압축 등)으로 또 접지 않는다. 사용자가 정한 모양 그대로다.
            let list: Vec<String> = if self.settings.context_profile == 4 {
                theme::SIMPLE_LAYOUT.iter().map(|s| s.to_string()).collect()
            } else {
                self.settings.context_custom[self.settings.context_profile - 1].clone()
            };
            let grouped = crate::context_groups::has_group(&list);
            let mut inside = false;
            // 손으로 고친 설정에 같은 항목이 두 번 있어도 메뉴에는 한 번만 보인다.
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            for (i, id) in list.iter().enumerate() {
                if let Some(name) = crate::context_groups::group_name(id) {
                    if !inside {
                        // 상황에 맞는 자식이 하나도 없으면 빈 그룹을 보이지 않는다.
                        let any = crate::context_groups::children(&list, i)
                            .iter()
                            .any(|child| child != "-" && Self::catalog_item(child).is_some_and(|(_, cid)| fits(cid)));
                        if any {
                            out.push((name.to_string(), format!("{}{i}", crate::context_groups::GROUP_ID_PREFIX)));
                        }
                    }
                    inside = true;
                } else if crate::context_groups::is_group_end(id) {
                    inside = false;
                } else if inside {
                    continue;
                } else if id == "-" {
                    if out.last().is_some_and(|(_, last)| !last.is_empty()) {
                        out.push((String::new(), String::new()));
                    }
                } else if let Some((label, id)) = Self::catalog_item(id).filter(|(_, id)| fits(id)) {
                    if seen.insert(id.to_string()) {
                        out.push((label.to_string(), id.to_string()));
                    }
                }
            }
            while out.last().is_some_and(|(_, id)| id.is_empty()) {
                out.pop();
            }
            // 다 지운 커스텀이라도 빈 메뉴가 뜨지 않게 Windows 메뉴는 남긴다.
            if out.is_empty() {
                out.push(("Windows 메뉴 더 보기".into(), "shell_menu".into()));
            }
            let out = if grouped { Self::clean_separators(out) } else { Self::group_context(out) };
            return self.with_user_commands(out, in_archive);
        }
        let mut last: Option<u8> = None;
        for (label, id) in self.ordered_context_items() {
            if self.settings.context_hidden.iter().any(|h| h == id) {
                continue;
            }
            if !fits(id) {
                continue;
            }
            let group = theme::context_group(id);
            if last.is_some_and(|g| g != group) {
                out.push((String::new(), String::new()));
            }
            last = Some(group);
            out.push((label.to_string(), id.to_string()));
        }
        Self::group_context(out)
    }

    /// 사용자 명령 묶음을 Windows 메뉴 바로 앞에 넣는다. 명령이 없거나 압축 안이면 넣지 않는다.
    fn with_user_commands(&self, mut entries: Vec<(String, String)>, in_archive: bool) -> Vec<(String, String)> {
        if in_archive || self.settings.user_commands.is_empty() || entries.iter().any(|(_, id)| id == "ctx_user_commands") {
            return entries;
        }
        let at = entries.iter().position(|(_, id)| id == "shell_menu").unwrap_or(entries.len());
        let mut insert = Vec::new();
        if at > 0 && !entries[at - 1].1.is_empty() {
            insert.push((String::new(), String::new()));
        }
        insert.push(("사용자 명령".to_string(), "ctx_user_commands".to_string()));
        entries.splice(at..at, insert);
        entries
    }

    /// 겹친·맨 앞뒤 구분선을 정리한다.
    fn clean_separators(entries: Vec<(String, String)>) -> Vec<(String, String)> {
        let mut cleaned: Vec<(String, String)> = Vec::new();
        for entry in entries {
            if entry.1.is_empty() && (cleaned.is_empty() || cleaned.last().is_some_and(|(_, id)| id.is_empty())) {
                continue;
            }
            cleaned.push(entry);
        }
        while cleaned.last().is_some_and(|(_, id)| id.is_empty()) {
            cleaned.pop();
        }
        cleaned
    }

    /// 묶을 수 있는 항목을 하위 메뉴 부모 하나로 접는다. 묶음에 하나만 남으면 접지 않는다.
    fn group_context(entries: Vec<(String, String)>) -> Vec<(String, String)> {
        let mut counts: std::collections::HashMap<&'static str, usize> = std::collections::HashMap::new();
        for (_, id) in &entries {
            if let Some((_, parent)) = theme::context_parent(id) {
                *counts.entry(parent).or_default() += 1;
            }
        }
        let mut out: Vec<(String, String)> = Vec::new();
        for (label, id) in entries {
            match theme::context_parent(&id) {
                Some((parent_label, parent)) if counts.get(parent).copied().unwrap_or(0) > 1 => {
                    if !out.iter().any(|(_, shown)| shown == parent) {
                        out.push((parent_label.to_string(), parent.to_string()));
                    }
                }
                _ => out.push((label, id)),
            }
        }
        Self::clean_separators(out)
    }

    /// 우클릭 하위 메뉴에 실제로 보일 항목. 감춘 항목과 상황에 맞지 않는 항목은 뺀다.
    pub(crate) fn context_children(&self, parent: &str, has_file: bool, has_archive: bool, has_zip: bool, in_archive: bool) -> Vec<(String, String)> {
        let fits = |id: &str| match id {
            "zip_extract" | "zip_extract_folder" | "zip_extract_pick" => has_archive,
            "zip_add" => has_zip && !in_archive,
            "edit" => has_file && !in_archive,
            "terminal" => !in_archive,
            _ => true,
        };
        if parent == "ctx_user_commands" {
            if in_archive {
                return Vec::new();
            }
            return self
                .settings
                .user_commands
                .iter()
                .enumerate()
                .map(|(i, command)| (command.name.clone(), format!("user_cmd:{i}")))
                .collect();
        }
        // 사용자가 만든 그룹: 목록에서 그 그룹의 자식을 그대로 준다.
        if let Some(at) = parent
            .strip_prefix(crate::context_groups::GROUP_ID_PREFIX)
            .and_then(|n| n.parse::<usize>().ok())
        {
            let n = self.settings.context_profile;
            if !(1..=3).contains(&n) {
                return Vec::new();
            }
            let list = &self.settings.context_custom[n - 1];
            if !list.get(at).is_some_and(|t| crate::context_groups::is_group_start(t)) {
                return Vec::new();
            }
            let mut out: Vec<(String, String)> = Vec::new();
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            for id in crate::context_groups::children(list, at) {
                if id == "-" {
                    if out.last().is_some_and(|(_, last)| !last.is_empty()) {
                        out.push((String::new(), String::new()));
                    }
                } else if let Some((label, id)) = Self::catalog_item(&id).filter(|(_, id)| fits(id)) {
                    if seen.insert(id.to_string()) {
                        out.push((label.to_string(), id.to_string()));
                    }
                }
            }
            return Self::clean_separators(out);
        }
        let Some(children) = theme::context_submenu(parent) else {
            return Vec::new();
        };
        let allowed = |id: &str| {
            if !fits(id) {
                return false;
            }
            match self.settings.context_profile {
                4 => theme::SIMPLE_LAYOUT.contains(&id),
                1..=3 => self.settings.context_custom[self.settings.context_profile - 1].iter().any(|item| item == id),
                _ => !self.settings.context_hidden.iter().any(|hidden| hidden == id),
            }
        };
        let mut out: Vec<(String, String)> = Vec::new();
        for &(label, id) in children {
            if id.is_empty() {
                if out.last().is_some_and(|(_, last)| !last.is_empty()) {
                    out.push((String::new(), String::new()));
                }
            } else if allowed(id) {
                // 라벨은 카탈로그의 것을 쓴다 (압축 항목 이름이 한곳에서 관리되게).
                out.push((Self::catalog_item(id).map(|(label, _)| label).unwrap_or(label).to_string(), id.to_string()));
            }
        }
        Self::clean_separators(out)
    }

    /// 커스텀 메뉴에 넣을 수 있는 모든 항목: 기본 항목과 추가 항목.
    pub(crate) fn catalog() -> impl Iterator<Item = (&'static str, &'static str)> {
        theme::CONTEXT_ITEMS.iter().chain(theme::EXTRA_ITEMS.iter()).copied()
    }

    pub(crate) fn catalog_item(id: &str) -> Option<(&'static str, &'static str)> {
        Self::catalog().find(|(_, i)| *i == id)
    }

    /// 커스텀 메뉴를 기본 메뉴와 같은 구성으로 채운다.
    fn default_custom_layout() -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut last: Option<u8> = None;
        for (_, id) in theme::CONTEXT_ITEMS {
            let group = theme::context_group(id);
            if last.is_some_and(|g| g != group) {
                out.push("-".into());
            }
            last = Some(group);
            out.push(id.to_string());
        }
        out
    }

    pub(crate) fn setting_action(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some((key, value)) = id.split_once('=').filter(|_| !id.contains(':')) {
            match key {
                "language" => {
                    self.settings.language = value.into();
                    lang::set_current(lang::Lang::parse(value));
                    self.places = ui_panel::quick_places();
                }
                "panels" => {
                    if let Ok(n) = value.parse() {
                        self.set_panel_count(n);
                    }
                }
                "side" => {
                    self.settings.preview_side = value.into();
                    self.settings.preview = value != "off";
                }
                "layout" if matches!(value, "grid" | "row" | "column") => {
                    self.settings.panel_layout = value.into();
                }
                "theme" => {
                    self.settings.theme = value.into();
                    self.apply_theme();
                }
                "view" => self.settings.view = value.into(),
                "start" => self.settings.start_in = value.into(),
                "font_size" => {
                    self.settings.font_size = value.parse().unwrap_or(12);
                    settings::FONT_SIZE.store(self.settings.font_size, std::sync::atomic::Ordering::Relaxed);
                }
                "accent" => {
                    self.settings.accent = value.into();
                    self.apply_theme();
                }
                "sort" => {
                    self.settings.sort = value.into();
                    for p in &mut self.panels {
                        p.sort.clear();
                    }
                    self.refresh_all();
                }
                "limit" => {
                    if let Ok(n) = value.parse::<usize>() {
                        self.settings.index_limit = n.clamp(10_000, 3_000_000);
                        self.apply_index_options();
                    }
                }
                "copy_name" => self.settings.copy_name = value.into(),
                "conflict" => self.settings.conflict = value.into(),
                "hotkey" => {
                    self.settings.global_hotkey = value.into();
                    // 먼저 내려놓아야 같은 키를 다시 등록할 수 있다.
                    self.hotkeys = None;
                    if let Some(binding) = hotkey::Binding::parse(1, value) {
                        match hotkey::start(vec![binding]) {
                            Ok(keys) => {
                                if !keys.failed.is_empty() {
                                    self.status = tx("전역 단축키를 등록하지 못했습니다 (다른 프로그램이 쓰는 중일 수 있습니다)").into();
                                }
                                self.hotkeys = Some(keys);
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                _ => {}
            }
        } else {
            match id {
                "show_hidden" => {
                    self.settings.show_hidden = !self.settings.show_hidden;
                    self.refresh_all();
                    // 점 항목은 맨 위에 생긴다. 굴린 위치가 남으면 안 보이므로 맨 위로.
                    for p in &self.panels {
                        p.scroll_to_top();
                    }
                }
                "ntfs_index" => {
                    self.settings.ntfs_index = !self.settings.ntfs_index;
                    self.apply_index_options();
                }
                "index_on" => {
                    self.settings.index_on = !self.settings.index_on;
                    self.apply_index_options();
                }
                "content_index" => {
                    self.settings.content_index = !self.settings.content_index;
                    if !self.settings.content_index {
                        // 끄면 저장해 둔 문서 글도 함께 지운다.
                        crate::content_index::clear();
                    }
                }
                "exclude_here" => {
                    let here = self.panels[self.active].path().display().to_string();
                    if !self.indexing.excluded.contains(&here) {
                        self.indexing.toggle_excluded(here);
                    }
                }
                "editor_reset" => self.settings.editor_path.clear(),
                "editor_notepad" => self.settings.editor_path = "notepad.exe".into(),
                "editor_pick" => {
                    self.pick(false, tx("편집 프로그램"), cx, |this, program| {
                        this.settings.editor_path = program.display().to_string();
                        this.settings.save();
                    });
                }
                "exclude_pick" => {
                    self.pick(true, tx("검색에서 뺄 폴더"), cx, |this, dest| {
                        let rule = dest.display().to_string();
                        if !this.indexing.excluded.contains(&rule) {
                            this.indexing.toggle_excluded(rule);
                        }
                    });
                }
                "trash" => self.settings.trash = !self.settings.trash,
                "show_ext" => self.settings.show_ext = !self.settings.show_ext,
                "show_parent_row" => {
                    self.settings.show_parent_row = !self.settings.show_parent_row;
                    for p in &mut self.panels {
                        p.show_parent = self.settings.show_parent_row;
                    }
                    // 줄 수가 바뀌면 uniform_list의 굴린 위치와 어긋나 맨 위
                    // 항목(점 폴더 등)이 가려질 수 있다. 다시 읽고 맨 위로 맞춘다.
                    self.refresh_all();
                    for p in &self.panels {
                        p.scroll_to_top();
                    }
                }
                "single_click" => self.settings.single_click = !self.settings.single_click,
                "sync_nav" => self.toggle_sync_nav(),
                "folder_size" => self.toggle_folder_size(),
                "parallel" => {
                    self.settings.parallel = !self.settings.parallel;
                    crate::parallel::set_enabled(self.settings.parallel);
                }
                "scan_cache" => self.settings.scan_cache = !self.settings.scan_cache,
                "scan_cache_clear" => {
                    crate::scan_cache::clear_default();
                    self.status = tx("검사 캐시를 지웠습니다").into();
                }
                "mem_trim" => {
                    crate::memtrim::trim("manual");
                    self.status = tx("메모리를 윈도우에 돌려줬습니다").into();
                }
                "mem_log" => {
                    self.settings.mem_log = !self.settings.mem_log;
                    crate::memtrim::set_log(self.settings.mem_log);
                    if self.settings.mem_log {
                        crate::memtrim::trim("log-on");
                    }
                }
                "remember_folder_view" => self.settings.remember_folder_view = !self.settings.remember_folder_view,
                "folder_views_clear" => self.settings.folder_views.clear(),
                "ctx_help_open" => {
                    self.settings_page = MENU_PAGE;
                    if self.input_mode == InputMode::SettingsFind {
                        self.cancel_input();
                    }
                    self.context_help_open = true;
                    self.user_commands_open = false;
                }
                "ctx_help_close" => self.context_help_open = false,
                "user_commands_open" => {
                    self.settings_page = MENU_PAGE;
                    if self.input_mode == InputMode::SettingsFind {
                        self.cancel_input();
                    }
                    self.user_commands_open = true;
                    self.context_help_open = false;
                }
                "user_commands_close" => self.user_commands_open = false,
                "user_command_add" => {
                    self.user_commands_open = false;
                    self.user_command_edit = None;
                    self.user_command_pending_name.clear();
                    self.start_input(InputMode::UserCommandName, "");
                }
                "tools_open" => {
                    self.show_settings = false;
                    self.tools_open = true;
                }
                "open_data" => {
                    if let Some(dir) = settings::settings_path().parent() {
                        let _ = std::fs::create_dir_all(dir);
                        if let Err(e) = fs_ops::open_path(dir) {
                            self.status = e;
                        }
                    }
                }
                "open_site" => {
                    if let Err(e) = fs_ops::open_path(std::path::Path::new("https://github.com/redstarj/rs-alldir")) {
                        self.status = e;
                    }
                }
                "tray" => {
                    self.settings.tray = !self.settings.tray;
                    // 다시 켤 때까지 기다리지 않고 바로 반영한다. 예전에는
                    // 켠 뒤 창을 닫으면 아이콘 없이 숨기만 해 다시 열 길이 없었다.
                    if self.settings.tray {
                        if self.tray.is_none() {
                            self.tray = Some(crate::tray::Tray::start());
                        }
                    } else {
                        self.stop_tray();
                    }
                }
                "autostart" => {
                    self.settings.autostart = !self.settings.autostart;
                    set_autostart(self.settings.autostart);
                }
                "reindex" => self.indexing.reindex(),
                "update_check" => {
                    self.settings.update_check = !self.settings.update_check;
                    if self.settings.update_check {
                        self.check_update();
                    }
                }
                "update" => self.update_clicked(),
                "close_to_tray" => self.settings.close_to_tray = !self.settings.close_to_tray,
                "compare_preview" => self.settings.compare_preview = !self.settings.compare_preview,
                "media_autoplay" => self.settings.media_autoplay = !self.settings.media_autoplay,
                "panel_size_reset" => {
                    self.settings.panel_col_weights.clear();
                    self.settings.panel_row_weights.clear();
                }
            "confirm_trash" => self.settings.confirm_trash = !self.settings.confirm_trash,
            "col_date" => self.settings.col_date = !self.settings.col_date,
            "col_type" => self.settings.col_type = !self.settings.col_type,
            "col_size" => self.settings.col_size = !self.settings.col_size,
            "col_created" => self.settings.col_created = !self.settings.col_created,
            "col_link" => self.settings.col_link = !self.settings.col_link,
            "col_attrs" => self.settings.col_attrs = !self.settings.col_attrs,
            "col_tags" => self.settings.col_tags = !self.settings.col_tags,
                "fav_add_current" => {
                    let here = self.panels[self.active].path().to_path_buf();
                    if !crate::mypc::is(&here) && !self.settings.favorites.contains(&here) {
                        self.settings.favorites.push(here);
                    }
                }
                _ => {
                    if let Some(value) = id.strip_prefix("fav_sort=") {
                        self.settings.fav_sort = value.to_string();
                    } else if let Some((verb, arg)) = id.strip_prefix("fav_").and_then(|r| r.split_once(':')) {
                        if let Ok(i) = arg.parse::<usize>() {
                            match verb {
                                "del" => { if i < self.settings.favorites.len() { self.settings.favorites.remove(i); } }
                                "up" => { if i > 0 && i < self.settings.favorites.len() { self.settings.favorites.swap(i, i - 1); } }
                                "down" => { if i + 1 < self.settings.favorites.len() { self.settings.favorites.swap(i, i + 1); } }
                                _ => {}
                            }
                        }
                    } else if let Some((verb, arg)) = id.strip_prefix("user_command_").and_then(|r| r.split_once(':')) {
                        if let Ok(i) = arg.parse::<usize>() {
                            match verb {
                                "edit" => {
                                    if let Some(command) = self.settings.user_commands.get(i).cloned() {
                                        self.user_commands_open = false;
                                        self.user_command_edit = Some(i);
                                        self.user_command_pending_name.clear();
                                        self.start_input(InputMode::UserCommandName, command.name);
                                    }
                                }
                                "delete" => {
                                    if i < self.settings.user_commands.len() {
                                        self.settings.user_commands.remove(i);
                                    }
                                }
                                "up" => {
                                    if i > 0 && i < self.settings.user_commands.len() {
                                        self.settings.user_commands.swap(i, i - 1);
                                    }
                                }
                                "down" => {
                                    if i + 1 < self.settings.user_commands.len() {
                                        self.settings.user_commands.swap(i, i + 1);
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else if let Some(drive) = id.strip_prefix("drive:") {
                        self.indexing.toggle_drive(PathBuf::from(drive));
                    } else if let Some(rule) = id.strip_prefix("unexclude:") {
                        self.indexing.toggle_excluded(rule.to_string());
                    } else if let Some(n) = id.strip_prefix("ctx_profile:") {
                        let n: usize = n.parse().unwrap_or(0).min(4);
                        self.settings.context_profile = n;
                        self.context_group_target = None;
                        // 처음 고르는 커스텀은 기본 구성으로 시작해, 빼고 바꾸는 쪽으로 만든다.
                        if (1..=3).contains(&n) && self.settings.context_custom[n - 1].is_empty() {
                            self.settings.context_custom[n - 1] = Self::default_custom_layout();
                        }
                    } else if id == "cx_reset" {
                        // 4는 추천 구성이라 커스텀 목록이 없다 (context_custom은 1~3뿐).
                        let n = self.settings.context_profile;
                        if (1..=3).contains(&n) {
                            self.settings.context_custom[n - 1] = Self::default_custom_layout();
                            self.context_group_target = None;
                        }
                    } else if id == "cx_group_new" {
                        self.context_group_edit = Some(None);
                        let count = {
                            let n = self.settings.context_profile;
                            if (1..=3).contains(&n) {
                                crate::context_groups::group_starts(&self.settings.context_custom[n - 1]).len()
                            } else {
                                0
                            }
                        };
                        self.start_input(InputMode::ContextGroupName, tf!("내 그룹 {}", count + 1));
                    } else if let Some((verb, arg)) = id.strip_prefix("cx_").and_then(|r| r.split_once(':')) {
                        let n = self.settings.context_profile;
                        if (1..=3).contains(&n) {
                            match verb {
                                "group_rename" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        let name = crate::context_groups::group_name(
                                            self.settings.context_custom[n - 1].get(i).map(|s| s.as_str()).unwrap_or_default(),
                                        )
                                        .unwrap_or_default()
                                        .to_string();
                                        self.context_group_edit = Some(Some(i));
                                        self.start_input(InputMode::ContextGroupName, name);
                                    }
                                }
                                "group_target" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        // 같은 그룹을 다시 누르면 추가 대상을 푼다(맨 위에 넣기).
                                        self.context_group_target = if self.context_group_target == Some(i) { None } else { Some(i) };
                                    }
                                }
                                "group_unwrap" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        crate::context_groups::unwrap_group(&mut self.settings.context_custom[n - 1], i);
                                        self.context_group_target = None;
                                    }
                                }
                                "out" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        crate::context_groups::take_out_of_group(&mut self.settings.context_custom[n - 1], i);
                                    }
                                }
                                "up" | "down" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        crate::context_groups::move_item(&mut self.settings.context_custom[n - 1], i, verb == "up");
                                        self.context_group_target = None;
                                    }
                                }
                                "del" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        let list = &mut self.settings.context_custom[n - 1];
                                        if i < list.len() {
                                            if crate::context_groups::is_group_token(&list[i]) {
                                                crate::context_groups::unwrap_group(list, i);
                                            } else {
                                                list.remove(i);
                                            }
                                        }
                                        self.context_group_target = None;
                                    }
                                }
                                "sep" => {
                                    if let Ok(i) = arg.parse::<usize>() {
                                        let list = &mut self.settings.context_custom[n - 1];
                                        if i < list.len() {
                                            list.insert(i + 1, "-".into());
                                        }
                                    }
                                }
                                "add" => {
                                    let target = self.context_group_target.filter(|at| {
                                        self.settings.context_custom[n - 1]
                                            .get(*at)
                                            .is_some_and(|t| crate::context_groups::is_group_start(t))
                                    });
                                    match target {
                                        // 구분선은 그룹 안에도 넣을 수 있다.
                                        Some(at) if arg == "-" => {
                                            let list = &mut self.settings.context_custom[n - 1];
                                            let end = list
                                                .iter()
                                                .skip(at + 1)
                                                .position(|t| crate::context_groups::is_group_end(t))
                                                .map(|p| at + 1 + p)
                                                .unwrap_or(list.len());
                                            list.insert(end, "-".into());
                                        }
                                        Some(at) => {
                                            crate::context_groups::put_into_group(
                                                &mut self.settings.context_custom[n - 1],
                                                at,
                                                arg,
                                            );
                                        }
                                        None => self.settings.context_custom[n - 1].push(arg.to_string()),
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else if let Some(item) = id.strip_prefix("ctx_hide:") {
                        if let Some(pos) = self.settings.context_hidden.iter().position(|x| x == item) {
                            self.settings.context_hidden.remove(pos);
                        } else {
                            self.settings.context_hidden.push(item.to_string());
                        }
                    } else if let Some((item, up)) = id
                        .strip_prefix("ctx_up:")
                        .map(|i| (i, true))
                        .or_else(|| id.strip_prefix("ctx_down:").map(|i| (i, false)))
                    {
                        let mut order: Vec<String> = self.ordered_context_items().iter().map(|(_, i)| i.to_string()).collect();
                        if let Some(pos) = order.iter().position(|x| x == item) {
                            let to = if up { pos.saturating_sub(1) } else { (pos + 1).min(order.len() - 1) };
                            order.swap(pos, to);
                        }
                        self.settings.context_order = order;
                    }
                }
            }
        }
        self.save_settings();
        cx.notify();
    }
}
