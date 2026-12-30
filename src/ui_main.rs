//! 앱 전체 화면 그리기 (Render for App). main.rs에서 분리했다.

use super::*;

impl App {
    /// 그림·PDF 미리보기 스크롤 칸. 내용은 왼쪽 위에 붙이고(확대해도 아래로
    /// 치우치지 않게), 휠로 굴리고 끌어서 옮길 수 있다.
    fn preview_scroller(&self, id: &'static str, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id)
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .justify_start()
            .overflow_x_scroll()
            .overflow_y_scroll()
            .track_scroll(&self.preview_scroll)
            .when(self.preview_zoom > 1.0, |d| d.cursor_grab())
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                this.preview_drag = Some((event.position, this.preview_scroll.offset()));
                cx.stop_propagation();
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((start, offset)) = this.preview_drag {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let max = this.preview_scroll.max_offset();
                        this.preview_scroll.set_offset(point(
                            px(preview::clamp_pan(f32::from(offset.x) + f32::from(event.position.x - start.x), f32::from(max.x))),
                            px(preview::clamp_pan(f32::from(offset.y) + f32::from(event.position.y - start.y), f32::from(max.y))),
                        ));
                        cx.notify();
                    } else {
                        this.preview_drag = None;
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| {
                this.preview_drag = None;
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| {
                this.preview_drag = None;
            }))
            .child(body)
            .into_any_element()
    }

    /// 메뉴 항목 한 줄: 체크 자리(✓ 고정 폭) · 이름 · 현재 단축키.
    /// 토글·현재 값은 체크와 굵은 글씨로, 못 하는 동작은 흐리게 보이고
    /// 사유를 도움말로 단다. 돌려주는 bool은 눌러도 되는지다.
    fn menu_item(&self, t: &Theme, elem_id: impl Into<ElementId>, label: &str, id: &str) -> (Stateful<Div>, bool) {
        let checked = self.menu_checked(id);
        let reason = self.command_reason(id);
        let enabled = reason.is_none();
        let shortcut = self.menu_shortcut(id);
        let hover = t.hover_bg;
        let mut row = div()
            .id(elem_id)
            .px_2()
            .py(px(3.))
            .rounded(px(6.))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .text_color(if enabled { t.text } else { t.disabled })
            .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .text_center()
                    .text_color(t.accent)
                    .font_weight(FontWeight::BOLD)
                    .child(if checked == Some(true) { "✓" } else { "" }),
            )
            .child(
                div()
                    .flex_1()
                    .when(checked == Some(true), |d| d.font_weight(FontWeight::BOLD))
                    .child(self.menu_label(label, id)),
            )
            .when(!shortcut.is_empty(), |d| {
                d.child(div().flex_none().pl_3().text_size(px(12.)).text_color(if enabled { t.muted } else { t.disabled }).child(shortcut))
            });
        if let Some(reason) = reason {
            row = ui_panel::with_tip(row, t, tx(reason).into());
        }
        (row, enabled)
    }

    /// 하위 메뉴 부모 줄. 체크 자리는 항목 줄과 같은 폭으로 맞춘다.
    fn menu_parent(&self, t: &Theme, elem_id: impl Into<ElementId>, label: &str, id: &str, open: bool) -> Stateful<Div> {
        let checked = match id {
            "submenu_preview" => self.menu_checked("toggle_preview"),
            _ => self.menu_checked(id),
        };
        let hover = t.hover_bg;
        div()
            .id(elem_id)
            .relative()
            .px_2()
            .py(px(3.))
            .rounded(px(6.))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .when(open, |d| d.bg(t.hover_bg))
            .hover(move |s| s.bg(hover))
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .text_center()
                    .text_color(t.accent)
                    .font_weight(FontWeight::BOLD)
                    .child(if checked == Some(true) { "✓" } else { "" }),
            )
            .child(div().flex_1().child(self.menu_label(label, id)))
            .child(div().font_family(winicons::FONT).text_color(t.muted).child("\u{E76C}"))
    }

    /// 메뉴 줄 왼쪽의 작은 로고. 기존 앱 아이콘(빨간 별)을 그대로 쓰고, 끌면 창이 움직인다.
    fn app_logo(&self, _t: &Theme) -> AnyElement {
        static LOGO: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
        let logo = LOGO
            .get_or_init(|| {
                std::sync::Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    include_bytes!("../assets/icon-256.png").to_vec(),
                ))
            })
            .clone();
        div()
            .id("app-logo")
            .w(px(34.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .window_control_area(WindowControlArea::Drag)
            .child(img(logo).w(px(22.)).h(px(22.)).rounded(px(6.)))
            .into_any_element()
    }

    /// 메뉴 줄 오른쪽 창 단추. Windows에서는 히트 테스트 영역으로 지정해
    /// 스냅 레이아웃 같은 시스템 동작이 그대로 먹고, 다른 OS에서는 클릭으로 처리한다.
    fn window_button(
        &self,
        t: &Theme,
        cx: &mut Context<Self>,
        id: &'static str,
        area: WindowControlArea,
        glyph: &'static str,
        label: &'static str,
        close: bool,
    ) -> AnyElement {
        let hover = if close { rgb(0xc42b1c) } else { t.hover_bg };
        let button = div()
            .id(id)
            .w(px(46.))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .window_control_area(area)
            .hover(move |style| { let style = style.bg(hover); if close { style.text_color(rgb(0xffffff)) } else { style } })
            .child(div().font_family(winicons::FONT).text_size(px(10.)).child(glyph));
        let button = ui_panel::with_tip(button, t, tx(label).into());
        button
            .when(!cfg!(windows), |d| {
                d.on_click(cx.listener(move |_, _, window, _| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    WindowControlArea::Close => window.remove_window(),
                    WindowControlArea::Drag => {}
                }))
            })
            .into_any_element()
    }

    /// 첫 실행 안내. 패널·검색·미리보기·우클릭 메뉴 편집을 한 화면에 보여 준다.
    fn welcome_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.show_welcome {
            return None;
        }
        let card = |glyph: &'static str, title: &'static str, desc: &'static str| {
            div()
                .w(px(320.))
                .p_3()
                .rounded(px(10.))
                .bg(t.button_bg)
                .border_1()
                .border_color(t.border)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().font_family(winicons::FONT).text_size(px(18.)).text_color(t.accent).child(glyph))
                        .child(div().font_weight(FontWeight::BOLD).child(tx(title))),
                )
                .child(div().text_color(t.muted).child(tx(desc)))
        };
        let checked = self.welcome_dont_show;
        Some(
            modal_backdrop()
                .bg(Rgba { a: 0.45, ..rgb(0x000000) })
                .child(
                    div()
                        .w(px(700.))
                        .max_w(px(700.))
                        .p_4()
                        .rounded(px(14.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.border)
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .w(px(40.))
                                        .h(px(40.))
                                        .rounded(px(10.))
                                        .bg(t.accent)
                                        .text_color(rgb(0xffffff))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(22.))
                                        .child("R"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(tx("R.S AllDir에 오신 것을 환영합니다")))
                                        .child(div().text_color(t.muted).child(tx("탐색기, 이미지 뷰어, 검색 프로그램, PDF 뷰어. 이제 따로 쓰지 마세요. R.S AllDir 하나로 끝."))),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(card("\u{E7C4}", "패널", "최대 4개 패널과 탭으로 폴더를 나란히 놓고 복사·이동하세요. 경계를 끌면 크기가 바뀝니다."))
                                .child(card(winicons::SEARCH, "찾기", "이 폴더 찾기와 전체 검색으로 이름은 물론 문서 내용까지 찾을 수 있습니다."))
                                .child(card(winicons::PICTURES, "미리보기", "그림·PDF·문서를 열지 않고 옆에서 바로 봅니다. Ctrl+ + / - 로 확대·축소하세요."))
                                .child(card("\u{E700}", "우클릭 메뉴 편집", "설정 → 바로 가기 메뉴에서 항목을 끌어 넣고 빼며 내 메뉴를 만들 수 있습니다.")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .id("welcome-dont-show")
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.welcome_dont_show = !this.welcome_dont_show;
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .w(px(18.))
                                                .h(px(18.))
                                                .rounded(px(4.))
                                                .border_1()
                                                .border_color(if checked { t.accent } else { t.border })
                                                .when(checked, |d| d.bg(t.accent).text_color(rgb(0xffffff)))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(if checked { "✓" } else { "" }),
                                        )
                                        .child(tx("다시 보지 않기")),
                                )
                                .child(
                                    div()
                                        .id("welcome-start")
                                        .px_4()
                                        .py_2()
                                        .rounded(px(8.))
                                        .bg(t.selected_bg)
                                        .text_color(t.selected_text)
                                        .font_weight(FontWeight::BOLD)
                                        .cursor_pointer()
                                        .hover(|style| style.opacity(0.85))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_welcome = false;
                                            if this.welcome_dont_show {
                                                this.settings.welcome_seen = true;
                                                this.save_settings();
                                            }
                                            cx.notify();
                                        }))
                                        .child(tx("시작하기")),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// 검색 줄 명령 단추: 아이콘 + 짧은 이름. 선택 상태에 따라 켜지고 꺼지며,
    /// 도움말에 단축키나 못 하는 사유를 보여 준다.
    fn command_button(&self, t: &Theme, cx: &mut Context<Self>, elem_id: &'static str, id: &'static str, glyph: &'static str, label: &'static str) -> AnyElement {
        let reason = self.command_reason(id);
        let enabled = reason.is_none();
        let shortcut = self.menu_shortcut(id);
        let tip: SharedString = match reason {
            Some(reason) => format!("{} · {}", tx(label), tx(reason)).into(),
            None if shortcut.is_empty() => tx(label).into(),
            None => format!("{} ({shortcut})", tx(label)).into(),
        };
        let hover = t.hover_bg;
        let color = if enabled { t.text } else { t.disabled };
        let button = div()
            .id(elem_id)
            .min_h(px(ui_panel::button_height()))
            .px_3()
            .py(px(4.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.))
            .flex_none()
            .whitespace_nowrap()
            .line_height(px(ui_panel::button_line_height()))
            .rounded(px(6.))
            .bg(t.button_bg)
            .border_1()
            .border_color(t.border)
            .text_color(color)
            .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
            .child(ui_panel::glyph(glyph, color))
            .child(ui_panel::button_label(tx(label), false));
        let button = ui_panel::with_tip(button, t, tip);
        button
            .when(enabled, |d| d.on_click(cx.listener(move |this, _, _, cx| this.action(id, cx))))
            .into_any_element()
    }
}

impl App {
    fn basket_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.basket_open && self.basket_missing.is_none() {
            return None;
        }
        let small_button = |id: String, label: String, action: String, cx: &mut Context<Self>| {
            div()
                .id(id)
                .min_h(px(ui_panel::button_height()))
                .px_3()
                .py(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .whitespace_nowrap()
                .line_height(px(ui_panel::button_line_height()))
                .rounded(px(7.))
                .border_1()
                .border_color(t.border)
                .bg(t.panel_bg)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.action(&action, cx);
                    cx.notify();
                }))
                .child(label)
                .into_any_element()
        };
        if let Some((_, missing)) = &self.basket_missing {
            let rows: Vec<AnyElement> = missing
                .iter()
                .take(12)
                .map(|item| div().overflow_hidden().text_ellipsis().whitespace_nowrap().child(item.path.to_string_lossy().into_owned()).into_any_element())
                .collect();
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::rgba(0x00000066))
                    .child(
                        div()
                            .w(px(560.))
                            .max_w(relative(0.92))
                            .p_4()
                            .rounded(px(12.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.panel_bg)
                            .text_color(t.text)
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().font_weight(FontWeight::BOLD).child(tf!("사라진 파일이 {}개 있습니다", missing.len())))
                            .child(div().text_color(t.muted).child(tx("이 파일들을 빼고 계속할까요?")))
                            .children(rows)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .justify_end()
                                    .gap_2()
                                    .child(small_button("basket-missing-exclude".into(), tx("빼고 계속").into(), "basket_missing_exclude".into(), cx))
                                    .child(small_button("basket-missing-cancel".into(), tx("취소").into(), "basket_missing_cancel".into(), cx)),
                            ),
                    )
                    .into_any_element(),
            );
        }
        let total = basket::total_size(&self.settings.basket);
        let rows: Vec<AnyElement> = self
            .settings
            .basket
            .iter()
            .enumerate()
            .take(14)
            .map(|(i, item)| {
                let name = item.path.file_name().map_or_else(|| item.path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(t.hover_bg))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().text_ellipsis().whitespace_nowrap().child(name))
                    .child(div().text_color(t.muted).child(if item.is_dir { tx("폴더").to_string() } else { fmt_size(item.size) }))
                    .child(small_button(format!("basket-reveal-{i}"), tx("위치").into(), format!("basket_reveal:{i}"), cx))
                    .child(small_button(format!("basket-remove-{i}"), tx("빼기").into(), format!("basket_remove:{i}"), cx))
                    .into_any_element()
            })
            .collect();
        let empty = self.settings.basket.is_empty();
        Some(
            div()
                .absolute()
                .right(px(12.))
                .bottom(px(34.))
                .w(px(520.))
                .max_w(relative(0.94))
                .p_3()
                .rounded(px(12.))
                .border_1()
                .border_color(t.border)
                .bg(t.panel_bg)
                .text_color(t.text)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().font_weight(FontWeight::BOLD).child(tf!("담기 바구니 {}개 · {}", self.settings.basket.len(), fmt_size(total))))
                        .child(small_button("basket-clear".into(), tx("비우기").into(), "basket_clear".into(), cx))
                        .child(small_button("basket-close".into(), tx("닫기").into(), "basket_close".into(), cx)),
                )
                .when(empty, |d| d.child(div().text_color(t.muted).child(tx("파일을 고르고 Ctrl+B를 누르면 여기에 담깁니다"))))
                .children(rows)
                .when(self.settings.basket.len() > 14, |d| {
                    d.child(div().text_color(t.muted).child(tf!("… 외 {}개", self.settings.basket.len() - 14)))
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(small_button("basket-copy-other".into(), tx("반대 패널로 복사").into(), "basket_copy_other".into(), cx))
                        .child(small_button("basket-move-other".into(), tx("반대 패널로 이동").into(), "basket_move_other".into(), cx))
                        .child(small_button("basket-copy-here".into(), tx("현재 폴더로 복사").into(), "basket_copy_here".into(), cx))
                        .child(small_button("basket-move-here".into(), tx("현재 폴더로 이동").into(), "basket_move_here".into(), cx))
                        .child(small_button("basket-archive".into(), tx("압축").into(), "basket_archive".into(), cx))
                        .child(small_button("basket-trash".into(), tx("휴지통").into(), "basket_trash".into(), cx)),
                )
                .into_any_element(),
        )
    }


    fn tag_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.tag_open || self.input_mode != InputMode::TagEdit {
            return None;
        }
        let small_button = |id: String, label: String, action: String, cx: &mut Context<Self>| {
            div()
                .id(id)
                .min_h(px(ui_panel::button_height()))
                .px_3()
                .py(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .whitespace_nowrap()
                .line_height(px(ui_panel::button_line_height()))
                .rounded(px(7.))
                .border_1()
                .border_color(t.border)
                .bg(t.panel_bg)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.action(&action, cx);
                    cx.notify();
                }))
                .child(label)
                .into_any_element()
        };
        let labels: Vec<AnyElement> = classify::LABEL_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let chosen = self.tag_label == i as u8;
                div()
                    .id(("tag-label", i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.))
                    .px_2()
                    .py(px(3.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if chosen { t.accent } else { t.border })
                    .when(chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.action(&format!("tag_label:{i}"), cx);
                        cx.notify();
                    }))
                    .when(i != 0, |d| {
                        d.child(div().w(px(10.)).h(px(10.)).rounded(px(5.)).bg(rgb(classify::LABEL_COLORS[i])))
                    })
                    .child(tx(name).to_string())
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x00000066))
                .child(
                    div()
                        .w(px(560.))
                        .max_w(relative(0.94))
                        .p_4()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.panel_bg)
                        .text_color(t.text)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().font_weight(FontWeight::BOLD).child(tx("라벨·태그")))
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("{}개 항목에 적용합니다", self.input_targets.len())))
                        .child(div().flex().flex_row().flex_wrap().gap_2().children(labels))
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("태그는 쉼표로 나눠 입력하세요. 예: 작업, 중요")))
                        .child(
                            div()
                                .px_3()
                                .py_2()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(t.accent)
                                .bg(t.input_bg)
                                .child(if self.input.text.is_empty() {
                                    div().text_color(t.muted).child(tx("태그 입력")).into_any_element()
                                } else {
                                    input_line(&self.input, t)
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(t.muted)
                                .child(tx("라벨·태그는 파일 안에 넣지 않고 이 PC의 앱 설정에 경로 기준으로 저장합니다. 이 앱 안에서 이름 변경·이동하면 따라가지만, 복사본, 앱 밖에서 옮기거나 이름 바꾼 파일, 다른 PC에서는 따라가지 않습니다. 기록은 조용히 지우지 않으므로 원래 경로에 파일이 다시 생기면 다시 보입니다")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap_2()
                                .child(small_button("tag-clear".into(), tx("지우기").into(), "tag_clear".into(), cx))
                                .child(small_button("tag-close".into(), tx("취소").into(), "tag_close".into(), cx))
                                .child(small_button("tag-save".into(), tx("저장 (Enter)").into(), "tag_save".into(), cx)),
                        ),
                )
                .into_any_element(),
        )
    }

    fn jobs_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.jobs_open {
            return None;
        }
        let small_button = |id: String, label: String, action: String, cx: &mut Context<Self>| {
            div()
                .id(id)
                .min_h(px(ui_panel::button_height()))
                .px_3()
                .py(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .whitespace_nowrap()
                .line_height(px(ui_panel::button_line_height()))
                .rounded(px(7.))
                .border_1()
                .border_color(t.border)
                .bg(t.panel_bg)
                .cursor_pointer()
                .hover(|s| s.bg(t.hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.action(&action, cx);
                    cx.notify();
                }))
                .child(label)
                .into_any_element()
        };
        let queued_ids: std::collections::HashSet<u64> = self.job_queue.iter().map(|j| j.id).collect();
        let rows: Vec<AnyElement> = self
            .job_history
            .iter()
            .rev()
            .take(40)
            .map(|h| {
                let color = match h.state {
                    jobs::JobState::Success => t.success,
                    jobs::JobState::Failed => t.danger,
                    jobs::JobState::Waiting | jobs::JobState::Partial => t.accent,
                    _ => t.muted,
                };
                let name = h.path.file_name().map_or_else(|| h.path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
                let detail = if h.detail.is_empty() {
                    if name.is_empty() { tf!("{}개", h.count) } else { tf!("{}개 · {}", h.count, name) }
                } else {
                    h.detail.clone()
                };
                let can_retry = matches!(h.state, jobs::JobState::Failed | jobs::JobState::Cancelled | jobs::JobState::Partial) && h.retry.is_some();
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(5.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(t.border)
                    .child(div().w(px(72.)).flex_none().font_weight(FontWeight::SEMIBOLD).text_color(color).child(tx(h.state.label())))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().overflow_hidden().text_ellipsis().whitespace_nowrap().child(h.label.clone()))
                            .child(div().text_size(px(12.)).text_color(t.muted).overflow_hidden().text_ellipsis().whitespace_nowrap().child(detail)),
                    )
                    .when(queued_ids.contains(&h.id), |d| {
                        d.child(small_button(format!("job-cancel-{}", h.id), tx("대기 취소").into(), format!("job_cancel_queued:{}", h.id), cx))
                    })
                    .child(small_button(format!("job-detail-{}", h.id), tx("상세 보기").into(), format!("job_detail:{}", h.id), cx))
                    .when(can_retry, |d| {
                        d.child(small_button(format!("job-retry-{}", h.id), tx("다시 시도").into(), format!("job_retry:{}", h.id), cx))
                    })
                    .when(!can_retry && matches!(h.state, jobs::JobState::Failed | jobs::JobState::Cancelled | jobs::JobState::Partial) && h.retry_reason.is_some(), |d| {
                        d.child(div().w(px(150.)).flex_none().text_size(px(11.5)).text_color(t.muted).child(tx(h.retry_reason.unwrap())))
                    })
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .absolute()
                .right(px(12.))
                .bottom(px(34.))
                .w(px(640.))
                .max_w(relative(0.94))
                .h(px(520.))
                .max_h(relative(0.86))
                .p_3()
                .rounded(px(12.))
                .border_1()
                .border_color(t.border)
                .bg(t.panel_bg)
                .text_color(t.text)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().font_weight(FontWeight::BOLD).child(tx("작업 기록·대기열")))
                        .child(div().text_color(t.muted).child(tf!("대기 {}개", self.job_queue.len())))
                        .child(small_button("jobs-close".into(), tx("닫기").into(), "jobs_close".into(), cx)),
                )
                .child(div().text_size(px(12.)).text_color(t.muted).child(tx("최근 100개만 메모리에 보관합니다. 파일로 남기지 않습니다")))
                .when(self.job_history.is_empty(), |d| d.child(div().text_color(t.muted).child(tx("아직 작업 기록이 없습니다"))))
                .when_some(self.job_retry_confirm.and_then(|id| self.job_history.iter().find(|h| h.id == id)), |d, h| {
                    d.child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(t.danger)
                            .bg(t.header_bg)
                            .child(div().font_weight(FontWeight::BOLD).text_color(t.danger).child(tx("이 작업을 다시 시도할까요?")))
                            .child(div().text_size(px(12.5)).child(format!("{} · {}개 · {}", h.label, h.count, h.path.display())))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("파일 상태가 바뀌었을 수 있습니다. 같은 이름 결정은 다시 묻고, 휴지통 이동은 다시 많은 파일을 보낼 수 있습니다")))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .justify_end()
                                    .gap_2()
                                    .child(small_button("job-retry-cancel".into(), tx("취소").into(), "job_retry_cancel".into(), cx))
                                    .child(small_button("job-retry-confirm".into(), tx("다시 시도 확인").into(), "job_retry_confirm".into(), cx)),
                            ),
                    )
                })
                .when_some(self.job_detail_id.and_then(|id| self.job_history.iter().find(|h| h.id == id)), |d, h| {
                    let failures: Vec<AnyElement> = if h.failures.is_empty() {
                        vec![div().text_color(t.muted).child(tx("실패한 파일 목록이 없습니다")).into_any_element()]
                    } else {
                        h.failures.iter().map(|f| div().text_size(px(12.)).child(f.clone()).into_any_element()).collect()
                    };
                    d.child(
                        div()
                            .flex_none()
                            .h(px(190.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_3()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.header_bg)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(div().flex_1().font_weight(FontWeight::BOLD).child(tx("작업 상세")))
                                    .child(small_button(format!("job-copy-{}", h.id), tx("오류 전체 복사").into(), format!("job_copy_detail:{}", h.id), cx)),
                            )
                            .child(div().text_size(px(12.5)).child(format!("{} · {}", h.label, h.path.display())))
                            .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(tf!("성공 {}개 · 실패 {}개 · 취소 {}개", h.succeeded, h.failed, h.cancelled)))
                            .child(div().text_size(px(12.5)).child(h.detail.clone()))
                            .child(
                                div()
                                    .id("job-detail-failures")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(failures),
                            ),
                    )
                })
                .child(
                    div()
                        .id("jobs-list")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .track_scroll(&self.jobs_scroll)
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    fn cleanup_confirm_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirm = self.cleanup_confirm.as_ref()?;
        let count = confirm.count();
        let size = confirm.size();
        let needs_input = confirm.needs_count_input();
        let typed_ok = !needs_input || self.input.text.trim().parse::<usize>().ok() == Some(count);
        let samples: Vec<AnyElement> = confirm.files.iter().take(8).map(|f| {
            div().text_size(px(12.5)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(f.path.display().to_string()).into_any_element()
        }).collect();
        let focus = self.dialog_focus;
        let button = |id: &'static str, label: String, danger: bool, enabled: bool, index: usize, cx: &mut Context<Self>| {
            let chosen = focus == index;
            div()
                .id(id)
                .min_h(px(ui_panel::button_height() + 6.))
                .px_4()
                .py(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .whitespace_nowrap()
                .line_height(px(ui_panel::button_line_height()))
                .rounded(px(9.))
                .border_2()
                .border_color(if chosen { t.accent } else { t.border })
                .when(danger && enabled, |d| d.bg(t.danger).text_color(rgb(0xffffff)).font_weight(FontWeight::BOLD))
                .when(!danger, |d| d.bg(t.input_bg))
                .when(chosen && !danger, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                .when(!enabled, |d| d.text_color(t.disabled).cursor_default())
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(t.hover_bg)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.action(id, cx);
                    }
                    cx.notify();
                }))
                .child(ui_panel::button_label(label, chosen))
                .into_any_element()
        };
        Some(
            modal_backdrop()
                .child(
                    div()
                        .w(px(620.))
                        .max_w(relative(0.94))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.danger)
                        .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).text_color(t.danger).child(confirm.title.clone()))
                        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child(tf!("{}개 · {}를 휴지통으로 보냅니다", count, fmt_size(size))))
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(confirm.scope.clone()))
                        .when_some(confirm.notice.clone(), |d, notice| {
                            d.child(div().p_2().rounded(px(8.)).border_1().border_color(t.danger).bg(t.header_bg).font_weight(FontWeight::BOLD).child(notice))
                        })
                        .when(!confirm.verify_pairs.is_empty() && !confirm.verified, |d| {
                            d.child(div().text_size(px(12.5)).child(tx("보내기 전에 선택 파일과 남길 파일을 새로 확인해 내용이 정말 같은지 봅니다. 다르면 그 파일은 제외하고 알려 드립니다")))
                        })
                        .child(div().text_size(px(12.5)).child(tx("영구 삭제는 하지 않습니다. 휴지통에서 되돌릴 수 있습니다. Windows 확인창은 다시 뜨지 않지만, 휴지통에 넣을 수 없는 파일이 있으면 Windows가 영구 삭제 여부를 물을 수 있습니다")))
                        .when(needs_input, |d| {
                            d.child(div().p_2().rounded(px(8.)).border_1().border_color(t.danger).bg(t.header_bg).font_weight(FontWeight::BOLD).text_color(t.danger)
                                .child(tf!("100개 이상입니다. 안전 확인으로 보낼 개수 {}를 입력하세요", count)))
                            .child(div().px_2().py_1().rounded(px(6.)).bg(t.input_bg).border_1().border_color(t.accent).child(input_line(&self.input, t)))
                        })
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(tx("대표 경로")))
                        .children(samples)
                        .when(count > 8, |d| d.child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("… 외 {}개", count - 8))))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap_2()
                                .pt_2()
                                .child(button("cleanup_trash_cancel", tx("취소 (Esc)").into(), false, true, 0, cx))
                                .child(button("cleanup_trash_confirm", tf!("{}개 휴지통으로 보내기 (Enter)", count), true, typed_ok, 1, cx)),
                        )
                        .child(div().text_size(px(12.)).text_color(t.muted).child(tx("방향키·Tab으로 선택 박스를 옮기고 Enter로 실행, Esc로 취소합니다"))),
                )
                .into_any_element(),
        )
    }

    fn cleanup_verify_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let progress = self.cleanup_verify_progress.as_ref()?;
        let snap = progress.snapshot();
        Some(
            modal_backdrop()
                .child(
                    div()
                        .w(px(560.))
                        .max_w(relative(0.94))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.accent)
                        .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("보내기 전에 같은 파일인지 다시 확인 중…")))
                        .child(div().text_color(t.muted).child(tf!(
                            "{} / {}개 · {}% · 캐시를 쓰지 않고 새로 읽어 확인합니다",
                            snap.done,
                            snap.total,
                            snap.percent
                        )))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .child(
                                    ui_panel::small_button(t, "cleanup_verify_cancel")
                                        .child(tx("작업 취소"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.action("cleanup_verify_cancel", cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn manual_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.manual_open {
            return None;
        }
        let sections = manual::sections(lang::current());
        let found = manual::search(&sections, &self.input.text);
        let current = self.manual_section.min(sections.len().saturating_sub(1));
        let toc: Vec<AnyElement> = found
            .iter()
            .map(|&i| {
                let chosen = i == current;
                div()
                    .id(("manual-toc", i))
                    .px_2()
                    .py(px(5.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .hover(|s| s.bg(t.hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.action(&format!("manual_section:{i}"), cx);
                        cx.notify();
                    }))
                    .child(sections[i].title.clone())
                    .into_any_element()
            })
            .collect();
        let mut body: Vec<AnyElement> = Vec::new();
        if let Some(section) = sections.get(current) {
            body.push(div().text_size(px(17.)).font_weight(FontWeight::BOLD).child(section.title.clone()).into_any_element());
            for line in &section.lines {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(start) = trimmed.find("](images/") {
                    let rest = &trimmed[start + 2..];
                    if let Some(end) = rest.find(')') {
                        let name = &rest["images/".len()..end];
                        if let Some(bytes) = manual::image_bytes(name) {
                            static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<Image>>>> =
                                std::sync::OnceLock::new();
                            let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
                            let image = cache
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .entry(name.to_string())
                                .or_insert_with(|| std::sync::Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec())))
                                .clone();
                            body.push(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(img(image).w(px(520.)).max_w(relative(0.96)).rounded(px(8.)).border_1().border_color(t.border))
                                    .child(div().text_size(px(12.)).text_color(t.muted).child(tx("목업 이미지 (실제 캡처 아님)")))
                                    .into_any_element(),
                            );
                            continue;
                        }
                    }
                }
                if trimmed == "목업 이미지 (실제 캡처 아님)" || trimmed == "Mockup image (not a real screenshot)" {
                    continue;
                }
                let text = trimmed.strip_prefix("- ").unwrap_or(trimmed).to_string();
                body.push(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .when(trimmed.starts_with("- "), |d| d.child(div().text_color(t.accent).child("•")))
                        .child(div().flex_1().min_w(px(0.)).child(text))
                        .into_any_element(),
                );
            }
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x00000066))
                .child(
                    div()
                        .w(px(920.))
                        .max_w(relative(0.96))
                        .h(px(640.))
                        .max_h(relative(0.92))
                        .p_4()
                        .rounded(px(14.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.panel_bg)
                        .text_color(t.text)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().font_weight(FontWeight::BOLD).child(tf!("사용설명서 · 버전 {}", manual::version())))
                                .child(
                                    div()
                                        .id("manual-close")
                                        .px_2()
                                        .py(px(3.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(t.border)
                                        .bg(t.panel_bg)
                                        .cursor_pointer()
                                        .hover(|s| s.bg(t.hover_bg))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.action("manual_close", cx);
                                            cx.notify();
                                        }))
                                        .child(tx("닫기")),
                                ),
                        )
                        .child(
                            div()
                                .px_3()
                                .py(px(8.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(t.accent)
                                .bg(t.input_bg)
                                .child(if self.input.text.is_empty() {
                                    div().text_color(t.muted).child(tx("기능 이름으로 설명서 찾기")).into_any_element()
                                } else {
                                    input_line(&self.input, t)
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_h(px(0.))
                                .flex()
                                .flex_row()
                                .gap_3()
                                .child(
                                    div()
                                        .id("manual-toc")
                                        .w(px(230.))
                                        .flex_shrink_0()
                                        .min_h(px(0.))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.manual_toc_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .when(found.is_empty(), |d| {
                                            d.child(div().text_color(t.muted).child(tx("찾은 장이 없습니다. 다른 낱말로 찾아보세요")))
                                        })
                                        .children(toc),
                                )
                                .child(
                                    div()
                                        .id("manual-body")
                                        .flex_1()
                                        .min_w(px(0.))
                                        .min_h(px(0.))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.manual_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .pr_2()
                                        .children(body),
                                ),
                        )
                        .child(div().text_size(px(12.)).text_color(t.muted).child(tx("설명서는 앱과 함께 업데이트됩니다 · Esc 닫기"))),
                )
                .into_any_element(),
        )
    }

    fn palette_overlay(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.input_mode != InputMode::CommandPalette {
            return None;
        }
        let commands = self.palette_commands();
        let selected = self.palette_sel.min(commands.len().saturating_sub(1));
        let start = selected.saturating_sub(6).min(commands.len().saturating_sub(12));
        let rows: Vec<AnyElement> = commands
            .iter()
            .enumerate()
            .skip(start)
            .take(12)
            .map(|(i, command)| {
                let id = command.id.clone();
                div()
                    .id(("palette-row", i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py(px(6.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(i == selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .hover(|s| s.bg(t.hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.palette_sel = i;
                        this.run_palette_selection(cx);
                        let _ = &id;
                        cx.notify();
                    }))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().text_ellipsis().whitespace_nowrap().child(command.label.clone()))
                    .child(div().text_size(px(12.)).text_color(if i == selected { t.selected_text } else { t.muted }).child(command.category.clone()))
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .bg(gpui::rgba(0x00000055))
                .child(
                    div()
                        .mt(px(72.))
                        .w(px(620.))
                        .max_w(relative(0.94))
                        .h(px(470.))
                        .p_3()
                        .rounded(px(14.))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.panel_bg)
                        .text_color(t.text)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().font_weight(FontWeight::BOLD).child(tx("명령 팔레트")))
                        .child(
                            div()
                                .px_3()
                                .py(px(8.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(t.accent)
                                .child(if self.input.text.is_empty() {
                                    div().text_color(t.muted).child(tx("기능 이름, 영어 이름, 초성으로 찾기")).into_any_element()
                                } else {
                                    input_line(&self.input, t)
                                }),
                        )
                        .when(commands.is_empty(), |d| d.child(div().text_color(t.muted).child(tx("찾은 명령이 없습니다"))))
                        .children(rows)
                        .child(div().text_size(px(12.)).text_color(t.muted).child(tx("↑↓ 고르기 · Enter 실행 · Esc 닫기"))),
                )
                .into_any_element(),
        )
    }

}

impl Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 보지 않게 된 그림은 자산 캐시에서 뺀다 (원본·축소본 누적 방지).
        for path in std::mem::take(&mut self.retired_images) {
            release_image(cx, &path);
        }
        self.prepare_shell_menu();
        let t = self.theme.clone();

        let mut dropdown: Option<AnyElement> = self.open_menu.map(|mi| {
            let items: Vec<AnyElement> = theme::MENUS[mi]
                .items
                .iter()
                .enumerate()
                .map(|(ii, (label, id))| {
                    let id = *id;
                    if id.is_empty() {
                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                    }
                    if let Some(sub) = theme::submenu(id) {
                        let open = self.open_submenu == Some(id);
                        let flyout: Option<AnyElement> = open.then(|| {
                            let items: Vec<AnyElement> = sub
                                .iter()
                                .enumerate()
                                .filter(|(_, (_, id))| !self.menu_hidden(id))
                                .map(|(si, (label, id))| {
                                    let id = *id;
                                    if id.is_empty() {
                                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                                    }
                                    let (row, enabled) = self.menu_item(&t, ("submenuitem", mi * 1000 + ii * 100 + si), label, id);
                                    row.when(enabled, |d| {
                                        // 하위 메뉴는 본 메뉴 바깥에 떠 있어, 누르는 순간 본 메뉴의
                                        // 바깥 누름 처리가 메뉴를 닫는다. 떼는 순간(click)까지 기다리면
                                        // 항목이 사라져 동작이 실행되지 않으므로 누를 때 바로 실행한다.
                                        d.on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                this.action_with_shift(id, event.modifiers.shift, cx);
                                            }),
                                        )
                                    })
                                    .into_any_element()
                                })
                                .collect();
                            div()
                                .absolute()
                                .top(px(-5.))
                                .left(px(240.))
                                .min_w(px(248.))
                                .whitespace_nowrap()
                                .rounded(px(10.))
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .p_1()
                                .bg(t.menu_bg)
                                .border_1()
                                .border_color(t.border)
                                .occlude()
                                .children(items)
                                .into_any_element()
                        });
                        return self
                            .menu_parent(&t, ("menuitem", mi * 100 + ii), label, id, open)
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered && this.open_submenu != Some(id) {
                                    this.open_submenu = Some(id);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_submenu = if this.open_submenu == Some(id) { None } else { Some(id) };
                                cx.notify();
                            }))
                            .children(flyout.map(|f| deferred(f).with_priority(2)))
                            .into_any_element();
                    }
                    let (row, enabled) = self.menu_item(&t, ("menuitem", mi * 100 + ii), label, id);
                    row.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if *hovered && this.open_submenu.is_some() {
                            this.open_submenu = None;
                            cx.notify();
                        }
                    }))
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| this.action_with_shift(id, event.modifiers().shift, cx)))
                    })
                    .into_any_element()
                })
                .collect();
            div()
                .absolute()
                .top(px(MENU_H - 4.))
                .left(px(0.))
                .min_w(px(248.))
                .whitespace_nowrap()
                .rounded(px(10.))
                .shadow_lg()
                .flex()
                .flex_col()
                .py_1()
                .bg(t.menu_bg)
                .border_1()
                .border_color(t.border)
                .occlude()
                // 메뉴 밖을 누르면 닫는다. 맨 위 메뉴 줄은 제목을 누르는 쪽이 여닫는다.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.menu_closed = this.open_menu.map(|m| (m, std::time::Instant::now()));
                    this.open_menu = None;
                    cx.notify();
                }))
                .children(items)
                .into_any_element()
        });
        let mut menu_bar: Vec<AnyElement> = Vec::new();
        for (mi, menu) in theme::MENUS.iter().enumerate() {
            menu_bar.push(
                div()
                    .id(("menu", mi))
                    .px_3()
                    .py_1()
                    .cursor_pointer()
                    .when(self.open_menu == Some(mi), |d| d.bg(t.selected_bg))
                    .hover(|s| s.bg(t.hover_bg))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        // 열려 있던 같은 제목을 누르면 닫기만 한다(바깥 누름 처리가 먼저 닫아 둔다).
                        let just_closed = this.menu_closed.take().is_some_and(|(m, at)| m == mi && at.elapsed().as_millis() < 300);
                        this.open_menu = if just_closed || this.open_menu == Some(mi) { None } else { Some(mi) };
                        this.open_submenu = None;
                        cx.notify();
                    }))
                    // 하나라도 열려 있으면 다른 제목 위로 마우스를 옮기는 것만으로 그 메뉴가 열린다.
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered && this.open_menu.is_some() && this.open_menu != Some(mi) {
                            this.open_menu = Some(mi);
                            this.open_submenu = None;
                            cx.notify();
                        }
                    }))
                    .relative()
                    .when(self.open_menu == Some(mi), |d| match dropdown.take() {
                        Some(menu) => d.child(deferred(menu).with_priority(1)),
                        None => d,
                    })
                    .child(match menu.title {
                        "파일" => lang::t("menu.file"),
                        "편집" => lang::t("menu.edit"),
                        "보기" => lang::t("menu.view"),
                        "이동" => lang::t("menu.go"),
                        "탭" => lang::t("menu.tabs"),
                        "도구" => lang::t("menu.tools"),
                        "설정" => lang::t("menu.settings"),
                        _ => lang::t("menu.help"),
                    })
                    .into_any_element(),
            );
        }
        // 검색은 입력칸이 아니라 단추다. 누르면 검색 창이 열리고, 범위는
        // 이름에 적어 둔다. 그냥 글자를 치면 이름으로 찾아가는 동작과 겹치지 않는다.
        let search_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .pt_1()
            .child(ui_panel::with_tip(
                div()
                    .id("searchbox")
                    .w(px(230.))
                    .h(px(26.))
                    .px_2()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .rounded(px(6.))
                    .bg(t.button_bg)
                    .border_1()
                    .border_color(t.border)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_search(false);
                        cx.notify();
                    }))
                    .child(ui_panel::glyph(winicons::SEARCH, t.muted))
                    .child(div().flex_1().child(tx("이 폴더에서 찾기")))
                    .child(div().text_size(px(12.)).text_color(t.muted).child(self.keymap.label(keymap::Action::QuickSearch))),
                &t,
                tx("현재 폴더 안에서만 찾습니다. 누르면 검색 창이 열리고, 그냥 글자를 치면 이름으로 찾아갑니다").into(),
            ))
            .child(ui_panel::with_tip(
                ui_panel::small_button(&t, "searchwindow")
                    .h(px(26.))
                    .bg(t.selected_bg)
                    .text_color(t.selected_text)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(ui_panel::glyph(winicons::SEARCH, t.selected_text))
                    .child(tx("전체 검색"))
                    .child(div().text_size(px(12.)).child(self.keymap.label(keymap::Action::FindWindow)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_search(true);
                        cx.notify();
                    })),
                &t,
                tx("색인된 모든 폴더에서 찾습니다. 누르면 검색 창이 열립니다").into(),
            ))
            .child(div().w(px(1.)).h(px(16.)).bg(t.border))
            .child(self.command_button(&t, cx, "cmd-copy", "copy", winicons::COPY, "복사"))
            .child(self.command_button(&t, cx, "cmd-paste", "paste", winicons::PASTE, "붙여넣기"))
            .child(self.command_button(&t, cx, "cmd-rename", "rename", winicons::RENAME, "이름 변경"))
            .child(self.command_button(&t, cx, "cmd-delete", "delete", winicons::DELETE, "삭제"))
            .child(self.command_button(&t, cx, "cmd-archive", "zip_create_named", winicons::ARCHIVE, "압축하기"))
            .child(div().flex_1())
            .child(ui_panel::with_tip(
                ui_panel::small_button(&t, "previewtoggle")
                    .when(self.settings.preview, |d| d.bg(t.header_active_bg).text_color(t.accent).font_weight(FontWeight::BOLD))
                    .child(ui_panel::button_label(tx("미리보기").to_string(), self.settings.preview))
                    .on_click(cx.listener(|this, _, _, cx| this.action("toggle_preview", cx))),
                &t,
                self.menu_label_with_shortcut("미리보기 켜기/끄기 (Ctrl+P)", "toggle_preview").into(),
            ));


        let context: Option<AnyElement> = self.context_menu.map(|(x, y)| {
            let panel = &self.panels[self.active];
            let cursor_pc_group = panel.cursor.and_then(|i| panel.entries.get(i)).and_then(|e| e.pc.as_ref()).map(|i| i.group);
            let owned = |items: Vec<(&str, &str)>| items.into_iter().map(|(label, id)| (label.to_string(), id.to_string())).collect::<Vec<(String, String)>>();
            let entries: Vec<(String, String)> = if !self.context_blank && network::is_server_path(panel.path()) {
                // 공유 폴더: 열기·드라이브 연결(유지 옵션 포함)·즐겨찾기·경로 복사.
                owned(vec![
                    ("열기 (Enter)", "open"),
                    ("", ""),
                    ("드라이브로 연결", "net_map"),
                    ("드라이브로 연결 (다시 접속 유지)", "net_map_keep"),
                    ("", ""),
                    ("즐겨찾기에 추가", "fav_add"),
                    ("경로 복사", "copy_path"),
                ])
            } else if !self.context_blank && panel.is_mypc() && cursor_pc_group == Some(2) {
                // 네트워크 드라이브: 열기·연결 해제·즐겨찾기·경로 복사.
                owned(vec![
                    ("열기 (Enter)", "open"),
                    ("", ""),
                    ("드라이브 연결 해제", "net_unmap"),
                    ("", ""),
                    ("즐겨찾기에 추가", "fav_add"),
                    ("경로 복사", "copy_path"),
                ])
            } else if self.context_blank {
                // 빈 곳 메뉴: 새로 만들기·정렬·도구는 하위 메뉴로 접는다. 빈 id는 구분선이다.
                let mut list = Vec::new();
                if self.panels[self.active].archive_inner().is_none() {
                    list.extend([("새로 만들기", "ctx_new"), ("", ""), ("붙여넣기 (Ctrl+V)", "paste"), ("", "")]);
                } else {
                    list.extend([("새 폴더", "new_folder"), ("붙여넣기 (Ctrl+V)", "paste"), ("", "")]);
                }
                list.extend([("새로 고침", "refresh"), ("모두 선택 (Ctrl+A)", "select_all"), ("", "")]);
                if network::parse(&self.panels[self.active].path().to_string_lossy()).is_some_and(|u| u.share.is_some() && u.rest.is_empty()) {
                    list.extend([("드라이브로 연결", "net_map"), ("드라이브로 연결 (다시 접속 유지)", "net_map_keep"), ("", "")]);
                }
                list.push(("정렬", "ctx_sort"));
                if self.panels[self.active].archive_inner().is_none() {
                    list.extend([("도구", "ctx_tools"), ("", "")]);
                    if !self.settings.user_commands.is_empty() {
                        list.push(("사용자 명령", "ctx_user_commands"));
                    }
                    list.extend([("터미널 열기", "terminal"), ("속성", "folder_properties"), ("Windows 메뉴 더 보기", "folder_shell_menu")]);
                }
                owned(list)
            } else {
                // 파일·폴더 메뉴에서도 바로 만들 수 있게 새로 만들기를 붙인다.
                let mut items = self.context_items();
                if panel.archive_inner().is_none() && !panel.is_mypc() && !network::is_server_path(panel.path()) && !items.iter().any(|(_, id)| id == "ctx_new") {
                    // 새 폴더는 "새로 만들기" 안에 있으니 따로 두지 않는다.
                    items.retain(|(_, id)| id != "new_folder");
                    items.push(("".into(), "".into()));
                    items.push(("새로 만들기".into(), "ctx_new".into()));
                }
                items
            };
            let selected = panel.selected_paths();
            let in_archive = panel.archive_inner().is_some();
            let has_archive = in_archive || selected.iter().any(|p| archive::is_archive(p));
            let has_zip = selected.iter().any(|p| archive::is_zip(p));
            let has_file = panel.selected.iter().any(|&i| panel.entries.get(i).is_some_and(|e| !e.is_dir))
                || (panel.selected.is_empty() && panel.cursor.and_then(|i| panel.entries.get(i)).is_some_and(|e| !e.is_dir));
            let flip = x > f32::from(window.viewport_size().width) - 500.;
            let items: Vec<AnyElement> = entries
                .into_iter()
                .enumerate()
                .map(|(ii, (label, id))| {
                    if id.is_empty() {
                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                    }
                    let children: Option<Vec<(String, String)>> = if id == "ctx_new" {
                        let mut list = vec![("새 폴더", "new_folder"), ("새 텍스트 파일", "new_text")];
                        list.extend(shellnew::kinds().iter().map(|k| (k.label, k.id)));
                        Some(owned(list))
                    } else if matches!(id.as_str(), "ctx_sort" | "ctx_tools") {
                        theme::context_submenu(&id).map(|items| owned(items.to_vec()))
                    } else if theme::context_submenu(&id).is_some() || id.starts_with(crate::context_groups::GROUP_ID_PREFIX) || id == "ctx_user_commands" {
                        Some(self.context_children(&id, has_file, has_archive, has_zip, in_archive))
                    } else {
                        None
                    };
                    if let Some(children) = children.filter(|children| !children.is_empty()) {
                        let open = self.open_context_submenu.as_deref() == Some(id.as_str());
                        let flyout: Option<AnyElement> = open.then(|| {
                            let items: Vec<AnyElement> = children
                                .into_iter()
                                .enumerate()
                                .map(|(si, (label, child_id))| {
                                    if child_id.is_empty() {
                                        return div().h(px(1.)).my_1().bg(t.border).into_any_element();
                                    }
                                    let (row, enabled) = self.menu_item(&t, ("ctxsubitem", ii * 100 + si), &label, &child_id);
                                    row.when(enabled, |d| {
                                        // 하위 메뉴는 본 메뉴 바깥에 떠 있어, 누르는 순간 본 메뉴의
                                        // 바깥 누름 처리가 메뉴를 닫는다. 떼는 순간(click)까지 기다리면
                                        // 항목이 사라져 동작이 실행되지 않으므로 누를 때 바로 실행한다.
                                        // (압축 > 추가 옵션이 눌러도 반응이 없던 원인)
                                        d.on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                                cx.stop_propagation();
                                                this.action_with_shift(&child_id, event.modifiers.shift, cx);
                                            }),
                                        )
                                    })
                                    .into_any_element()
                                })
                                .collect();
                            let flyout = div()
                                .absolute()
                                .top(px(-5.))
                                .min_w(px(248.))
                                .whitespace_nowrap()
                                .rounded(px(10.))
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .p_1()
                                .bg(t.menu_bg)
                                .border_1()
                                .border_color(t.border)
                                .occlude()
                                .children(items);
                            if flip { flyout.right(px(240.)) } else { flyout.left(px(240.)) }.into_any_element()
                        });
                        return self
                            .menu_parent(&t, ("ctxitem", ii), &label, &id, open)
                            .on_hover(cx.listener({
                                let id = id.clone();
                                move |this, hovered: &bool, _, cx| {
                                    if *hovered && this.open_context_submenu.as_deref() != Some(id.as_str()) {
                                        this.open_context_submenu = Some(id.clone());
                                        cx.notify();
                                    }
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_context_submenu = if this.open_context_submenu.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
                                cx.notify();
                            }))
                            .children(flyout.map(|f| deferred(f).with_priority(2)))
                            .into_any_element();
                    }
                    let (row, enabled) = self.menu_item(&t, ("ctxitem", ii), &label, &id);
                    row.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if *hovered && this.open_context_submenu.is_some() {
                            this.open_context_submenu = None;
                            cx.notify();
                        }
                    }))
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |this, event: &ClickEvent, _, cx| this.action_with_shift(&id, event.modifiers().shift, cx)))
                    })
                    .into_any_element()
                })
                .collect();
            anchored()
                .position(point(px(x), px(y)))
                .snap_to_window()
                .child(
                    div()
                        .id("context")
                        .occlude()
                        // 창보다 긴 메뉴는 안에서 굴려 본다.
                        .max_h(window.viewport_size().height - px(16.))
                        .overflow_y_scroll()
                        .min_w(px(248.))
                        .flex()
                        .flex_col()
                        .p_1()
                        .rounded(px(10.))
                        .bg(t.menu_bg)
                        .border_1()
                        .border_color(t.border)
                        .shadow_lg()
                        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            this.context_menu = None;
                            this.open_context_submenu = None;
                            cx.notify();
                        }))
                        .children(items),
                )
                .into_any_element()
        });

        // 영상·음성은 고른 파일이 있는 미리보기에서만 산다. 검색 오버레이가 열리면
        // 메인 패널 세션은 버리고 검색 결과 세션이 맡는다.
        let media_settings = media_ui::MediaSettings::from(&self.settings);
        let search_media_desired = if self.search_open && !self.search_media_suppressed && self.input.text.trim() == self.search_query {
            self.search_sel
                .and_then(|i| self.search_hits.get(i))
                .filter(|hit| !hit.is_dir)
                .and_then(|hit| media_preview::kind_of(&hit.path).map(|kind| (hit.path.clone(), kind)))
        } else {
            None
        };
        self.search_media_player.sync(
            search_media_desired,
            media_settings,
            window,
            cx,
            |this: &mut App| &mut this.search_media_player,
        );
        let archive_media_request = if !self.search_open && self.settings.preview && self.settings.preview_side != "off" {
            let panel = &self.panels[self.active];
            panel.archive_inner().and_then(|inner| {
                panel.cursor.and_then(|i| panel.entries.get(i)).filter(|e| !e.is_dir).and_then(|e| {
                    let kind = media_preview::kind_of(std::path::Path::new(&e.name))?;
                    let inner_path = if inner.is_empty() { e.name.clone() } else { format!("{inner}/{}", e.name) };
                    Some(crate::archive_media::Request::new(
                        panel.path().clone(),
                        inner_path,
                        e.name.clone(),
                        e.size,
                        kind,
                    ))
                })
            })
        } else {
            None
        };
        if self.archive_media.request() != archive_media_request.as_ref() {
            self.archive_media.cancel_and_clear();
            self.archive_media_ticket += 1;
            if let Some(request) = archive_media_request.clone() {
                let limit = crate::archive_media::limit_for(request.kind);
                if request.size > limit {
                    self.archive_media = crate::archive_media::State::Error {
                        message: tf!(
                            "압축 안 파일이 너무 커서 임시로 풀지 않았습니다 ({} · 제한 {})",
                            crate::format::fmt_size(request.size),
                            crate::format::fmt_size(limit)
                        ),
                        request,
                    };
                } else if archive::needs_password(&request.archive)
                    && crate::archive_password(&request.archive).is_none()
                {
                    self.archive_media = crate::archive_media::State::Error {
                        message: tx("암호가 필요합니다. 압축 파일을 열 때 암호를 입력한 뒤 다시 고르세요").into(),
                        request,
                    };
                } else {
                    let ticket = self.archive_media_ticket;
                    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let done = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                    self.archive_media = crate::archive_media::State::Extracting {
                        request: request.clone(),
                        done: done.clone(),
                        total: request.size,
                        cancel: cancel.clone(),
                    };
                    cx.spawn(async move |this, cx| {
                        let loaded = cx
                            .background_executor()
                            .spawn(async move {
                                crate::archive_media::extract(&request, ticket, &cancel, &done)
                                    .map(|(dir, media_path, has_subtitle)| (request, dir, media_path, has_subtitle))
                            })
                            .await;
                        let _ = this.update(cx, |this: &mut App, cx| {
                            if this.archive_media_ticket != ticket {
                                if let Ok((_, dir, _, _)) = loaded {
                                    let _ = std::fs::remove_dir_all(dir);
                                }
                                return;
                            }
                            this.archive_media = match loaded {
                                Ok((request, dir, media_path, has_subtitle)) => {
                                    crate::archive_media::State::Ready { request, dir, media_path, has_subtitle }
                                }
                                Err(message) => crate::archive_media::State::Error {
                                    request: this.archive_media.request().cloned().unwrap(),
                                    message,
                                },
                            };
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
        }
        let media_desired = if !self.search_open && self.settings.preview && self.settings.preview_side != "off" {
            if let Some(request) = &archive_media_request {
                self.archive_media
                    .ready_media(request)
                    .map(|path| (path, request.kind))
            } else {
                let panel = &self.panels[self.active];
                if panel.archive_inner().is_some() {
                    None
                } else {
                    panel.cursor.and_then(|i| panel.entries.get(i)).filter(|e| !e.is_dir).and_then(|e| {
                        let path = panel.path().join(&e.name);
                        media_preview::kind_of(&path).map(|kind| (path, kind))
                    })
                }
            }
        } else {
            None
        };
        self.media_player.sync(
            media_desired,
            media_settings,
            window,
            cx,
            |this: &mut App| &mut this.media_player,
        );
        let search_overlay = self.search_overlay(window, cx);
        let tools_overlay = self.tools_overlay(window, cx);
        let space_overlay = self.space_overlay(window, cx);

        // 미리보기 (오른쪽/아래/끔)
        let preview_panel: Option<AnyElement> = if self.settings.preview && self.settings.preview_side != "off" {
            let a = self.active;
            let entry = self.panels[a]
                .cursor
                .and_then(|i| self.panels[a].entries.get(i).cloned());
            let preview_name = entry.as_ref().filter(|e| !e.is_dir).map(|e| e.name.clone());
            let zoom = self.preview_zoom;
            let (pdf_page, pdf_total, zoomable, is_image) = match self.preview_cache.as_ref().map(|(_, p)| p) {
                Some(preview::Preview::Pdf(_, page, total)) => (Some(*page), Some(*total), true, false),
                Some(preview::Preview::Image(_)) => (None, None, true, true),
                _ => (None, None, false, false),
            };
            let body: AnyElement = match entry {
                Some(e) if !e.is_dir && archive_media_request.as_ref().is_some_and(|r| r.name == e.name) => {
                    let request = archive_media_request.clone().unwrap();
                    // 좁은 미리보기에서도 긴 안내가 오른쪽으로 넘치지 않게 짧은 줄로 나눈다.
                    // 각 줄도 폭을 패널 안에 묶어, 번역문이 길어지면 그 안에서 다시 줄바꿈된다.
                    let notice_line = |text: &'static str| {
                        div()
                            .w_full()
                            .min_w(px(0.))
                            .line_height(px(18.))
                            .child(tx(text))
                    };
                    let notice = div()
                        .w_full()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .p_2()
                        .rounded(px(6.))
                        .bg(t.header_bg)
                        .border_1()
                        .border_color(t.border)
                        .text_color(t.muted)
                        .child(notice_line("압축 안 파일을 임시 폴더에 풀어 재생합니다."))
                        .child(notice_line("다른 파일 선택·미리보기 닫기 시 임시 파일 삭제"))
                        .child(notice_line("영상 512MB · 음성 128MB 제한"));
                    let content: AnyElement = match &self.archive_media {
                        crate::archive_media::State::Extracting { done, total, .. } => {
                            let done = done.load(std::sync::atomic::Ordering::Relaxed);
                            let percent = if *total > 0 { (done.saturating_mul(100) / *total).min(100) } else { 100 };
                            div()
                                .w_full()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(div().w_full().min_w(px(0.)).line_height(px(18.)).text_color(t.muted).child(tf!(
                                    "임시로 압축 푸는 중… {}% ({} / {})",
                                    percent,
                                    crate::format::fmt_size(done),
                                    crate::format::fmt_size(*total)
                                )))
                                .child(
                                    div()
                                        .id("archive-media-cancel")
                                        .px_2()
                                        .py(px(3.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(t.border)
                                        .bg(t.header_bg)
                                        .cursor_pointer()
                                        .child(tx("취소"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let request = this.archive_media.request().cloned();
                                            this.archive_media.cancel_and_clear();
                                            this.archive_media_ticket += 1;
                                            if let Some(request) = request {
                                                this.archive_media = crate::archive_media::State::Error {
                                                    request,
                                                    message: tx("임시 압축 해제를 취소했습니다").into(),
                                                };
                                            }
                                            cx.notify();
                                        })),
                                )
                                .into_any_element()
                        }
                        crate::archive_media::State::Ready { has_subtitle, .. } => {
                            let has_subtitle = *has_subtitle;
                            div()
                                .w_full()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(media_ui::element(
                                    &mut self.media_player,
                                    &t,
                                    media_settings,
                                    "archive-media",
                                    320.,
                                    window,
                                    cx,
                                    |this: &mut App| &mut this.media_player,
                                    |this: &mut App, change, _, _| this.apply_media_change(change),
                                ))
                                .when(has_subtitle, |d| {
                                    d.child(div().w_full().min_w(px(0.)).line_height(px(18.)).text_color(t.muted).child(tx("압축 안 같은 이름 자막도 함께 임시로 풀었습니다.")))
                                })
                                .into_any_element()
                        }
                        crate::archive_media::State::Error { message, .. } => {
                            div().w_full().min_w(px(0.)).line_height(px(18.)).text_color(t.muted).child(message.clone()).into_any_element()
                        }
                        crate::archive_media::State::Idle => {
                            div().w_full().min_w(px(0.)).line_height(px(18.)).text_color(t.muted).child(tx("읽는 중…")).into_any_element()
                        }
                    };
                    let _ = request;
                    div().w_full().min_w(px(0.)).flex().flex_col().gap_2().child(notice).child(content).into_any_element()
                }
                Some(e) if !e.is_dir => {
                    let key = if let Some(inner) = self.panels[a].archive_inner() {
                        format!("zip:{}:{inner}/{}:{}:r{}f{}", self.panels[a].path().display(), e.name, self.preview_page, self.preview_rotate, self.preview_flip as u8)
                    } else {
                        format!("{}:{}:r{}f{}", self.panels[a].path().join(&e.name).display(), self.preview_page, self.preview_rotate, self.preview_flip as u8)
                    };
                    // 렌더 중에는 읽지 않는다. 백그라운드에서 읽고 티켓으로 낡은 결과를 버린다.
                    let ready = self.preview_cache.as_ref().is_some_and(|(k, _)| k == &key);
                    if !ready && self.preview_pending.as_deref() != Some(key.as_str()) {
                        self.preview_ticket += 1;
                        let ticket = self.preview_ticket;
                        self.preview_pending = Some(key.clone());
                        let inner = self.panels[a].archive_inner().map(|x| x.to_string());
                        let base = self.panels[a].path().clone();
                        let (name, page) = (e.name.clone(), self.preview_page);
                        let (rotate, flip) = (self.preview_rotate, self.preview_flip);
                        cx.spawn(async move |this, cx| {
                            let loaded = cx
                                .background_executor()
                                .spawn(async move {
                                    if let Some(inner) = inner {
                                        let inner_path = if inner.is_empty() { name.clone() } else { format!("{inner}/{name}") };
                                        match archive::read_pw(&base, &inner_path, 8 * 1024 * 1024, crate::archive_password(&base).as_deref()) {
                                            Ok(bytes) => preview::from_bytes(&name, &bytes, rotate, flip),
                                            Err(err) => preview::Preview::None(err),
                                        }
                                    } else {
                                        preview::load_page(&base.join(&name), page, rotate, flip)
                                    }
                                })
                                .await;
                            let _ = this.update(cx, |this: &mut App, cx| {
                                if this.preview_ticket == ticket {
                                    this.preview_pending = None;
                                    this.doc_pane = None;
                                    if let Some((_, old)) = this.preview_cache.take() {
                                        if let Some(path) = old.image_path() {
                                            this.retired_images.push(path.to_path_buf());
                                        }
                                        old.remove_temp();
                                    }
                                    this.preview_cache = Some((key, loaded));
                                    cx.notify();
                                } else {
                                    loaded.remove_temp();
                                }
                            });
                        })
                        .detach();
                    }
                    if !ready {
                        div().text_color(t.muted).child(tx("읽는 중…")).into_any_element()
                    } else if matches!(self.preview_cache.as_ref().map(|(_, p)| p), Some(preview::Preview::Media(_, _))) {
                        media_ui::element(
                            &mut self.media_player,
                            &t,
                            media_settings,
                            "main-media",
                            320.,
                            window,
                            cx,
                            |this: &mut App| &mut this.media_player,
                            |this: &mut App, change, _, _| this.apply_media_change(change),
                        )
                    } else {
                    match &self.preview_cache.as_ref().unwrap().1 {
                        preview::Preview::Image(path) => {
                            let path = path.clone();
                            // 비교 그림은 선택 항목에서 바로 찾고 축소본 썸네일로 보인다.
                            let second = if self.settings.compare_preview {
                                let panel = &self.panels[a];
                                let cursor = panel.cursor;
                                let found = panel
                                    .selected
                                    .iter()
                                    .filter(|&&i| Some(i) != cursor)
                                    .filter_map(|&i| panel.entries.get(i))
                                    .find(|other| !other.is_dir && thumbs::is_image(std::path::Path::new(&other.name)))
                                    .map(|other| (panel.path().join(&other.name), other.modified, other.size));
                                found.and_then(|(p, m, size)| self.thumb_path(&p, m, size, 320, cx))
                            } else {
                                None
                            };
                            let sized = |p: &std::path::Path, max_w: f32| {
                                let (w, h) = preview::display_size(p, max_w, 480., zoom);
                                div().flex_none().w(px(w)).h(px(h)).child(img(p.to_path_buf()).size_full())
                            };
                            let body = match second {
                                Some(other) => div().flex().flex_row().items_start().gap_1().flex_none()
                                    .child(sized(&path, 160.))
                                    .child(sized(&other, 160.))
                                    .into_any_element(),
                                None => sized(&path, 320.).into_any_element(),
                            };
                            self.preview_scroller("previewimg", body, cx)
                        }
                        preview::Preview::Pdf(png, _, _) => {
                            let (w, h) = preview::display_size(png, 320., 520., zoom);
                            let body = div().flex_none().w(px(w)).h(px(h)).child(img(png.clone()).size_full()).into_any_element();
                            self.preview_scroller("previewpdf", body, cx)
                        }
                        preview::Preview::Media(_, _) => div().into_any_element(),
                        preview::Preview::Doc(blocks) => crate::docpane::cached_doc(&mut self.doc_pane, blocks, &t, "previewdoc", cx),
                        preview::Preview::Text(text) => div()
                            .id("previewtext")
                            .overflow_y_scroll()
                            .text_sm()
                            .child(text.clone())
                            .into_any_element(),
                        preview::Preview::None(msg) => {
                            div().text_color(t.muted).child(msg.clone()).into_any_element()
                        }
                    }
                    }
                }
                Some(e) => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .p_4()
                    .text_color(t.muted)
                    .child(ui_panel::icon(winicons::Kind::Folder, 32.))
                    .child(tf!("{}\n폴더는 미리보기가 없습니다", e.name))
                    .into_any_element(),
                None => div().text_color(t.muted).child(tx("파일을 선택하세요")).into_any_element(),
            };
            let bottom_side = self.settings.preview_side == "bottom";
            Some(
                div()
                    .when(bottom_side, |d| d.h(px(240.)).border_t_1())
                    .when(!bottom_side, |d| d.w(px(PREVIEW_WIDTH)).border_l_1())
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .bg(t.panel_bg)
                    .border_color(t.border)
                    // 미리보기 위에서 Ctrl+휠은 보기 방식이 아니라 그림·PDF 확대다.
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        if event.modifiers.control {
                            let dy = match event.delta {
                                ScrollDelta::Pixels(p) => f32::from(p.y),
                                ScrollDelta::Lines(l) => l.y,
                            };
                            if dy != 0. {
                                this.zoom_preview(if dy > 0. { 1 } else { -1 });
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }
                    }))
                    .child({
                        let hover = t.hover_bg;
                        let small = |id: &'static str, label: String| {
                            div()
                                .id(id)
                                .px_1()
                                .flex_none()
                                .whitespace_nowrap()
                                .rounded(px(4.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover))
                                .child(label)
                        };
                        let title = match &preview_name {
                            Some(name) => tf!("미리보기 ({})", name),
                            None => tx("미리보기").to_string(),
                        };
                        div()
                            .px_3()
                            .py_2()
                            .bg(t.header_bg)
                            .text_color(t.muted)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(title))
                            .when(zoomable, |d| {
                                d.child(small("pvzoomout", "−".into()).on_click(cx.listener(|this, _, _, cx| { this.zoom_preview(-1); cx.notify(); })))
                                    .child(small("pvzoom", format!("{}%", (zoom * 100.).round() as i32)).on_click(cx.listener(|this, _, _, cx| { this.reset_preview_view(); cx.notify(); })))
                                    .child(small("pvzoomin", "+".into()).on_click(cx.listener(|this, _, _, cx| { this.zoom_preview(1); cx.notify(); })))
                                    .child(ui_panel::with_tip(small("pvrotate", "⟳".into()), &t, tx("회전").into()).on_click(cx.listener(|this, _, _, cx| { this.preview_rotate = (this.preview_rotate + 1) % 4; this.preview_scroll.set_offset(point(px(0.), px(0.))); cx.notify(); })))
                                    .when(is_image, |d| d.child(ui_panel::with_tip(small("pvflip", "⇋".into()), &t, tx("좌우 반전").into()).on_click(cx.listener(|this, _, _, cx| { this.preview_flip = !this.preview_flip; cx.notify(); }))))
                            })
                            .when(pdf_total.is_some_and(|total| total > 1), |d| {
                                let (page, total) = (pdf_page.unwrap_or(0), pdf_total.unwrap_or(1));
                                d.child(small("pdfprev", tx("◀ 이전").to_string()).on_click(cx.listener(|this, _, _, cx| {
                                    this.preview_page = this.preview_page.saturating_sub(1);
                                    cx.notify();
                                })))
                                .child(div().flex_none().whitespace_nowrap().child(tf!("{} / {}쪽", page + 1, total)))
                                .child(small("pdfnext", tx("다음 ▶").to_string()).on_click(cx.listener(|this, _, _, cx| {
                                    this.preview_page += 1;
                                    cx.notify();
                                })))
                            })
                    })
                    .child(div().flex_1().min_h(px(0.)).p_2().overflow_hidden().child(body))
                    .into_any_element(),
            )
        } else {
            None
        };

        let delete_dialog: Option<AnyElement> = self.confirm_delete.as_ref().map(|(paths, permanent)| {
            let total_size: u64 = paths.iter().filter_map(|p| std::fs::metadata(p).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
            let names: Vec<AnyElement> = paths
                .iter()
                .take(8)
                .map(|p| div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(p.display().to_string()).into_any_element())
                .collect();
            let focus = self.dialog_focus;
            let button = |id: &'static str, label: &'static str, danger: bool, index: usize, cx: &mut Context<Self>| {
                let chosen = focus == index;
                div()
                    .id(id)
                    .px_4()
                    .py_2()
                    .rounded(px(9.))
                    .border_2()
                    .border_color(if chosen { t.accent } else { t.border })
                    .cursor_pointer()
                    .when(danger, |d| d.bg(rgb(0xc62f3a)).hover(|s| s.bg(rgb(0xdc3a46))).text_color(rgb(0xffffff)).font_weight(FontWeight::BOLD))
                    .when(!danger && chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                    .when(!danger && !chosen, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                    .child(ui_panel::button_label(label.to_string(), chosen))
            };
            // 뒤의 목록은 눌리지 않는다.
            let title = if *permanent { tx("영구 삭제").to_string() } else { tf!("{}개를 휴지통으로 보낼까요?", paths.len()) };
            modal_backdrop()
                .child(
                    div()
                        .w(px(500.))
                        .flex()
                        .flex_col()
                        .rounded(px(12.))
                        .shadow_lg()
                        .overflow_hidden()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(if *permanent { t.danger } else { t.border })
                        .child(danger_banner(&t, title, *permanent))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_4()
                                .when(*permanent, |d| d.child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.danger).child(tf!("{}개를 영구 삭제할까요? 되돌릴 수 없습니다.", paths.len()))))
                                .child(div().flex().flex_col().gap_1().p_3().rounded(px(10.)).border_1().border_color(t.border).bg(t.header_bg)
                                    .child(div().font_weight(FontWeight::BOLD).child(tf!("선택한 항목 {}개 · 파일 크기 합계 {}", paths.len(), fmt_size(total_size))))
                                    .children(names).when(paths.len() > 8, |d| d.child(div().text_color(t.muted).child(tf!("… 외 {}개", paths.len() - 8)))))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .justify_between()
                                        .gap_2()
                                        .pt_2()
                                        .child(button("delete_cancel", tx("취소 (Esc)"), false, 0, cx))
                                        .child(button("delete_confirmed", if *permanent { tx("영구 삭제 (Enter)") } else { tx("휴지통으로 보내기 (Enter)") }, *permanent, 1, cx)),
                                )
                                .child(div().text_size(px(12.)).text_color(t.muted).child(tx("방향키·Tab으로 선택 박스를 옮기고 Enter로 실행, Esc로 취소합니다"))),
                        ),
                )
                .into_any_element()
        });

        let archive_delete_dialog: Option<AnyElement> = self.confirm_archive_delete.as_ref().map(|(_, inners)| {
            let names: Vec<AnyElement> = inners
                .iter()
                .take(8)
                .map(|inner| div().child(inner.rsplit('/').next().unwrap_or(inner).to_string()).into_any_element())
                .collect();
            let focus = self.dialog_focus;
            let button = |id: &'static str, label: &'static str, danger: bool, index: usize, cx: &mut Context<Self>| {
                let chosen = focus == index;
                div()
                    .id(id)
                    .px_4()
                    .py_2()
                    .rounded(px(9.))
                    .border_2()
                    .border_color(if chosen { t.accent } else { t.border })
                    .cursor_pointer()
                    .when(danger, |d| d.bg(rgb(0xc62f3a)).hover(|s| s.bg(rgb(0xdc3a46))).text_color(rgb(0xffffff)).font_weight(FontWeight::BOLD))
                    .when(!danger && chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                    .when(!danger && !chosen, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                    .child(ui_panel::button_label(label.to_string(), chosen))
            };
            modal_backdrop()
                .child(
                    div()
                        .w(px(500.))
                        .flex()
                        .flex_col()
                        .rounded(px(12.))
                        .shadow_lg()
                        .overflow_hidden()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.danger)
                        .child(danger_banner(&t, tx("영구 삭제").to_string(), true))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_4()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.danger)
                                        .child(tf!("압축 파일 안에서 {}개를 삭제할까요? 휴지통에 보관되지 않고 되돌릴 수 없습니다.", inners.len())),
                                )
                                .child(div().flex().flex_col().gap_1().p_2().rounded(px(8.)).bg(t.input_bg).children(names).when(inners.len() > 8, |d| d.child(div().text_color(t.muted).child(tf!("… 외 {}개", inners.len() - 8)))))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .justify_between()
                                        .gap_2()
                                        .pt_2()
                                        .child(button("archive_delete_cancel", tx("취소 (Esc)"), false, 0, cx))
                                        .child(button("archive_delete_confirmed", tx("압축 안에서 삭제 (Enter)"), true, 1, cx)),
                                )
                                .child(div().text_size(px(12.)).text_color(t.muted).child(tx("방향키·Tab으로 선택 박스를 옮기고 Enter로 실행, Esc로 취소합니다"))),
                        ),
                )
                .into_any_element()
        });


        let conflict_dialog: Option<AnyElement> = self.pending_conflict.as_ref().map(|(_, dest, moving, names)| {
            let focus = self.dialog_focus;
            let button = |id: &'static str, label: &'static str, index: usize, danger: bool, cx: &mut Context<Self>| {
                let chosen = focus == index;
                div()
                    .id(id)
                    .px_4()
                    .py_2()
                    .rounded(px(9.))
                    .border_2()
                    .border_color(if chosen { t.accent } else { t.border })
                    .cursor_pointer()
                    .when(danger && chosen, |d| d.bg(t.danger).text_color(rgb(0xffffff)).font_weight(FontWeight::BOLD))
                    .when(!danger && chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                    .when(!chosen, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                    .child(ui_panel::button_label(label.to_string(), chosen))
            };
            modal_backdrop()
                .child(
                    div()
                        .w(px(500.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(12.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.border)
                        .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tf!("같은 이름이 {}개 있습니다. 어떻게 할까요?", names.len())))
                        .child(
                            div().flex().flex_col().gap_1().p_3().rounded(px(10.)).border_1().border_color(t.border).bg(t.header_bg)
                                .child(div().font_weight(FontWeight::BOLD).child(tf!("충돌 항목 {}개", names.len())))
                                .child(div().text_size(px(12.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf!("대상 폴더 {}", dest.display())))
                                .children(names.iter().take(8).map(|n| div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(n.clone()).into_any_element()))
                                .when(names.len() > 8, |d| d.child(div().text_color(t.muted).child(tf!("… 외 {}개", names.len() - 8)))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .pt_2()
                                .child(button("conflict_cancel", tx("취소 (Esc)"), 0, false, cx))
                                .child(button("conflict_skip", tx("건너뛰기"), 1, false, cx))
                                .child(button("conflict_keep", tx("둘 다 남기기"), 2, false, cx))
                                .child(button("conflict_replace", if *moving { tx("덮어쓰고 이동") } else { tx("덮어쓰기") }, 3, true, cx)),
                        )
                        .child(div().text_size(px(12.)).text_color(t.muted).child(tx("방향키·Tab으로 선택 박스를 옮기고 Enter로 실행, Esc로 취소합니다"))),
                )
                .into_any_element()
        });

        // 이름·암호처럼 한 줄을 묻는 입력은 좌측 하단 바가 아니라 가운데 팝업으로 묻는다.
        // (이름 변경은 줄 안에서, 경로는 주소줄에서, 검색은 검색 오버레이에서 받는다.)
        let input_dialog: Option<AnyElement> = matches!(
            self.input_mode,
            InputMode::ZipName
                | InputMode::NewFolder
                | InputMode::Password
                | InputMode::BatchRename
                | InputMode::WorkspaceName
                | InputMode::ExtColor
                | InputMode::ContextGroupName
                | InputMode::UserCommandName
                | InputMode::UserCommandCommand
                | InputMode::Filter
                | InputMode::SelectPattern
                | InputMode::SavedSearchName
        )
        .then(|| {
            let (title, desc, confirm): (&str, String, &str) = match self.input_mode {
                InputMode::ZipName => (
                    tx("R.S AllDir로 압축하기"),
                    tf!("{}개를 압축합니다", self.input_targets.len()),
                    tx("압축하기 (Enter)"),
                ),
                InputMode::NewFolder => (
                    tx("새 폴더"),
                    match &self.input_archive {
                        Some((zip, inner)) if !inner.is_empty() => format!("{}\\{}", zip.display(), inner.replace('/', "\\")),
                        Some((zip, _)) => zip.display().to_string(),
                        None => self.input_targets.first().map(|d| d.display().to_string()).unwrap_or_default(),
                    },
                    tx("만들기 (Enter)"),
                ),
                InputMode::Password => (
                    tx("압축 암호"),
                    self.pending_archive
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    tx("열기 (Enter)"),
                ),
                InputMode::BatchRename => (
                    tx("일괄 이름 변경"),
                    format!("{} · {{name}}_{{n}}", tf!("{}개를 바꿉니다", self.input_targets.len())),
                    tx("이름 변경 (Enter)"),
                ),
                InputMode::WorkspaceName => (
                    tx("작업공간 이름"),
                    tx("지금 패널·탭 구성을 이름 붙여 저장합니다").to_string(),
                    tx("저장 (Enter)"),
                ),
                InputMode::ContextGroupName => (
                    tx("하위메뉴 그룹 이름"),
                    tx("우클릭 메뉴에서 이 이름으로 접혀 보입니다").to_string(),
                    tx("저장 (Enter)"),
                ),
                InputMode::UserCommandName => (
                    tx("사용자 명령 이름"),
                    tx("우클릭 메뉴의 사용자 명령 안에 이 이름으로 보입니다").to_string(),
                    tx("다음 (Enter)"),
                ),
                InputMode::Filter => {
                    let p = &self.panels[self.active];
                    let (shown, total) = (p.entries.len(), p.entries.len() + p.filtered_out.len());
                    (
                        tx("목록 필터"),
                        tf!("이름에 든 글, 또는 *.jpg; *.png · {shown}/{total}개 보임 · Esc 풀기"; shown, total),
                        tx("적용 (Enter)"),
                    )
                }
                InputMode::SelectPattern => (
                    tx("패턴으로 고르기"),
                    tx("맞는 파일을 고른 것에 더합니다 (예: *.jpg; *.png)").to_string(),
                    tx("고르기 (Enter)"),
                ),
                InputMode::SavedSearchName => (
                    tx("저장 검색 이름"),
                    tf!("검색 조건: {}", self.search_query),
                    tx("저장 (Enter)"),
                ),
                InputMode::UserCommandCommand => (
                    tx("실행할 명령"),
                    tx("{files} 고른 파일 전체 · {file} 첫 파일 · {dir} 지금 폴더 · {name} 파일 이름").to_string(),
                    tx("저장 (Enter)"),
                ),
                _ => (
                    tx("확장자 색상 규칙"),
                    tx("확장자 색상 규칙 (예: jpg,png=#e5c07b)").to_string(),
                    tx("추가 (Enter)"),
                ),
            };
            let button = |id: &'static str, label: &'static str, cx: &mut Context<Self>| {
                ui_panel::small_button(&t, id).child(label).on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
            };
            // 압축 추가 옵션: 형식·나누기·비밀번호. 칸을 누르면 그 칸으로 입력이 옮겨 간다.
            let compress_options: Option<AnyElement> = (self.input_mode == InputMode::ZipName).then(|| {
                let chip = |id: &'static str, label: String, on: bool, cx: &mut Context<Self>| {
                    div()
                        .id(id)
                        .flex_none()
                        .whitespace_nowrap()
                        .min_h(px(ui_panel::button_height()))
                        .px_3()
                        .py(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .line_height(px(ui_panel::button_line_height()))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .border_2()
                        .border_color(if on { t.accent } else { t.border })
                        .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                        .when(!on, |d| d.bg(t.input_bg).hover(|s| s.bg(t.hover_bg)))
                        .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                        .child(ui_panel::button_label(label, on))
                        .into_any_element()
                };
                let field_box = |id: &'static str, label: &'static str, body: AnyElement, active: bool, cx: &mut Context<Self>| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(110.)).flex_none().text_size(px(12.5)).text_color(t.muted).child(tx(label)))
                        .child(
                            div()
                                .id(id)
                                .flex_1()
                                .overflow_hidden()
                                .px_2()
                                .py_1()
                                .rounded(px(6.))
                                .bg(t.input_bg)
                                .border_1()
                                .border_color(if active { t.accent } else { t.border })
                                .cursor_text()
                                .on_click(cx.listener(move |this, _, _, cx| this.action(id, cx)))
                                .child(body),
                        )
                        .into_any_element()
                };
                let password_body: AnyElement = if self.compress.field == 1 {
                    div().child(format!("{}▏", "●".repeat(self.input.text.chars().count()))).into_any_element()
                } else if self.compress.password.is_empty() {
                    div().text_color(t.muted).child(tx("비밀번호 없음")).into_any_element()
                } else {
                    div().child("●".repeat(self.compress.password.chars().count())).into_any_element()
                };
                let mut rows: Vec<AnyElement> = vec![
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(110.)).flex_none().text_size(px(12.5)).text_color(t.muted).child(tx("압축 형식")))
                        .child(chip("archive_opt_format_zip", "ZIP".into(), self.compress.format == archive::CreateFormat::Zip, cx))
                        .child(chip("archive_opt_format_7z", "7z".into(), self.compress.format == archive::CreateFormat::SevenZ, cx))
                        .child(chip("archive_opt_format_tar", "TAR".into(), self.compress.format == archive::CreateFormat::Tar, cx))
                        .into_any_element(),
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(110.)).flex_none().text_size(px(12.5)).text_color(t.muted).child(tx("크기별로 나누기")))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap_2()
                                .child(chip("archive_opt_split_0", tx("나누지 않음").to_string(), self.compress.split_mb == 0, cx))
                                .child(chip("archive_opt_split_20", "20MB".into(), self.compress.split_mb == 20, cx))
                                .child(chip("archive_opt_split_50", "50MB".into(), self.compress.split_mb == 50, cx))
                                .child(chip("archive_opt_split_100", "100MB".into(), self.compress.split_mb == 100, cx))
                                .child(chip("archive_opt_split_custom", tx("직접 입력").to_string(), self.compress.split_mb == 999, cx)),
                        )
                        .into_any_element(),
                ];
                if self.compress.split_mb == 999 {
                    let body: AnyElement = if self.compress.field == 2 {
                        input_line(&self.input, &t)
                    } else if self.compress.custom_mb.is_empty() {
                        div().text_color(t.muted).child(tx("예: 30")).into_any_element()
                    } else {
                        div().child(format!("{} MB", self.compress.custom_mb)).into_any_element()
                    };
                    rows.push(field_box("archive_opt_field_custom", "나눌 크기 (MB)", body, self.compress.field == 2, cx));
                }
                rows.push(field_box("archive_opt_field_password", "비밀번호", password_body, self.compress.field == 1, cx));
                rows.push(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.muted)
                        .child(if self.compress.format == archive::CreateFormat::Tar {
                            tx("TAR은 묶기만 합니다. 압축과 비밀번호는 ZIP·7z에서 됩니다").to_string()
                        } else if self.compress.split_mb != 0 {
                            tf!("나누면 이름.{} .001, .002… 조각으로 저장됩니다", self.compress.format.ext())
                        } else {
                            tx("비밀번호를 넣으면 AES-256으로 암호화합니다. Tab으로 칸을 옮깁니다").to_string()
                        })
                        .into_any_element(),
                );
                div().flex().flex_col().gap_2().children(rows).into_any_element()
            });
            modal_backdrop()
                .child(
                    div()
                        .w(px(460.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded(px(10.))
                        .shadow_lg()
                        .bg(t.menu_bg)
                        .border_2()
                        .border_color(t.border)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .when(!desc.is_empty(), |d| {
                            d.child(div().text_size(px(12.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(desc))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id("archive_opt_field_name")
                                        .flex_1()
                                        .overflow_hidden()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(6.))
                                        .bg(t.input_bg)
                                        .border_1()
                                        .border_color(if self.input_mode == InputMode::ZipName && self.compress.field != 0 { t.border } else { t.accent })
                                        .cursor_text()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.input_mode == InputMode::ZipName {
                                                this.action("archive_opt_field_name", cx);
                                            }
                                        }))
                                        .child(if self.input_mode == InputMode::Password {
                                            div().child(format!("{}▏", "●".repeat(self.input.text.chars().count()))).into_any_element()
                                        } else if self.input_mode == InputMode::ZipName && self.compress.field != 0 {
                                            div().child(self.compress.name.clone()).into_any_element()
                                        } else {
                                            input_line(&self.input, &t)
                                        }),
                                )
                                .when(self.input_mode == InputMode::ZipName, |d| {
                                    d.child(format!(".{}{}", self.compress.format.ext(), if self.compress.split_mb != 0 { ".001" } else { "" }))
                                }),
                        )
                        .children(compress_options)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap_2()
                                .child(button("input_ok", confirm, cx))
                                .child(button("input_cancel", tx("취소 (Esc)"), cx)),
                        ),
                )
                .into_any_element()
        });

        let bottom: AnyElement = {
            let index = if !self.settings.index_on {
                tx("색인 꺼짐").to_string()
            } else if self.indexing.is_scanning() {
                tf!("{}개 · 읽는 중", self.indexing.len())
            } else {
                tf!("인덱싱 완료: {}개 파일", self.indexing.len())
            };
            let selected = self.panels[self.active].selected.len();
            let total = self.panels[self.active].entries.len();
            // 상태 문구는 종류(정보·완료·오류)를 나눠 색과 아이콘으로 보여 준다.
            // 오류는 최소 시간 동안 남고, 덮어써진 문구도 기록 도움말에 남는다.
            // 작업 진행 숫자는 기록에 넣지 않는다.
            let now = std::time::Instant::now();
            let line = status_line::StatusLine::new(self.status.clone());
            self.status_feed.push(&line, now, self.job_rx.is_none());
            if self.status_feed.tick(now) && !self.status_wake {
                self.status_wake = true;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(status_line::ERROR_HOLD + std::time::Duration::from_millis(200)).await;
                    let _ = this.update(cx, |this: &mut App, cx| {
                        this.status_wake = false;
                        cx.notify();
                    });
                })
                .detach();
            }
            let shown = self.status_feed.shown().cloned();
            let history: Vec<String> = self
                .status_feed
                .history()
                .iter()
                .rev()
                .map(|entry| format!("{} {}", entry.kind.icon(), entry.text))
                .collect();
            let (message, message_color, message_bold) = match &shown {
                Some(entry) if !entry.text.is_empty() => {
                    let color = match entry.kind {
                        status_line::Kind::Error => t.danger,
                        status_line::Kind::Done => t.success,
                        status_line::Kind::Info => t.text,
                    };
                    (format!("{} {}", entry.kind.icon(), entry.text), color, entry.kind != status_line::Kind::Info)
                }
                _ => (tf!("{}개", total), t.text, false),
            };
            let message_div = div()
                .id("status-message")
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .text_ellipsis()
                .text_color(message_color)
                .when(message_bold, |d| d.font_weight(FontWeight::BOLD))
                .child(message);
            let message_div = if history.is_empty() {
                message_div
            } else {
                ui_panel::with_tip(message_div, &t, format!("{}\n{}", tx("최근 알림"), history.join("\n")).into())
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(26.))
                .flex_none()
                .border_t_1()
                .border_color(t.border)
                .text_size(px(12.5))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(message_div)
                .when(self.job_control.is_some() && jobs::BUSY.load(std::sync::atomic::Ordering::SeqCst), |d| {
                    d.child(
                        div()
                            .id("job-cancel")
                            .px_2()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(t.border)
                            .cursor_pointer()
                            .hover(|s| s.bg(t.hover_bg))
                            .on_click(cx.listener(move |this, _, _, cx| this.action("job_cancel", cx)))
                            .child(tx("작업 취소")),
                    )
                })
                .when(self.settings.index_on && !self.indexing.is_scanning() && self.indexing.len() >= self.settings.index_limit, |d| {
                    d.child(div().text_color(t.danger).child(tx("(색인 한도에 닿음: 설정 → 검색에서 늘릴 수 있습니다)")))
                })
                .when(selected > 0, |d| {
                    // 선택이 그대로면 용량을 다시 합산하지 않는다.
                    let panel = &self.panels[self.active];
                    let fingerprint = panel.selected.iter().fold(0u64, |acc, &i| acc ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23));
                    let key = (self.active, panel.generation, selected, fingerprint);
                    let bytes = match self.sel_bytes_cache {
                        Some((a, g, n, f, bytes)) if (a, g, n, f) == key => bytes,
                        _ => {
                            let bytes: u64 = panel.selected.iter().filter_map(|&i| panel.entries.get(i)).filter(|e| !e.is_dir).map(|e| e.size).sum();
                            self.sel_bytes_cache = Some((key.0, key.1, key.2, key.3, bytes));
                            bytes
                        }
                    };
                    d.child(div().child(tf!("선택 {}개 · {}", selected, fmt_size(bytes))))
                })
                .when_some(self.free.1, |d, free| d.child(div().text_color(t.muted).child(tf!("남은 공간 {}", fmt_size(free)))))
                .child(
                    div()
                        .id("jobs-status")
                        .px_2()
                        .py(px(2.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(t.border)
                        .bg(if self.jobs_open { t.selected_bg } else { t.panel_bg })
                        .text_color(if self.jobs_open { t.selected_text } else { t.text })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover_bg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.action("jobs_open", cx);
                            cx.notify();
                        }))
                        .child(if self.job_queue.is_empty() { tx("작업 기록").to_string() } else { tf!("작업 기록 · 대기 {}개", self.job_queue.len()) }),
                )
                .child(
                    div()
                        .id("basket-status")
                        .px_2()
                        .py(px(2.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(t.border)
                        .bg(if self.basket_open { t.selected_bg } else { t.panel_bg })
                        .text_color(if self.basket_open { t.selected_text } else { t.text })
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover_bg))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.action("basket_open", cx);
                            cx.notify();
                        }))
                        .child(tf!("바구니 {}개 · {}", self.settings.basket.len(), fmt_size(basket::total_size(&self.settings.basket)))),
                )
                .child(div().text_color(t.muted).child(index))
                .into_any_element()
        };

        // IME 입력 핸들러 등록용 캔버스 (보이지 않음)
        let weak = self.weak.clone();
        let focus = self.focus.clone();
        let ime_canvas = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if let Some(entity) = weak.as_ref().and_then(|w| w.upgrade()) {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                }
            },
        )
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .w(px(1.))
        .h(px(1.));

        // 패널 영역은 미리보기를 뺀 나머지다. 위쪽 메뉴(30)·검색 줄(30),
        // 아래 상태 줄(26), 안쪽 여백(16)을 빼면 패널 영역 높이가 된다.
        let preview_right = self.settings.preview && !matches!(self.settings.preview_side.as_str(), "off" | "bottom");
        let preview_bottom_shown = self.settings.preview && self.settings.preview_side == "bottom";
        let area_w = f32::from(window.viewport_size().width) - 16. - if preview_right { PREVIEW_WIDTH + 8. } else { 0. };
        let area_h = f32::from(window.viewport_size().height) - MENU_H - 30. - 26. - 16. - if preview_bottom_shown { 240. } else { 0. };
        let panel_area = self.panel_area(area_w.max(0.), area_h.max(0.), cx);
        let preview_bottom = self.settings.preview_side == "bottom";
        let (preview_panel, preview_panel_bottom) = if preview_bottom {
            (None, preview_panel)
        } else {
            (preview_panel, None)
        };
        let settings_overlay = if self.show_settings {
            Some(self.render_settings(f32::from(window.viewport_size().width), f32::from(window.viewport_size().height), cx))
        } else {
            None
        };

        let path_popup = ui_panel::path_popup(self, cx);
        let view_popup = ui_panel::view_popup(self, cx);
        let welcome_overlay = self.welcome_overlay(&t, cx);

        div()
            .id("root")
            // 영어·일본어·중국어는 그 언어의 글꼴을 써야 글자 모양과 간격이 맞는다.
            .when_some(ui_font(lang::current()), |d, font| d.font_family(font))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_key(event, cx)))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _: &MouseDownEvent, _, cx| {
                let a = this.active;
                this.nav(a, netjobs::Nav::Back);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _: &MouseDownEvent, _, cx| {
                let a = this.active;
                this.nav(a, netjobs::Nav::Fwd);
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if event.modifiers.control {
                    let dy = match event.delta {
                        ScrollDelta::Pixels(p) => f32::from(p.y),
                        ScrollDelta::Lines(l) => l.y,
                    };
                    if dy != 0. {
                        this.settings.zoom_view(dy > 0.);
                        this.save_settings();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some(drag) = this.panel_resize.clone() {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let pos = if drag.row { f32::from(event.position.y) } else { f32::from(event.position.x) };
                        let delta = ((pos - drag.from) / drag.total.max(1.) * 1000.).round() as i32;
                        let weights = settings::adjust_weights(&drag.weights, drag.boundary, delta);
                        if drag.row {
                            this.settings.panel_row_weights = weights;
                        } else {
                            this.settings.panel_col_weights = weights;
                        }
                    } else {
                        this.panel_resize = None;
                        this.save_settings();
                    }
                    cx.notify();
                }
                if let Some((panel, column, from, width)) = this.resizing {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.settings.col_widths[panel][column] = dragged_width(column, width, from, f32::from(event.position.x));
                    } else {
                        this.resizing = None;
                        this.save_settings();
                    }
                    cx.notify();
                }
                if this.band.is_some() {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.move_band(event.position);
                    } else {
                        this.band = None;
                        BAND_ACTIVE.store(false, Ordering::SeqCst);
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| {
                this.row_pressed = false;
                if this.resizing.take().is_some() {
                    this.save_settings();
                }
                if this.panel_resize.take().is_some() {
                    this.save_settings();
                }
                BAND_ACTIVE.store(false, Ordering::SeqCst);
                if let Some(band) = this.band.take() {
                    // 움직이지 않고 떼면 줄을 한 번 누른 것이다(이름 칸이 아닌 곳도 탐색기처럼 선택된다).
                    if !band.moved {
                        if let Some(i) = band.row {
                            this.click(band.panel, i, 1, band.mods, cx);
                        }
                    }
                    cx.notify();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(crate::settings::font_px()))
            .line_height(px(ui_panel::button_line_height()))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(MENU_H))
                    .flex_shrink_0()
                    .child(self.app_logo(&t))
                    .children(menu_bar)
                    .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
                    .when_some(self.update_badge(), |d, badge| {
                        d.child(
                            div()
                                .id("updatebadge")
                                .px_3()
                                .py_1()
                                .rounded(px(999.))
                                .bg(t.selected_bg)
                                .text_color(t.selected_text)
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.85))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.update_clicked();
                                    cx.notify();
                                }))
                                .child(badge),
                        )
                    })
                    .child(self.window_button(&t, cx, "window-minimize", WindowControlArea::Min, "\u{E921}", "최소화", false))
                    .child(self.window_button(&t, cx, "window-maximize", WindowControlArea::Max, "\u{E922}", "최대화", false))
                    .child(self.window_button(&t, cx, "window-close", WindowControlArea::Close, "\u{E8BB}", "닫기", true)),
            )
            .child(search_row)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .gap_2()
                    .p_2()
                    .overflow_hidden()
                    .child(panel_area)
                    .when_some(if preview_bottom { None } else { preview_panel }, |d, p| d.child(p)),
            )
            .when_some(if preview_bottom { preview_panel_bottom } else { None }, |d, p| d.child(p))
            .child(bottom)
            .child(ime_canvas)
            .when_some(self.band_overlay(), |d, p| d.child(p))
            .when_some(context, |d, p| d.child(p))
            .when_some(path_popup, |d, p| d.child(p))
            .when_some(view_popup, |d, p| d.child(p))
            .when_some(settings_overlay, |d, p| d.child(p))
            .when_some(search_overlay, |d, p| d.child(p))
            .when_some(tools_overlay, |d, p| d.child(p))
            .when_some(space_overlay, |d, p| d.child(p))
            .when_some(delete_dialog, |d, p| d.child(p))
            .when_some(archive_delete_dialog, |d, p| d.child(p))
            .when_some(conflict_dialog, |d, p| d.child(p))
            .when_some(input_dialog, |d, p| d.child(p))
            .when_some(self.tag_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.basket_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.jobs_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.cleanup_confirm_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.cleanup_verify_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.palette_overlay(&t, cx), |d, p| d.child(p))
            .when_some(self.manual_overlay(&t, cx), |d, p| d.child(p))
            .when_some(welcome_overlay, |d, p| d.child(p))
    }
}

impl App {
    /// 패널 경계 손잡이. 기존 간격(8px) 자리에 두고, 끌어 비율을 바꾼다.
    fn panel_boundary(
        &self,
        row: bool,
        boundary: usize,
        segment: usize,
        weights: &[u32],
        total: f32,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.panel_boundary_hover == Some((row, boundary))
            || self.panel_resize.as_ref().is_some_and(|d| d.row == row && d.boundary == boundary);
        let weights = weights.to_vec();
        let line = if row {
            div().w_full().h(px(if active { 3. } else { 1. })).bg(if active { t.accent } else { t.border })
        } else {
            div().h_full().w(px(if active { 3. } else { 1. })).bg(if active { t.accent } else { t.border })
        };
        div()
            .id(("panel-boundary", usize::from(row) * 1000 + boundary * 10 + segment))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .when(row, |d| d.h(px(8.)).w_full().cursor_row_resize())
            .when(!row, |d| d.w(px(8.)).h_full().cursor_col_resize())
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let next = hovered.then_some((row, boundary));
                if this.panel_boundary_hover != next && (next.is_some() || this.panel_boundary_hover == Some((row, boundary))) {
                    this.panel_boundary_hover = next;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.panel_resize = Some(PanelResize {
                        row,
                        boundary,
                        from: if row { f32::from(event.position.y) } else { f32::from(event.position.x) },
                        weights: weights.clone(),
                        total,
                    });
                    cx.notify();
                }),
            )
            .child(line)
            .into_any_element()
    }

    /// 설정의 배치와 비율대로 패널들을 늘어놓는다. 패널마다의 폭도 여기서 정한다.
    fn panel_area(&mut self, area_w: f32, area_h: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        let count = self.panels.len().max(1);
        let layout = settings::panel_layout_of(&self.settings.panel_layout);
        let cols = settings::layout_columns(layout, count);
        let rows = settings::layout_rows(layout, count);
        let cells = settings::layout_cells(layout, count);
        let col_weights = settings::normalize_weights(&self.settings.panel_col_weights, cols);
        let row_weights = settings::normalize_weights(&self.settings.panel_row_weights, rows);
        let col_sizes = settings::split_sizes(area_w, &col_weights, 8.);
        self.panel_widths = cells.iter().map(|cell| col_sizes[cell.col]).collect();
        let mut rendered: Vec<Option<AnyElement>> = (0..count)
            .map(|i| Some(ui_panel::render_panel(self, i, cx).into_any_element()))
            .collect();
        let col_total = (area_w - 8. * (cols - 1) as f32).max(1.);
        let row_total = (area_h - 8. * (rows - 1) as f32).max(1.);
        let mut area = div().flex_1().min_w(px(0.)).min_h(px(0.)).flex().flex_row().overflow_hidden();
        for col in 0..cols {
            if col > 0 {
                area = area.child(self.panel_boundary(false, col - 1, 0, &col_weights, col_total, &t, cx));
            }
            let mut column = div()
                .flex_grow(col_weights[col] as f32)
                .flex_basis(px(0.))
                .min_w(px(0.))
                .min_h(px(0.))
                .flex()
                .flex_col();
            let mut row = 0;
            while row < rows {
                if row > 0 {
                    // 위아래 모두 패널이 있는 열에서만 행 경계를 둔다.
                    // (3개 격자의 왼쪽 큰 패널이나 빈 칸 옆에는 경계가 없다.)
                    let above = cells.iter().any(|c| c.col == col && c.row + c.row_span == row);
                    let below = cells.iter().any(|c| c.col == col && c.row == row);
                    if above && below {
                        column = column.child(self.panel_boundary(true, row - 1, col, &row_weights, row_total, &t, cx));
                    } else {
                        column = column.child(div().h(px(8.)).flex_shrink_0());
                    }
                }
                match cells.iter().position(|c| c.col == col && c.row == row) {
                    Some(idx) => {
                        let span = cells[idx].row_span;
                        let grow: u32 = row_weights[row..row + span].iter().sum();
                        let panel = rendered[idx].take().unwrap_or_else(|| div().into_any_element());
                        column = column.child(
                            div()
                                .flex_grow(grow as f32)
                                .flex_basis(px(0.))
                                .min_h(px(0.))
                                .flex()
                                .flex_col()
                                .child(panel),
                        );
                        row += span;
                    }
                    // 패널이 없는 칸(5개·7개 격자의 마지막 칸)은 빈 자리로 둔다.
                    None => {
                        column = column.child(div().flex_grow(row_weights[row] as f32).flex_basis(px(0.)).min_h(px(0.)));
                        row += 1;
                    }
                }
            }
            area = area.child(column);
        }
        area.into_any_element()
    }
}

/// 가운데 창 뒤를 덮는 어두운 막. 뒤의 화면은 눌리지 않는다. 모든 가운데 창이 같은 막을 쓴다.
fn modal_backdrop() -> Div {
    div().absolute().top(px(0.)).left(px(0.)).size_full().occlude().bg(rgba(0x000000b3)).flex().items_center().justify_center()
}

/// 삭제처럼 되돌리기 어려운 일을 묻는 창의 위쪽 띠. 영구 삭제는 빨간 바탕으로 한눈에 띄게 한다.
fn danger_banner(t: &Theme, title: String, strong: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_4()
        .py_3()
        .text_size(px(17.))
        .font_weight(FontWeight::BOLD)
        .when(strong, |d| d.bg(rgb(0xc62f3a)).text_color(rgb(0xffffff)))
        .when(!strong, |d| d.bg(t.input_bg).text_color(t.text))
        .when(strong, |d| d.child(div().child("⚠")))
        .child(div().child(title))
}
