//! 설정창: 왼쪽에 분류, 오른쪽에 카드로 묶은 항목. egui판(0.17)의 settings_window와 같은 구성.

use super::*;
use crate::ui_panel::small_button;

pub(crate) const SETTINGS_PAGES: &[&str] = &["일반", "모양", "탐색", "검색", "파일 작업", "바로 가기 메뉴", "단축키"];

/// 검색 전역 단축키 선택지 (egui판과 같다). 빈 글은 사용 안 함.
const HOTKEYS: [&str; 4] = ["Ctrl+Alt+F", "Ctrl+Alt+Space", "Win+Alt+F", ""];

/// 켜고 끄는 스위치.
fn switch(t: &Theme, id: impl Into<SharedString>, on: bool, cx: &mut Context<App>) -> AnyElement {
    let action: SharedString = id.into();
    div()
        .id(ElementId::Name(action.clone()))
        .w(px(38.))
        .h(px(20.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .px(px(3.))
        .rounded(px(10.))
        .border_1()
        .border_color(t.border)
        .bg(if on { t.selected_bg } else { t.button_bg })
        .when(on, |d| d.justify_end())
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
        .child(div().w(px(14.)).h(px(14.)).rounded(px(7.)).bg(if on { t.selected_text } else { t.muted }))
        .into_any_element()
}

/// 여러 값 가운데 하나를 고르는 단추 줄. (이름, 골라졌는지, 누르면 할 일)
fn choices(t: &Theme, options: Vec<(String, bool, String)>, cx: &mut Context<App>) -> AnyElement {
    let hover = t.hover_bg;
    let mut row = div().flex().flex_row().flex_wrap().justify_end().gap_1();
    for (label, selected, action) in options {
        let action: SharedString = action.into();
        row = row.child(
            div()
                .id(ElementId::Name(action.clone()))
                .px_2()
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .whitespace_nowrap()
                .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                .when(!selected, |d| d.bg(t.button_bg).hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
                .child(label),
        );
    }
    row.into_any_element()
}

/// 누르면 한 가지 일을 하는 단추.
fn button(t: &Theme, label: impl Into<SharedString>, action: &str, cx: &mut Context<App>) -> AnyElement {
    let action: SharedString = action.to_string().into();
    small_button(t, ElementId::Name(action.clone()))
        .on_click(cx.listener(move |this, _, _, cx| this.setting_action(&action, cx)))
        .child(label.into())
        .into_any_element()
}

/// 왼쪽에 이름과 설명, 오른쪽에 조작 단추를 둔 한 줄.
fn row(t: &Theme, title: impl Into<SharedString>, description: impl Into<SharedString>, control: AnyElement) -> AnyElement {
    let description: SharedString = description.into();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(title.into())
                .when(!description.is_empty(), |d| d.child(div().text_size(px(12.5)).text_color(t.muted).child(description))),
        )
        .child(div().max_w(px(360.)).child(control))
        .into_any_element()
}

/// 흐린 설명 한 줄.
fn note(t: &Theme, text: impl Into<SharedString>) -> AnyElement {
    div().text_size(px(12.5)).text_color(t.muted).child(text.into()).into_any_element()
}

/// 제목이 붙은 카드. 항목 사이에는 가는 선을 긋는다.
fn card(t: &Theme, title: impl Into<SharedString>, items: Vec<AnyElement>) -> AnyElement {
    let mut body = div().flex().flex_col().gap_2().px_3().py_2().rounded(px(8.)).border_1().border_color(t.border);
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            body = body.child(div().h(px(1.)).bg(t.border));
        }
        body = body.child(item);
    }
    div().flex_shrink_0().flex().flex_col().gap_1().child(div().font_weight(FontWeight::BOLD).child(title.into())).child(body).into_any_element()
}

impl App {
    pub(crate) fn render_settings(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        let hover = t.hover_bg;
        let mut nav = div()
            .w(px(170.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_1()
            .pr_2()
            .border_r_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .pb_2()
                    .text_size(px(20.))
                    .child(div().font_family(winicons::FONT).text_color(t.accent).child(winicons::SETTINGS))
                    .child(tx("설정")),
            );
        for (i, name) in SETTINGS_PAGES.iter().enumerate() {
            let selected = self.settings_page == i;
            nav = nav.child(
                div()
                    .id(("setpage", i))
                    .px_2()
                    .py_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_page = i;
                        this.capture_shortcut = None;
                        cx.notify();
                    }))
                    .child(tx(name)),
            );
        }
        let cards = self.settings_cards(cx);
        let page = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap_2()
            .pl_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(20.)).child(tx(SETTINGS_PAGES[self.settings_page])))
                    .child(
                        small_button(&t, "setclose")
                            .font_family(winicons::FONT)
                            .child(winicons::CLOSE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_settings = false;
                                this.capture_shortcut = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id(("setrows", self.settings_page))
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .pr_2()
                    .children(cards),
            );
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
            .bg(rgba(0x00000040))
            .child(
                div()
                    .w(px(840.))
                    .max_w_full()
                    .h(px((height - 80.).clamp(360., 640.)))
                    .flex()
                    .flex_row()
                    .p_3()
                    .rounded(px(10.))
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .shadow_lg()
                    .child(nav)
                    .child(page),
            )
            .into_any_element()
    }

    fn settings_cards(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.theme.clone();
        let s = &self.settings;
        let pick = |label: &str, selected: bool, action: String| (label.to_string(), selected, action);
        match self.settings_page {
            0 => {
                let language = lang::Lang::parse(&s.language);
                let languages = ["ko", "en", "ja", "zh"]
                    .map(|code| pick(lang::Lang::parse(code).name(), lang::Lang::parse(code) == language, format!("language={code}")));
                let hotkeys = HOTKEYS.map(|key| {
                    pick(if key.is_empty() { tx("사용 안 함") } else { key }, s.global_hotkey == key, format!("hotkey={key}"))
                });
                let panels = [1, 2, 3, 4].map(|n| pick(&format!(" {n} "), s.panel_count == n, format!("panels={n}")));
                let side = if s.preview { s.preview_side.as_str() } else { "off" };
                let sides = [("off", tx("끔")), ("bottom", tx("아래")), ("right", tx("오른쪽"))]
                    .map(|(value, label)| pick(label, side == value, format!("side={value}")));
                vec![
                    card(&t, lang::t("settings.language"), vec![row(&t, "Language", "", choices(&t, languages.to_vec(), cx))]),
                    card(
                        &t,
                        tx("백그라운드"),
                        vec![
                            row(&t, tx("트레이에 상주"), tx("다시 켜면 적용됩니다"), switch(&t, "tray", s.tray, cx)),
                            row(&t, tx("닫으면 트레이로 숨기기"), "", switch(&t, "close_to_tray", s.close_to_tray, cx)),
                            row(&t, tx("Windows 시작 시 실행"), tx("창 없이 트레이에서 시작합니다"), switch(&t, "autostart", s.autostart, cx)),
                            row(&t, tx("검색 전역 단축키"), "", choices(&t, hotkeys.to_vec(), cx)),
                        ],
                    ),
                    card(
                        &t,
                        tx("화면 구성"),
                        vec![
                            row(&t, tx("화면 분할 (패널 수)"), "", choices(&t, panels.to_vec(), cx)),
                            row(&t, tx("미리보기 위치"), tx("이미지·PDF를 보여 주는 곳"), choices(&t, sides.to_vec(), cx)),
                            row(&t, tx("비교 미리보기 (2개 선택)"), "", switch(&t, "compare_preview", s.compare_preview, cx)),
                        ],
                    ),
                    card(
                        &t,
                        tx("메모리"),
                        vec![row(&t, tx("그래픽 방식"), tx("GPUI판은 DirectX 11로만 그립니다. Vulkan·DirectX 12·OpenGL은 고를 수 없습니다."), div().child("DirectX 11").into_any_element())],
                    ),
                    card(
                        &t,
                        tx("업데이트"),
                        vec![
                            row(&t, tx("새 버전 자동 확인"), "", switch(&t, "update_check", s.update_check, cx)),
                            row(&t, tx("업데이트"), "", button(&t, self.update_text(), "update", cx)),
                        ],
                    ),
                ]
            }
            1 => {
                let themes = [("light", tx("밝게")), ("dark", tx("어둡게"))].map(|(value, label)| pick(label, (s.theme == "light") == (value == "light"), format!("theme={value}")));
                let views = [("list", tx("목록")), ("grid", tx("격자"))].map(|(value, label)| pick(label, (s.view == "grid") == (value == "grid"), format!("view={value}")));
                vec![
                    card(&t, tx("테마"), vec![row(&t, tx("테마"), tx("색상은 실행 파일 옆 theme.txt로 바꿀 수 있습니다."), choices(&t, themes.to_vec(), cx))]),
                    card(
                        &t,
                        tx("목록과 미리보기"),
                        vec![
                            row(&t, tx("보기 방식"), "", choices(&t, views.to_vec(), cx)),
                            row(&t, tx("수정한 날짜 칸"), tx("패널이 좁으면 유형, 날짜, 크기 순서로 감춥니다"), switch(&t, "col_date", s.col_date, cx)),
                            row(&t, tx("유형 칸"), "", switch(&t, "col_type", s.col_type, cx)),
                            row(&t, tx("크기 칸"), "", switch(&t, "col_size", s.col_size, cx)),
                        ],
                    ),
                ]
            }
            2 => {
                let key = s.sort.strip_suffix("_desc").unwrap_or(&s.sort);
                let sorts = [("name", tx("이름")), ("size", tx("크기")), ("date", tx("수정한 날짜")), ("ext", tx("유형"))]
                    .map(|(value, label)| pick(label, key == value, format!("sort={value}")));
                vec![
                    card(&t, tx("표시할 항목"), vec![row(&t, tx("숨김 파일 보기"), "", switch(&t, "show_hidden", s.show_hidden, cx))]),
                    card(&t, tx("정렬"), vec![row(&t, tx("기본 정렬"), tx("열 머리글로 바꾼 정렬이 다음 실행의 기본이 됩니다"), choices(&t, sorts.to_vec(), cx))]),
                ]
            }
            3 => {
                let mut places: Vec<AnyElement> = vec![note(&t, tx("사용자 폴더는 항상 포함합니다. 더 넣을 드라이브를 켜세요."))];
                for drive in ('C'..='Z').map(|c| format!("{c}:\\")).filter(|d| std::path::Path::new(d).exists()) {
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
                let limits = [(600_000, "600,000"), (1_500_000, "1,500,000"), (3_000_000, "3,000,000")]
                    .map(|(value, label)| pick(label, s.index_limit == value, format!("limit={value}")));
                let mut index: Vec<AnyElement> = vec![row(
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
                let mut excluded: Vec<AnyElement> = Vec::new();
                for rule in &self.indexing.excluded {
                    excluded.push(row(&t, rule.clone(), "", button(&t, tx("빼기"), &format!("unexclude:{rule}"), cx)));
                }
                excluded.push(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(button(&t, tx("지금 폴더를 색인에서 제외"), "exclude_here", cx))
                        .child(button(&t, tx("폴더 고르기…"), "exclude_pick", cx))
                        .into_any_element(),
                );
                vec![card(&t, tx("검색할 곳"), places), card(&t, tx("색인"), index), card(&t, tx("검색에서 뺄 폴더"), excluded)]
            }
            4 => {
                let conflicts = [("keep", tx("둘 다 남기기")), ("replace", tx("새 것으로 바꾸기")), ("newer", tx("더 새 파일이면 바꾸기")), ("skip", tx("그대로 두기"))]
                    .map(|(value, label)| {
                        let selected = match value {
                            "keep" => !matches!(s.conflict.as_str(), "replace" | "newer" | "skip"),
                            other => s.conflict == other,
                        };
                        pick(label, selected, format!("conflict={value}"))
                    });
                let names = [("copy", tx("보고서 - 복사본.txt")), ("number", tx("보고서 (1).txt"))]
                    .map(|(value, label)| pick(label, (s.copy_name == "number") == (value == "number"), format!("copy_name={value}")));
                let chosen = match s.editor_path.as_str() {
                    "" => tx("내장 편집기").to_string(),
                    "notepad.exe" => tx("메모장").to_string(),
                    other => other.to_string(),
                };
                vec![card(
                    &t,
                    tx("복사 및 이동"),
                    vec![
                        row(&t, tx("이름이 겹칠 때"), tx("바꾸기 전에는 Windows가 한 번 더 확인합니다"), choices(&t, conflicts.to_vec(), cx)),
                        row(&t, tx("둘 다 남길 때 새 이름"), "", choices(&t, names.to_vec(), cx)),
                        row(&t, tx("삭제하면 휴지통에 보관"), tx("끄면 바로 영구 삭제하며 항상 먼저 묻습니다"), switch(&t, "trash", s.trash, cx)),
                        row(&t, tx("휴지통으로 보내기 전에 확인"), "", switch(&t, "confirm_trash", s.confirm_trash, cx)),
                    ],
                ), card(
                    &t,
                    tx("편집"),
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
                )]
            }
            5 => {
                let items: Vec<AnyElement> = self
                    .ordered_context_items()
                    .into_iter()
                    .map(|(label, id)| {
                        let shown = !s.context_hidden.iter().any(|h| h == id);
                        row(
                            &t,
                            tx(label),
                            "",
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(button(&t, "▲", &format!("ctx_up:{id}"), cx))
                                .child(button(&t, "▼", &format!("ctx_down:{id}"), cx))
                                .child(switch(&t, format!("ctx_hide:{id}"), shown, cx))
                                .into_any_element(),
                        )
                    })
                    .collect();
                vec![card(&t, tx("우클릭 메뉴"), items)]
            }
            _ => {
                let hover = t.hover_bg;
                let mut items: Vec<AnyElement> = vec![note(&t, tx("항목을 누른 뒤 새 단축키를 누르세요 (Esc 취소)"))];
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
                vec![card(&t, tx("바꿀 수 있는 단축키"), items)]
            }
        }
    }

    /// 우클릭 메뉴 항목을 저장한 순서대로.
    pub(crate) fn ordered_context_items(&self) -> Vec<(&'static str, &'static str)> {
        let mut items = theme::CONTEXT_ITEMS.to_vec();
        if !self.settings.context_order.is_empty() {
            items.sort_by_key(|(_, id)| self.settings.context_order.iter().position(|x| x == id).unwrap_or(usize::MAX));
        }
        items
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
                "theme" => {
                    self.settings.theme = value.into();
                    self.apply_theme();
                }
                "view" => self.settings.view = value.into(),
                "sort" => {
                    self.settings.sort = value.into();
                    for p in &mut self.panels {
                        p.sort.clear();
                    }
                    self.refresh_all();
                }
                "limit" => {
                    if let Ok(n) = value.parse() {
                        self.settings.index_limit = n;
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
                            Ok(keys) => self.hotkeys = Some(keys),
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
                }
                "ntfs_index" => {
                    self.settings.ntfs_index = !self.settings.ntfs_index;
                    self.apply_index_options();
                }
                "index_on" => {
                    self.settings.index_on = !self.settings.index_on;
                    self.apply_index_options();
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
                "tray" => self.settings.tray = !self.settings.tray,
                "autostart" => {
                    self.settings.autostart = !self.settings.autostart;
                    set_autostart(self.settings.autostart);
                }
                "reindex" => self.indexing.reindex(),
                "update_check" => self.settings.update_check = !self.settings.update_check,
                "update" => self.update_clicked(),
                "close_to_tray" => self.settings.close_to_tray = !self.settings.close_to_tray,
                "compare_preview" => self.settings.compare_preview = !self.settings.compare_preview,
            "confirm_trash" => self.settings.confirm_trash = !self.settings.confirm_trash,
            "col_date" => self.settings.col_date = !self.settings.col_date,
            "col_type" => self.settings.col_type = !self.settings.col_type,
            "col_size" => self.settings.col_size = !self.settings.col_size,
                _ => {
                    if let Some(drive) = id.strip_prefix("drive:") {
                        self.indexing.toggle_drive(PathBuf::from(drive));
                    } else if let Some(rule) = id.strip_prefix("unexclude:") {
                        self.indexing.toggle_excluded(rule.to_string());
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
