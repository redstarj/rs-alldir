//! 패널: 탭, 도구줄, 주소창, 열 머리글, 목록. egui판(0.17)의 panel_ui와 같은 배치.

use super::*;

/// 아이콘 그림. 셸에서 못 가져오면 빈 자리만 둔다.
pub(crate) fn icon(kind: winicons::Kind, size: f32) -> AnyElement {
    match winicons::image(kind) {
        Some(image) => img(image).w(px(size)).h(px(size)).flex_shrink_0().into_any_element(),
        None => div().w(px(size)).h(px(size)).flex_shrink_0().into_any_element(),
    }
}

/// Segoe 아이콘 글꼴 그림 하나.
pub(crate) fn glyph(glyph: &'static str, color: Rgba) -> AnyElement {
    div().flex_none().font_family(winicons::FONT).text_color(color).child(glyph).into_any_element()
}


/// 드라이브 종류별 벡터 아이콘. 그림 파일 없이 도형으로 그려 테마를 따라간다.
pub(crate) fn drive_icon(t: &Theme, kind: crate::mypc::DriveKind) -> AnyElement {
    use crate::mypc::DriveKind as K;
    let (body, edge, muted) = (t.button_bg, t.border, t.muted);
    let accent = match kind {
        K::Ssd => rgb(0x1f9d8a),
        K::Hdd => rgb(0xd9912f),
        K::Usb => rgb(0x3a7bd5),
        K::Virtual => rgb(0x8a5fd6),
        K::Network => rgb(0x1b9bc4),
        K::Ram => rgb(0x3fa34d),
        _ => muted,
    };
    let bx = |x: f32, y: f32, w: f32, h: f32, bg: Rgba, bd: Rgba, r: f32| {
        div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(r)).bg(bg).border_1().border_color(bd)
    };
    let dot = |x: f32, y: f32, d: f32, bg: Rgba| bx(x, y, d, d, bg, bg, d / 2.);
    let label = |text: &'static str, x: f32, y: f32| {
        div().absolute().left(px(x)).top(px(y)).text_size(px(8.)).font_weight(FontWeight::BOLD).text_color(accent).child(text)
    };
    // 기본 몸통: 드라이브 상자 + 앞면 슬롯 + 표시등.
    let slab = |x: f32, y: f32| {
        vec![
            bx(x, y, 44., 24., body, edge, 5.).into_any_element(),
            bx(x + 5., y + 17., 22., 2., muted, muted, 1.).into_any_element(),
            dot(x + 37., y + 16., 4., accent).into_any_element(),
        ]
    };
    let parts: Vec<AnyElement> = match kind {
        K::Ssd => {
            let mut v = slab(4., 8.);
            v.push(bx(10., 12., 15., 10., body, accent, 2.).into_any_element());
            v.push(bx(13., 15., 9., 1.5, accent, accent, 1.).into_any_element());
            v.push(bx(13., 18., 9., 1.5, accent, accent, 1.).into_any_element());
            v.push(label("SSD", 29., 11.).into_any_element());
            v
        }
        K::Hdd => {
            let mut v = slab(4., 8.);
            v.push(bx(9., 11., 17., 17., body, accent, 8.5).into_any_element());
            v.push(dot(16., 18., 3., accent).into_any_element());
            v.push(bx(24., 13., 12., 2.5, accent, accent, 1.).into_any_element());
            v.push(label("HDD", 32., 20.).into_any_element());
            v
        }
        K::Usb => vec![
            bx(2., 14., 13., 11., body, muted, 2.).into_any_element(),
            dot(5., 17., 3., muted).into_any_element(),
            dot(9., 17., 3., muted).into_any_element(),
            bx(15., 11., 33., 17., body, accent, 5.).into_any_element(),
            dot(41., 17., 4., accent).into_any_element(),
            label("USB", 20., 15.).into_any_element(),
        ],
        K::Virtual => {
            let mut v = vec![bx(10., 3., 40., 22., body, accent, 5.).into_any_element()];
            v.extend(slab(2., 12.));
            v.push(label("VM", 30., 15.).into_any_element());
            v
        }
        K::Network => {
            // 일반 폴더 변형: 노란 폴더 + 오른쪽 아래 네트워크 배지(점·연결선).
            let folder = rgb(0xf2c14e);
            let folder_edge = rgb(0xc9962e);
            vec![
                bx(4., 8., 18., 8., folder, folder_edge, 3.).into_any_element(),
                bx(4., 13., 44., 24., folder, folder_edge, 4.).into_any_element(),
                bx(4., 17., 44., 3., rgb(0xf7d774), rgb(0xf7d774), 1.).into_any_element(),
                // 지구본 배지: 원 + 가로줄 + 세로 타원(좁은 둥근 상자).
                bx(32., 22., 19., 19., body, accent, 9.5).into_any_element(),
                bx(34.5, 30.75, 14., 1.5, accent, accent, 1.).into_any_element(),
                bx(38.5, 24.5, 6., 14., body, accent, 3.).into_any_element(),
            ]
        }
        K::Optical => vec![
            bx(8., 3., 34., 34., body, muted, 17.).into_any_element(),
            bx(20., 15., 10., 10., body, accent, 5.).into_any_element(),
            dot(23.5, 18.5, 3., accent).into_any_element(),
        ],
        K::Ram => {
            let mut v = vec![bx(4., 10., 44., 16., body, accent, 3.).into_any_element(), label("RAM", 18., 14.).into_any_element()];
            for i in 0..6 {
                v.push(bx(8. + i as f32 * 7., 26., 4., 5., accent, accent, 1.).into_any_element());
            }
            v
        }
        _ => slab(4., 8.),
    };
    div().relative().flex_none().w(px(52.)).h(px(40.)).children(parts).into_any_element()
}

/// 단추에 도움말을 단다.
pub(crate) fn with_tip(d: Stateful<Div>, t: &Theme, text: SharedString) -> Stateful<Div> {
    let (bg, fg, border) = (t.menu_bg, t.text, t.border);
    d.tooltip(move |_, cx| cx.new(|_| tip::Tip { text: text.clone(), bg, fg, border }).into())
}

/// 버튼 글자 한 줄이 잘리지 않는 높이. 글자 크기를 키운 설정에서도
/// 위아래 여백이 남도록 글자 크기에 맞춰 계산한다.
pub(crate) fn button_line_height() -> f32 {
    (crate::settings::font_px() + 8.).max(20.)
}

pub(crate) fn button_height() -> f32 {
    (crate::settings::font_px() + 16.).max(30.)
}

/// 버튼 안 글자. 체크 표시를 고정 폭 칸에 따로 두고 글자는 줄이지 않는다.
/// 체크가 붙었다 떨어졌다 해도 글자 자간과 시작 위치가 흔들리지 않는다.
pub(crate) fn button_label(label: impl Into<SharedString>, checked: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.))
        .flex_none()
        .whitespace_nowrap()
        .line_height(px(button_line_height()))
        .when(checked, |d| {
            d.child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .line_height(px(button_line_height()))
                    .child("✓"),
            )
        })
        .child(div().flex_none().whitespace_nowrap().line_height(px(button_line_height())).child(label.into()))
}

/// 작은 단추 (×, +, ▼ 등).
pub(crate) fn small_button(t: &Theme, id: impl Into<ElementId>) -> Stateful<Div> {
    let hover = t.hover_bg;
    div()
        .id(id)
        .min_h(px(button_height()))
        .px_3()
        .py(px(4.))
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .flex_none()
        .whitespace_nowrap()
        .line_height(px(button_line_height()))
        .rounded(px(7.))
        .bg(t.button_bg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
}

/// 도구줄의 아이콘 글꼴 단추. 꺼져 있으면 흐리게 보이고 눌리지 않는다.
fn tool(t: &Theme, id: (&'static str, usize), glyph: &'static str, enabled: bool, tip_text: SharedString) -> Stateful<Div> {
    let hover = t.hover_bg;
    let d = div()
        .id(id)
        .w(px(28.))
        .h(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .font_family(winicons::FONT)
        .text_size(px(crate::settings::font_px()))
        .text_color(if enabled { t.text } else { t.disabled })
        .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
        .child(glyph);
    with_tip(d, t, tip_text)
}

/// 주소창 ▼ 목록과 시작에 쓰는 곳: 기본 폴더, 클라우드, 드라이브.
pub(crate) fn quick_places() -> Vec<(String, PathBuf)> {
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    let mut places: Vec<(String, PathBuf)> = vec![(tx("내 PC").into(), crate::mypc::path())];
    if let Ok(onedrive) = std::env::var("OneDrive") {
        places.push(("OneDrive".into(), PathBuf::from(onedrive)));
    }
    for name in ["Dropbox", "Google Drive"] {
        places.push((name.into(), home.join(name)));
    }
    places.push((tx("홈").into(), home.clone()));
    for (label, name) in [(tx("바탕 화면"), "Desktop"), (tx("문서"), "Documents"), (tx("다운로드"), "Downloads"), (tx("사진"), "Pictures")] {
        places.push((label.into(), home.join(name)));
    }
    // "내 PC"는 실제 폴더가 아닌 센티넬 경로라 is_dir 검사에서 지우면 안 된다.
    places.retain(|(_, p)| crate::mypc::is(p) || p.is_dir());
    for root in crate::mypc::drive_roots().into_iter().filter(|d| !d.starts_with(['A', 'B'])) {
        places.push((root.trim_end_matches('\\').to_string(), PathBuf::from(root)));
    }
    places
}

/// 여기에 파일을 끌어다 놓으면 `dest` 폴더로 들어간다. 패널 전체보다 먼저 받는다.
fn drop_target(d: Stateful<Div>, t: &Theme, dest: PathBuf, cx: &mut Context<App>) -> Stateful<Div> {
    let (over_bg, over_line) = (t.hover_bg, t.accent);
    let outside = dest.clone();
    d.drag_over::<DragPaths>(move |s, _, _, _| s.bg(over_bg).border_color(over_line))
        .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(over_bg).border_color(over_line))
        .on_drop(cx.listener(move |this, drag: &DragPaths, window, cx| {
            cx.stop_propagation();
            this.drop_drag(drag, dest.clone(), window.modifiers());
            cx.notify();
        }))
        .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
            cx.stop_propagation();
            this.transfer(paths.paths().to_vec(), outside.clone(), false);
            cx.notify();
        }))
}

/// 여기에 파일을 끌어다 놓으면 zip 안 `inner` 폴더에 넣는다 (복사).
/// 7z·암호 zip이면 넣지 않고 까닭을 상태 줄에 알린다.
fn drop_target_archive(d: Stateful<Div>, t: &Theme, zip: PathBuf, inner: String, cx: &mut Context<App>) -> Stateful<Div> {
    let (over_bg, over_line) = (t.hover_bg, t.accent);
    let outside_zip = zip.clone();
    let outside_inner = inner.clone();
    d.drag_over::<DragPaths>(move |s, _, _, _| s.bg(over_bg).border_color(over_line))
        .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(over_bg).border_color(over_line))
        .on_drop(cx.listener(move |this, drag: &DragPaths, _, cx| {
            cx.stop_propagation();
            let paths = drag.paths(this);
            if !this.opened_by_press && !paths.is_empty() {
                this.add_to_archive(paths, zip.clone(), inner.clone(), false);
            }
            this.refuse_archive_drop(drag, &zip);
            cx.notify();
        }))
        .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
            cx.stop_propagation();
            this.add_to_archive(paths.paths().to_vec(), outside_zip.clone(), outside_inner.clone(), false);
            cx.notify();
        }))
}

fn tab_bar(app: &App, idx: usize, cx: &mut Context<App>) -> impl IntoElement {
    let t = &app.theme;
    let panel = &app.panels[idx];
    let is_active = app.active == idx;
    let badge = div()
        .w(px(24.))
        .h(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .rounded(px(5.))
        .border_1()
        .border_color(if is_active { t.selected_bg } else { t.border })
        .when(is_active, |d| d.bg(t.selected_bg).text_color(t.selected_text))
        .when(!is_active, |d| d.text_color(t.muted))
        .child(format!("{}", idx + 1));
    let mut row = div().flex().flex_row().items_center().gap_1().overflow_hidden().child(badge);
    for (ti, tab) in panel.tabs.iter().enumerate() {
        let selected = ti == panel.tab;
        let hover = t.hover_bg;
        let closable = panel.tabs.len() > 1;
        let close_hover = t.hover_bg;
        row = row.child(
            div()
                .id(("tab", idx * 1000 + ti))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .h(px(24.))
                .rounded(px(6.))
                .cursor_pointer()
                .whitespace_nowrap()
                .border_b_2()
                .border_color(rgba(0x00000000))
                .when(selected, |d| d.bg(t.header_active_bg).text_color(t.text).border_color(if is_active { t.accent } else { t.border }))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active = idx;
                    this.panels[idx].tab = ti;
                    this.refresh_panel(idx);
                    cx.notify();
                }))
                .map(|d| match &tab.archive_inner {
                    Some(inner) => drop_target_archive(d, t, tab.path.clone(), inner.clone(), cx),
                    None if crate::mypc::is(&tab.path) || network::is_server_path(&tab.path) => d,
                    None => drop_target(d, t, tab.path.clone(), cx),
                })
                .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.active = idx;
                    if this.panels[idx].tabs.len() > 1 {
                        this.close_tab(idx, ti);
                    }
                    cx.notify();
                }))
                .child(icon(winicons::Kind::Folder, 16.))
                .child(tab_label(tab).chars().take(14).collect::<String>())
                // 닫기 단추는 탭 안 오른쪽. 마지막 탭은 닫을 수 없어 두지 않는다.
                .when(closable, |d| {
                    d.pr_1().child(
                        div()
                            .id(("tabx", idx * 1000 + ti))
                            .w(px(16.))
                            .h(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .hover(move |s| s.bg(close_hover))
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // 탭 누름으로 넘어가지 않게 한다.
                                cx.stop_propagation();
                                this.active = idx;
                                this.panels[idx].tab = ti;
                                this.action("close_tab", cx);
                            })),
                    )
                }),
        );
    }
    row.child(small_button(t, ("newtab", idx)).child("+").on_click(cx.listener(move |this, _, _, cx| {
        this.active = idx;
        this.action("new_tab", cx);
    })))
}

fn tool_bar(app: &App, idx: usize, cx: &mut Context<App>) -> impl IntoElement {
    let t = &app.theme;
    let panel = &app.panels[idx];
    let tab = &panel.tabs[panel.tab];
    let go = |id: &'static str, glyph: &'static str, enabled: bool, label: &'static str, reason: &'static str, cx: &mut Context<App>| {
        let tip_text: SharedString = if enabled { tx(label).into() } else { format!("{} · {}", tx(label), tx(reason)).into() };
        tool(t, (id, idx), glyph, enabled, tip_text).when(enabled, |d| {
            d.on_click(cx.listener(move |this, _, _, cx| {
                this.active = idx;
                match id {
                    "back" => this.nav(idx, netjobs::Nav::Back),
                    "fwd" => this.nav(idx, netjobs::Nav::Fwd),
                    "up" => this.nav(idx, netjobs::Nav::Up),
                    "newfolder" => this.action("new_folder", cx),
                    "view" => this.action("toggle_view", cx),
                    _ => this.refresh_panel(idx),
                }
                cx.notify();
            }))
        })
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .child(go("back", winicons::BACK, !tab.back.is_empty(), "뒤로", "이전 항목이 없습니다", cx))
        .child(go("fwd", winicons::FORWARD, !tab.fwd.is_empty(), "앞으로", "다음 항목이 없습니다", cx))
        .child(go("up", winicons::UP, panel.has_parent(), "상위 폴더", "이미 맨 위입니다", cx))
        // 새 폴더·보기 방식·새로 고침은 이 패널에 적용되므로 패널 도구줄에 둔다.
        // (검색 줄 오른쪽 끝, 미리보기 위에 있으면 미리보기 단추로 오해됐다)
        .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(t.border))
        .child(go("newfolder", winicons::NEW_FOLDER, true, "새 폴더", "", cx))
        // 보기 방식은 두 가지만 오가지 않고, 지원하는 전체를 드롭다운으로 고른다.
        .child({
            let hover = t.hover_bg;
            let glyph = if app.settings.is_grid() { winicons::PICTURES } else { winicons::LIST };
            let d = div()
                .id(("view", idx))
                .w(px(38.))
                .h(px(24.))
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(1.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(div().font_family(winicons::FONT).text_size(px(crate::settings::font_px())).child(glyph))
                .child(div().font_family(winicons::FONT).text_size(px(9.)).text_color(t.muted).child(winicons::DOWN))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let at = event.position();
                    let down = match event {
                        ClickEvent::Mouse(m) => m.down.position,
                        _ => at,
                    };
                    let closed_now = this.popup_closed.take() == Some((idx, down));
                    this.active = idx;
                    this.path_popup = None;
                    this.view_popup = match this.view_popup {
                        Some((open, _)) if open == idx => None,
                        _ if closed_now => None,
                        _ => Some((idx, at)),
                    };
                    cx.notify();
                }));
            with_tip(d, t, tx("보기 방식 바꾸기").into())
        })
        .child(go("refresh", winicons::REFRESH, true, "새로 고침", "", cx))
}

/// 한 줄: 폴더 아이콘, 주소창, ▼(즐겨찾기·폴더·드라이브).
/// 주소를 조각으로 나눈다. 조각 하나는 (이름, 누르면 갈 곳). 압축 안이면 조각 없이 글자만 보인다.
fn crumbs(panel: &Panel) -> Option<Vec<(String, PathBuf)>> {
    if panel.archive_inner().is_some() {
        return None;
    }
    let mut out = vec![(tx("내 PC").to_string(), crate::mypc::path())];
    if panel.is_mypc() {
        return Some(out);
    }
    if let Some(unc) = network::parse(&panel.path().to_string_lossy()) {
        out.extend(unc.crumbs());
        return Some(out);
    }
    let mut chain: Vec<&std::path::Path> = panel.path().ancestors().filter(|p| !p.as_os_str().is_empty()).collect();
    chain.reverse();
    for p in chain {
        let name = match p.file_name() {
            Some(n) => n.to_string_lossy().into_owned(),
            None => p.to_string_lossy().trim_end_matches('\\').to_string(),
        };
        out.push((name, p.to_path_buf()));
    }
    Some(out)
}

/// 한 줄에 다 들어가지 않으므로 뒤쪽 조각만 보인다.
const MAX_CRUMBS: usize = 5;

fn address_row(app: &App, idx: usize, cx: &mut Context<App>) -> impl IntoElement {
    let t = &app.theme;
    let panel = &app.panels[idx];
    let editing = app.input_mode == InputMode::Path && app.active == idx;
    let hover = t.hover_bg;
    let mut bar = div()
        .id(("path", idx))
        .flex_1()
        .min_w(px(0.))
        .h(px(26.))
        .px_2()
        .flex()
        .flex_row()
        .items_center()
        .rounded(px(6.))
        .bg(t.input_bg)
        .border_1()
        .border_color(if editing { t.selected_bg } else { t.border })
        .overflow_hidden()
        // 오른쪽 버튼은 즐겨찾기와 드라이브 목록.
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.active = idx;
                this.cancel_input();
                this.places = quick_places();
                // 목록 자리는 ▼ 단추 기준이라 눌린 곳에 오도록 맞춘다.
                this.path_popup = Some((idx, point(event.position.x + px(240.), event.position.y - px(14.))));
                cx.notify();
            }),
        );
    if editing {
        // 입력 중에 다른 곳을 누르면 원래 주소로 돌아간다.
        bar = bar.cursor_text().on_mouse_down_out(cx.listener(move |this, _, _, cx| {
            if this.input_mode == InputMode::Path && this.active == idx {
                this.cancel_input();
                cx.notify();
            }
        }));
        bar = bar.child(input_line(&app.input, t));
    } else {
        // 빈 곳을 누르면 주소를 고칠 수 있다.
        bar = bar.on_click(cx.listener(move |this, _, _, cx| {
            this.active = idx;
            let path = this.panels[idx].display_path();
            this.start_input(InputMode::Path, path);
            cx.notify();
        }));
        match crumbs(panel) {
            Some(all) => {
                // 좁은 패널은 끝의 두세 조각만 보인다. 앞쪽은 "…"를 누르거나 주소칸을 눌러 본다.
                let width = app.panel_width(idx);
                let keep = if width < 330. { 1 } else if width < 480. { 3 } else { MAX_CRUMBS };
                let skipped = all.len().saturating_sub(keep);
                if skipped > 0 {
                    bar = bar.child(div().text_color(t.muted).child("… ›"));
                }
                for (n, (name, target)) in all.into_iter().enumerate().skip(skipped) {
                    let last = n + 1 == panel_crumb_count(panel);
                    let folder = (!crate::mypc::is(&target) && !network::is_server_path(&target)).then(|| target.clone());
                    bar = bar.child(
                        div()
                            .id(("crumb", idx * 1000 + n))
                            .px_1()
                            .rounded(px(4.))
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .when(last, |d| d.font_weight(FontWeight::BOLD))
                            .hover(move |s| s.bg(hover))
                            .map(|d| match folder {
                                Some(folder) => drop_target(d, t, folder, cx),
                                None => d,
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // 빈 곳 누름(주소 고치기)으로 넘어가지 않게 한다.
                                cx.stop_propagation();
                                this.go_to_place(idx, target.clone());
                                cx.notify();
                            }))
                            .child(name),
                    );
                    if !last {
                        bar = bar.child(div().text_color(t.muted).child("›"));
                    }
                }
                bar = bar.child(div().flex_1().h_full());
            }
            None => {
                bar = bar.child(div().flex_1().whitespace_nowrap().overflow_hidden().text_ellipsis().child(panel.display_path()));
            }
        }
    }
    // 주소 자동 완성 목록: 입력 칸 바로 아래에 겹쳐 띄운다. ↓↑ 고르기, Tab 넣기, 누르면 그 폴더로.
    let suggestions: Option<AnyElement> = (editing && !app.suggest.items.is_empty()).then(|| {
        let rows: Vec<AnyElement> = app
            .suggest
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let chosen = app.suggest.sel == Some(i);
                let target = item.clone();
                let name = item.rsplit(['\\', '/']).next().unwrap_or(item).to_string();
                div()
                    .id(("suggest", i))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(2.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .when(!chosen, |d| d.hover(move |s| s.bg(hover)))
                    // 주소칸의 바깥 누름 처리(입력 취소)보다 먼저 받아 그 폴더로 간다.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            // 바깥 누름 처리가 먼저 입력을 닫았어도 그 폴더로 가게 모드를 다시 둔다.
                            this.active = idx;
                            this.input_mode = InputMode::Path;
                            this.input.set(target.clone());
                            this.confirm_input(cx);
                        }),
                    )
                    .child(icon(winicons::Kind::Folder, 16.))
                    .child(div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(name))
                    .into_any_element()
            })
            .collect();
        div()
            .absolute()
            .top(px(28.))
            .left(px(0.))
            .right(px(30.))
            .max_h(px(320.))
            .flex()
            .flex_col()
            .p_1()
            .rounded(px(8.))
            .shadow_lg()
            .bg(t.menu_bg)
            .border_1()
            .border_color(t.border)
            .occlude()
            .children(rows)
            .into_any_element()
    });
    div()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .children(suggestions.map(|d| deferred(d).with_priority(1)))
        .child(bar)
        .child(
            small_button(t, ("drop", idx))
                .font_family(winicons::FONT)
                .text_size(px(12.5))
                .child(winicons::DOWN)
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let at = event.position();
                    let down = match event {
                        ClickEvent::Mouse(m) => m.down.position,
                        _ => at,
                    };
                    // 같은 누름이 바깥 누름으로 이미 닫았으면 다시 열지 않는다.
                    // 앞서 다른 곳을 눌러 닫은 기록은 자리가 달라 상관없다.
                    let closed_now = this.popup_closed.take() == Some((idx, down));
                    this.active = idx;
                    this.path_popup = match this.path_popup {
                        Some((open, _)) if open == idx => None,
                        _ if closed_now => None,
                        _ => {
                            this.places = quick_places();
                            Some((idx, at))
                        }
                    };
                    cx.notify();
                })),
        )
}

fn panel_crumb_count(panel: &Panel) -> usize {
    crumbs(panel).map_or(0, |c| c.len())
}

/// ▼ 목록에 보일 최근 폴더 수.
const RECENT_IN_POPUP: usize = 5;

/// ▼ 목록: 즐겨찾기, 최근 폴더, 네트워크, 그다음 폴더와 드라이브.
pub(crate) fn path_popup(app: &App, cx: &mut Context<App>) -> Option<AnyElement> {
    let (idx, at) = app.path_popup?;
    let t = &app.theme;
    let here = app.panels.get(idx)?.path().clone();
    let hover = t.hover_bg;
    let entry = |id: (&'static str, usize), label: String, path: PathBuf, cx: &mut Context<App>| {
        let selected = path == here;
        let kind = if network::is_unc(&path) {
            winicons::Kind::Stock(9)
        } else if path.parent().is_none() {
            winicons::Kind::Drive
        } else {
            winicons::Kind::Folder
        };
        div()
            .id(id)
            .flex_1()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py(px(3.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
            .when(!selected, |d| d.hover(move |s| s.bg(hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.path_popup = None;
                this.go_to_place(idx, path.clone());
                cx.notify();
            }))
            .child(icon(kind, 16.))
            .child(label)
    };
    let mut list: Vec<AnyElement> = vec![div().px_2().text_size(px(12.5)).text_color(t.muted).child(tx("즐겨찾기")).into_any_element()];
    for (i, path) in app.settings.sorted_favorites().iter().enumerate() {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        let gone = path.clone();
        list.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(small_button(t, ("favdel", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.favorites.retain(|p| p != &gone);
                    this.save_settings();
                    cx.notify();
                })))
                .child(entry(("fav", i), name, path.clone(), cx))
                .into_any_element(),
        );
    }
    if !app.settings.favorites.contains(&here) {
        let add = here.clone();
        list.push(
            small_button(t, "favadd")
                .flex().flex_row().items_center().gap_1().child(glyph(winicons::STAR, t.folder)).child(tx("현재 폴더를 즐겨찾기에 추가"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.favorites.push(add.clone());
                    this.save_settings();
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    // 최근 연 로컬 폴더(위에서 몇 개만). 전체는 이동 > 최근 폴더에 있다.
    if !app.settings.recent_dirs.is_empty() {
        list.push(div().h(px(1.)).my_1().bg(t.border).into_any_element());
        list.push(div().px_2().text_size(px(12.5)).text_color(t.muted).child(tx("최근 폴더")).into_any_element());
        for (i, path) in app.settings.recent_dirs.iter().take(RECENT_IN_POPUP).enumerate() {
            let gone = path.clone();
            list.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(small_button(t, ("recentdel", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.recent_dirs.retain(|p| p != &gone);
                        this.save_settings();
                        cx.notify();
                    })))
                    .child(entry(("recent", i), path.display().to_string(), path.clone(), cx))
                    .into_any_element(),
            );
        }
    }
    list.push(div().h(px(1.)).my_1().bg(t.border).into_any_element());
    list.push(div().px_2().text_size(px(12.5)).text_color(t.muted).child(tx("네트워크")).into_any_element());
    if app.settings.recent_unc.is_empty() {
        list.push(div().px_2().text_size(px(12.5)).text_color(t.muted).child(tx("최근 접속한 네트워크 주소가 없습니다")).into_any_element());
    }
    for (i, addr) in app.settings.recent_unc.iter().enumerate() {
        let gone = addr.clone();
        list.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(small_button(t, ("netdel", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.recent_unc.retain(|a| a != &gone);
                    this.save_settings();
                    cx.notify();
                })))
                .child(entry(("net", i), addr.clone(), PathBuf::from(addr), cx))
                .into_any_element(),
        );
    }
    list.push(
        small_button(t, "netinput")
            .child(tx("네트워크 주소 입력…"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.path_popup = None;
                this.active = idx;
                this.start_input(InputMode::Path, r"\\");
                // `\\`는 남기고 뒤에 서버 이름을 이어 치게 한다.
                this.input.selection = None;
                cx.notify();
            }))
            .into_any_element(),
    );
    list.push(div().h(px(1.)).my_1().bg(t.border).into_any_element());
    for (i, (name, path)) in app.places.iter().enumerate() {
        list.push(div().flex().child(entry(("place", i), name.clone(), path.clone(), cx)).into_any_element());
    }
    Some(
        deferred(
            anchored().position(point(at.x - px(240.), at.y + px(14.))).snap_to_window().child(
                div()
                    .id("pathpopup")
                    .occlude()
                    .w(px(280.))
                    .max_h(px(520.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p_2()
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .rounded(px(10.))
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.path_popup = None;
                        this.popup_closed = Some((idx, event.position));
                        cx.notify();
                    }))
                    .children(list),
            ),
        )
        .into_any_element(),
    )
}

/// 보기 방식 작은 그림. 방식마다 격자·줄 모양이 달라 한눈에 구분된다.
fn view_picture(t: &Theme, mode: &str) -> AnyElement {
    let (fill, line) = (t.accent, t.muted);
    let bx = |x: f32, y: f32, w: f32, h: f32, bg: Rgba| {
        div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(1.5)).bg(bg).into_any_element()
    };
    let mut parts: Vec<AnyElement> = Vec::new();
    match mode {
        "grid_l" => {
            for (x, y) in [(1., 1.), (16., 1.), (1., 12.), (16., 12.)] {
                parts.push(bx(x, y, 12., 9., fill));
            }
        }
        "grid" => {
            for row in 0..3 {
                for col in 0..3 {
                    parts.push(bx(1. + col as f32 * 10., 1. + row as f32 * 7.5, 8., 6., fill));
                }
            }
        }
        "grid_s" => {
            for row in 0..4 {
                for col in 0..5 {
                    parts.push(bx(1. + col as f32 * 5.8, 1. + row as f32 * 5.5, 4.2, 4., fill));
                }
            }
        }
        "list" => {
            for row in 0..4 {
                let y = 2. + row as f32 * 5.5;
                parts.push(bx(1., y, 4., 3.5, fill));
                parts.push(bx(7., y + 0.5, 11., 2.5, line));
                parts.push(bx(20., y + 0.5, 8., 2.5, line));
            }
        }
        _ => {
            // 간단히: 이름만 한 줄씩.
            for row in 0..4 {
                let y = 2. + row as f32 * 5.5;
                parts.push(bx(1., y, 4., 3.5, fill));
                parts.push(bx(7., y + 0.5, 17., 2.5, line));
            }
        }
    }
    div().relative().flex_none().w(px(30.)).h(px(23.)).children(parts).into_any_element()
}

/// 보기 방식 드롭다운: 지원하는 전체 방식을 작은 그림과 함께 고른다.
pub(crate) fn view_popup(app: &App, cx: &mut Context<App>) -> Option<AnyElement> {
    let (idx, at) = app.view_popup?;
    let t = &app.theme;
    let hover = t.hover_bg;
    let modes = [("grid_l", "큰 아이콘"), ("grid", "보통 아이콘"), ("grid_s", "작은 아이콘"), ("list", "자세히"), ("simple", "간단히")];
    let mut list: Vec<AnyElement> = Vec::new();
    for (i, (mode, label)) in modes.iter().enumerate() {
        let selected = app.settings.view == *mode;
        let action = format!("view_{mode}");
        list.push(
            div()
                .id(("viewmode", i))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.view_popup = None;
                    this.active = idx;
                    this.action(&action, cx);
                    cx.notify();
                }))
                .child(view_picture(t, mode))
                .child(div().flex_1().child(tx(label)))
                .child(div().w(px(16.)).text_color(t.accent).child(if selected { "✓" } else { "" }))
                .into_any_element(),
        );
    }
    Some(
        deferred(
            anchored().position(point(at.x - px(60.), at.y + px(14.))).snap_to_window().child(
                div()
                    .id("viewpopup")
                    .occlude()
                    .w(px(210.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p_2()
                    .bg(t.menu_bg)
                    .border_1()
                    .border_color(t.border)
                    .rounded(px(10.))
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.view_popup = None;
                        this.popup_closed = Some((idx, event.position));
                        cx.notify();
                    }))
                    .children(list),
            ),
        )
        .into_any_element(),
    )
}

/// 칸 오른쪽 경계의 손잡이. 오른쪽으로 끌면 경계 왼쪽 칸이 넓어진다.
fn grip(idx: usize, column: usize, width: f32, cx: &mut Context<App>) -> impl IntoElement {
    div()
        .id(("grip", idx * 10 + column))
        .absolute()
        .right(px(-4.))
        .top(px(0.))
        .w(px(8.))
        .h_full()
        .cursor_col_resize()
        .hover(|s| s.bg(rgba(0x88888833)))
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            this.resizing = Some((idx, column, f32::from(event.position.x), width));
        }))
}

/// 열 머리글: 누르면 그 기준으로 정렬, 다시 누르면 반대 순서.
fn column_headers(app: &App, idx: usize, cx: &mut Context<App>) -> impl IntoElement {
    let t = &app.theme;
    let sort = app.panels[idx].effective_sort(&app.settings.sort).to_string();
    let w = Widths::of(app.settings.col_widths[idx]);
    let shown = columns(app.panel_width(idx), app.wanted_columns(), w);
    let head = |key: &'static str, id: &'static str, label: &'static str, cx: &mut Context<App>| {
        let mark = sort_mark(&sort, key);
        div()
            .id((id, idx))
            .w_full()
            .min_w(px(0.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .cursor_pointer()
            .text_color(if mark.is_some() { t.text } else { t.muted })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active = idx;
                this.sort_by(key);
                cx.notify();
            }))
            .child(match mark {
                Some(true) => format!("{label} ▲"),
                Some(false) => format!("{label} ▼"),
                None => label.to_string(),
            })
    };
    if app.panels[idx].is_mypc() {
        // 내 PC는 정렬하지 않는다. 같은 칸에 다른 뜻의 값이 들어간다.
        let plain = |label: &'static str| div().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(label);
        return div()
            .flex()
            .flex_row()
            .gap_2()
            .h(px(20.))
            .px(px(7.))
            .text_size(px(12.5))
            .child(div().flex_1().flex().child(plain(tx("이름"))));
    }
    let name_w = effective_name_width(app.panel_width(idx), w, shown);
    div()
        .flex()
        .flex_row()
        .gap_2()
        .h(px(20.))
        .px(px(7.))
        .text_size(px(12.5))
        .overflow_hidden()
        // 이름 머리글 칸은 아이콘 자리까지 포함해 아래 행의 이름 오른쪽 경계와 맞춘다.
        .child(div().relative().flex_none().w(px(name_w + 25.)).pl(px(25.)).child(grip(idx, 0, w.name, cx)).child(head("name", "colname", tx("이름"), cx)))
        .when(shown.date, |d| {
            let cell = head("date", "coldate", tx("수정한 날짜"), cx);
            d.child(div().relative().flex_none().w(px(w.date)).child(grip(idx, 1, w.date, cx)).child(cell))
        })
        .when(shown.kind, |d| {
            let cell = head("ext", "colkind", tx("유형"), cx);
            d.child(div().relative().flex_none().w(px(w.kind)).child(grip(idx, 2, w.kind, cx)).child(cell))
        })
        .when(shown.size, |d| {
            let cell = head("size", "colsize", tx("크기"), cx);
            d.child(div().relative().flex_none().w(px(w.size)).text_right().child(grip(idx, 3, w.size, cx)).child(cell))
        })
        .when(shown.created, |d| {
            let cell = head("created", "colcreated", tx("만든 날짜"), cx);
            d.child(div().relative().flex_none().w(px(w.created)).child(grip(idx, 4, w.created, cx)).child(cell))
        })
        .when(shown.link, |d| {
            let cell = head("link", "collink", tx("링크 대상"), cx);
            d.child(div().relative().flex_none().w(px(w.link)).child(grip(idx, 5, w.link, cx)).child(cell))
        })
        .when(shown.attrs, |d| {
            let cell = head("attrs", "colattrs", tx("파일 속성"), cx);
            d.child(div().relative().flex_none().w(px(w.attrs)).child(grip(idx, 6, w.attrs, cx)).child(cell))
        })
        .when(shown.tags, |d| {
            let cell = head("tags", "coltags", tx("태그"), cx);
            d.child(div().relative().flex_none().w(px(w.tags)).child(grip(idx, 7, w.tags, cx)).child(cell))
        })
        .child(div().flex_1().min_w(px(0.)))
}


fn flat_banner(app: &App, idx: usize, cx: &mut Context<App>) -> Option<AnyElement> {
    let panel = &app.panels[idx];
    if !panel.is_flat() {
        return None;
    }
    let t = &app.theme;
    let real = panel.entries.iter().filter(|e| !e.group_header).count();
    let (visited, found, capped) = panel
        .flat_progress
        .as_ref()
        .map(|p| p.snapshot())
        .unwrap_or((panel.flat_visited, real, panel.flat_capped));
    let loading = panel.is_loading();
    let status = if loading {
        tf!("하위 폴더 읽는 중… {}개 확인 · {}개 찾음", visited, found)
    } else if capped || panel.flat_capped {
        tf!("하위 폴더 한 목록 · {}개 표시 · 상한에 닿아 일부만 보입니다", real)
    } else {
        tf!("하위 폴더 한 목록 · {}개", real)
    };
    let chip = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<App>| {
        div()
            .id((id, idx))
            .px_2()
            .py(px(2.))
            .rounded(px(12.))
            .cursor_pointer()
            .border_1()
            .border_color(t.border)
            .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text).border_color(t.selected_bg))
            .when(!on, |d| d.hover(|s| s.bg(t.hover_bg)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active = idx;
                this.action(id, cx);
                cx.notify();
            }))
            .child(tx(label))
            .into_any_element()
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .px_2()
            .py(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(t.border)
            .bg(t.header_bg)
            .text_size(px(12.5))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(status))
                    .child(div().text_color(t.muted).child(tx("그룹")))
                    .child(chip("flat_group:", "없음", panel.flat_group.is_empty(), cx))
                    .child(chip("flat_group:date", "날짜", panel.flat_group == "date", cx))
                    .child(chip("flat_group:kind", "유형", panel.flat_group == "kind", cx))
                    .child(chip("flat_group:size", "크기", panel.flat_group == "size", cx))
                    .child(div().flex_1().min_w(px(0.)))
                    .when(loading, |d| {
                        d.child(small_button(t, ("flat-cancel", idx)).child(tx("읽기 멈추기")).on_click(cx.listener(move |this, _, _, cx| {
                            this.active = idx;
                            this.action("flat_cancel", cx);
                            cx.notify();
                        })))
                    })
                    .child(small_button(t, ("flat-close", idx)).child(tx("한 목록 끄기")).on_click(cx.listener(move |this, _, _, cx| {
                        this.active = idx;
                        this.action("flat_close", cx);
                        cx.notify();
                    }))),
            )
            .child(
                div()
                    .text_color(t.muted)
                    .child(tx("이 폴더 아래를 전부 한 목록으로 봅니다. 검색은 조건으로 찾고, 필터는 지금 목록을 이름으로 좁힙니다")),
            )
            .into_any_element(),
    )
}

pub(crate) fn render_panel(app: &mut App, idx: usize, cx: &mut Context<App>) -> impl IntoElement {
    let is_active = app.active == idx;
    let grid = app.settings.is_grid();
    let simple = app.settings.view == "simple";
    app.panels[idx].show_parent = app.settings.show_parent_row;
    let count = app.panels[idx].entries.len() + app.panels[idx].parent_offset();
    let scroll = app.panels[idx].scroll.clone();
    // 격자 기하를 패널에 적어 둔다 (방향키·네모 선택·굴리기가 같은 값을 쓴다).
    let (tile_w, _, _, thumb_h) = app.settings.tile();
    let cols = (((app.panel_width(idx) - 18.) / tile_w).floor() as usize).max(1);
    app.panels[idx].grid_mode = app.panels[idx].draws_grid(grid);
    app.panels[idx].grid_cols = cols;
    app.panels[idx].grid_tile = (tile_w, thumb_h + 44.);
    let list: AnyElement = if app.panels[idx].is_mypc() {
        // 내 PC는 줄이 적다. 전부 그리고, 폴더 / 장치 및 드라이브 / 네트워크 위치로 묶어 제목을 단다.
        let rows = app.rows(idx, 0..count, cx);
        let groups: Vec<u8> = app.panels[idx].entries.iter().map(|e| e.pc.as_ref().map_or(0, |p| p.group)).collect();
        let t = app.theme.clone();
        let mut children: Vec<AnyElement> = Vec::new();
        for (n, row) in rows.into_iter().enumerate() {
            if n == 0 || groups[n] != groups[n - 1] {
                let total = groups.iter().filter(|g| **g == groups[n]).count();
                let title = match groups[n] {
                    0 => tx("폴더"),
                    1 => tx("장치 및 드라이브"),
                    _ => tx("네트워크 위치"),
                };
                children.push(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px(px(6.))
                        .pt(px(if n == 0 { 2. } else { 12. }))
                        .pb(px(4.))
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(format!("{title} ({total})")))
                        .child(div().flex_1().h(px(1.)).bg(t.border))
                        .into_any_element(),
                );
            }
            children.push(row);
        }
        div()
            .id(("list", idx))
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            // 빈 곳 우클릭은 목록 자체에서도 받는다 (감싼 칸까지 번지지 않아도 열리게).
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_blank_menu(idx, event.position, cx);
                }),
            )
            .children(children)
            .into_any_element()
    } else if app.panels[idx].entries.is_empty() {
        // 빈 폴더: ".." 줄이 있어도 안내를 함께 보여 준다.
        // 아직 읽는 중이거나 못 읽은 폴더는 "비어 있습니다"라고 말하지 않는다.
        let t = app.theme.clone();
        let state = if app.panels[idx].is_loading() {
            EmptyState::Loading
        } else if app.panels[idx].error.is_some() {
            EmptyState::Failed
        } else {
            EmptyState::Empty
        };
        let failed = state == EmptyState::Failed;
        let (icon, title, hint): (&'static str, SharedString, SharedString) = match state {
            EmptyState::Loading => (winicons::SYNC, tx("폴더를 읽는 중…").into(), tx("항목이 많으면 잠시 걸립니다. 그동안 다른 곳으로 가도 됩니다").into()),
            EmptyState::Failed => (
                winicons::WARNING,
                app.panels[idx].error.clone().unwrap_or_default().into(),
                tx("권한을 확인한 뒤 새로 고침하거나 다른 폴더로 가세요").into(),
            ),
            EmptyState::Empty => (winicons::FOLDER, tx("이 폴더는 비어 있습니다").into(), tx("새 폴더를 만들거나 파일을 끌어다 놓으세요").into()),
        };
        let parent_row: Vec<AnyElement> = if app.panels[idx].parent_offset() > 0 { app.rows(idx, 0..1, cx) } else { Vec::new() };
        div()
            .id(("list", idx))
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            // 빈 폴더 안내 위에서도 빈 곳 메뉴가 열리게 목록 자체에서 받는다.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_blank_menu(idx, event.position, cx);
                }),
            )
            .children(parent_row)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .child(div().font_family(winicons::FONT).text_size(px(20.)).text_color(if failed { t.danger } else { t.muted }).child(icon))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(hint))
                    .when(state == EmptyState::Empty && !network::is_server_path(app.panels[idx].path()), |d| {
                        d.child(small_button(&t, ("emptynew", idx)).child(tx("새 폴더")).on_click(cx.listener(move |this, _, _, cx| {
                            this.active = idx;
                            this.action("new_folder", cx);
                            cx.notify();
                        })))
                    }),
            )
            .into_any_element()
    } else if grid {
        // 격자도 보이는 행만 만든다 (칸이 수만 개여도 마찬가지다).
        let row_count = count.div_ceil(cols);
        uniform_list(("list", idx), row_count, cx.processor(move |this: &mut App, range: Range<usize>, _, cx| this.grid_rows(idx, range, cx)))
            .track_scroll(&scroll)
            .flex_1()
            // 빈 곳 우클릭은 목록 자체에서도 받는다 (감싼 칸까지 번지지 않아도 열리게).
            // 칸(줄)의 우클릭은 전파를 멈추므로 파일 메뉴가 그대로 열린다.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_blank_menu(idx, event.position, cx);
                }),
            )
            .into_any_element()
    } else {
        // 보이는 줄만 만든다.
        uniform_list(("list", idx), count, cx.processor(move |this: &mut App, range: Range<usize>, _, cx| this.rows(idx, range, cx)))
            .track_scroll(&scroll)
            .flex_1()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.open_blank_menu(idx, event.position, cx);
                }),
            )
            .into_any_element()
    };
    let tabs = tab_bar(app, idx, cx);
    let tools = tool_bar(app, idx, cx);
    let address = address_row(app, idx, cx);
    let header = (!app.panels[idx].grid_mode && !simple).then(|| column_headers(app, idx, cx));
    let flat = flat_banner(app, idx, cx);
    let t = &app.theme;

    div()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .p_2()
        .overflow_hidden()
        .rounded(px(8.))
        .border_1()
        .border_color(if is_active { t.selected_bg } else { t.border })
        .bg(t.panel_bg)
        // 탭·도구·제목 줄 등 패널 빈 곳 어디서든 빈 곳 메뉴가 열린다 (줄·주소칸은 전파를 멈춘다).
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.open_blank_menu(idx, event.position, cx);
            }),
        )
        .on_drop(cx.listener(move |this, drag: &DragPaths, window, cx| {
            if this.panels[idx].is_mypc() || network::is_server_path(this.panels[idx].path()) {
                return;
            }
            if let Some(inner) = this.panels[idx].archive_inner().map(|x| x.to_string()) {
                let paths = drag.paths(this);
                if !this.opened_by_press && !paths.is_empty() {
                    let zip = this.panels[idx].path().clone();
                    this.add_to_archive(paths, zip, inner, false);
                }
                let zip = this.panels[idx].path().clone();
                this.refuse_archive_drop(drag, &zip);
            } else {
                let dest = this.panels[idx].path().clone();
                this.drop_drag(drag, dest, window.modifiers());
            }
            cx.notify();
        }))
        .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
            // 탐색기 등 외부에서 끌어온 파일 복사. 압축 안이면 zip에 넣는다.
            if this.panels[idx].is_mypc() || network::is_server_path(this.panels[idx].path()) {
                return;
            }
            if let Some(inner) = this.panels[idx].archive_inner().map(|x| x.to_string()) {
                let zip = this.panels[idx].path().clone();
                this.add_to_archive(paths.paths().to_vec(), zip, inner, false);
            } else {
                let dest = this.panels[idx].path().clone();
                this.transfer(paths.paths().to_vec(), dest, false);
            }
            cx.notify();
        }))
        .child(tabs)
        .child(div().flex().flex_row().items_center().gap_1().child(tools).child(div().flex_1().min_w(px(0.)).child(address)))
        .child(div().h(px(1.)).bg(t.border).flex_shrink_0())
        .children(flat)
        .children(header)
        .child(
            div()
                .id(("listwrap", idx))
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                // 빈 곳에서 끌어 여러 줄을 고른다. 줄에서 시작한 누름은 줄이 row_pressed로 알린다.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.start_band(idx, event.position, event.modifiers, None);
                        cx.notify();
                    }),
                )
                // 빈 곳의 우클릭. 줄의 우클릭은 여기까지 오지 않는다.
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.open_blank_menu(idx, event.position, cx);
                    }),
                )
                .child(list),
        )
}

impl App {
    /// 목록 빈 곳의 우클릭 메뉴를 연다 (새로 만들기·붙여넣기·정렬·도구 등).
    /// 줄의 우클릭은 줄 쪽에서 전파를 멈추므로 여기까지 오지 않는다.
    fn open_blank_menu(&mut self, idx: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.active = idx;
        self.cancel_input();
        self.open_menu = None;
        self.open_submenu = None;
        self.path_popup = None;
        self.context_blank = true;
        self.open_context_submenu = None;
        self.context_menu = Some((f32::from(at.x), f32::from(at.y)));
        cx.notify();
    }

    /// 패널의 `ti`번째 탭을 닫는다. 보고 있던 탭은 그대로 보인다.
    fn close_tab(&mut self, idx: usize, ti: usize) {
        let closed = self.panels[idx].tabs.remove(ti);
        self.remember_closed_tab(closed);
        let panel = &mut self.panels[idx];
        let was_current = panel.tab == ti;
        if panel.tab > ti {
            panel.tab -= 1;
        }
        panel.tab = panel.tab.min(panel.tabs.len() - 1);
        if was_current {
            self.refresh_panel(idx);
        }
    }

    /// 압축 안 항목을 다른 압축 파일에 놓으면 말없이 버리지 말고 까닭을 알린다.
    fn refuse_archive_drop(&mut self, drag: &DragPaths, target: &std::path::Path) {
        if !self.opened_by_press && drag.archive_drag(self).is_some_and(|d| d.zip != target) {
            self.status = tx("압축 파일끼리는 바로 옮길 수 없습니다. 풀어서 넣으세요.").into();
        }
    }

    /// 앱 안에서 끌어다 놓기. 탐색기처럼 같은 드라이브면 이동, 다른 드라이브면 복사, Ctrl은 복사, Shift는 이동.
    /// 끌던 것을 실제 폴더에 놓는다. 압축 안에서 끌었으면 그 폴더에 풀어 넣는다.
    fn drop_drag(&mut self, drag: &DragPaths, dest: PathBuf, mods: Modifiers) {
        if self.opened_by_press {
            return;
        }
        if let Some(archive_drag) = drag.archive_drag(self) {
            self.extract_drag_to(archive_drag, dest);
            return;
        }
        let paths = drag.paths(self);
        self.drop_internal(paths, dest, mods);
    }

    fn drop_internal(&mut self, paths: Vec<PathBuf>, dest: PathBuf, mods: Modifiers) {
        // 두 번 눌러 연 그 누름에서 시작한 끌기는 놓아도 옮기지 않는다.
        if self.opened_by_press || paths.is_empty() {
            return;
        }
        // 자기 자신 위에 놓았으면 할 일이 없다. 같은 폴더라도 Ctrl이면 탐색기처럼 복사본을 만든다.
        if paths.contains(&dest) {
            return;
        }
        if paths.iter().all(|p| p.parent() == Some(dest.as_path())) {
            if mods.control {
                self.transfer(paths, dest, false);
            }
            return;
        }
        let same_drive = paths[0].components().next() == dest.components().next();
        self.transfer(paths, dest, !mods.control && (mods.shift || same_drive));
    }

    pub(crate) fn go_to_place(&mut self, idx: usize, path: PathBuf) {
        if self.settings.favorites.contains(&path) {
            self.settings.record_fav_use(&path);
            self.save_settings();
        }
        self.active = idx;
        self.cancel_input();
        let (h, s) = (self.show_hidden(), self.sort());
        if network::is_unc(&path) || netjobs::is_remote(&path) {
            self.open_remote(idx, path);
        } else if crate::mypc::is(&path) || path.is_dir() {
            self.panels[idx].go(path, None, h, &s);
        } else if archive::is_archive(&path) {
            self.panels[idx].go(path, Some(String::new()), h, &s);
        } else if let Some(parent) = path.parent() {
            self.panels[idx].go(parent.to_path_buf(), None, h, &s);
        }
    }

    /// 썸네일 경로. 이미 있으면 바로, 없으면 백그라운드 디코딩을 시작하고 None.
    /// 수정시간·크기는 목록 항목이 이미 가진 값을 쓴다.
    pub(crate) fn thumb_path(&mut self, path: &PathBuf, modified: u64, size: u64, max_px: u32, cx: &mut Context<Self>) -> Option<PathBuf> {
        let key = thumbs::ThumbKey::new(path, modified, size, max_px);
        if let Some(ready) = self.thumbs.cached(&key) {
            return Some(ready);
        }
        if self.thumbs.begin(&key) {
            cx.spawn(async move |this, cx| {
                let work = key.clone();
                let made = cx.background_executor().spawn(async move { thumbs::decode_thumb(&work) }).await;
                let _ = this.update(cx, |this: &mut App, cx| {
                    let evicted = this.thumbs.finish(key, made);
                    this.retired_images.extend(evicted);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }

    pub(crate) fn video_thumb(
        &mut self,
        path: &PathBuf,
        modified: u64,
        size: u64,
        cx: &mut Context<Self>,
    ) -> Option<(PathBuf, f64)> {
        if netjobs::is_remote(path) {
            return None;
        }
        let key = thumbs::ThumbKey::new(path, modified, size, thumbs::THUMB_SIZE);
        if let Some(ready) = self.thumbs.cached_video(&key) {
            return Some(ready);
        }
        if self.thumbs.begin_video(&key) {
            cx.spawn(async move |this, cx| {
                let work = key.clone();
                let made = cx.background_executor().spawn(async move { thumbs::decode_video_thumb(&work) }).await;
                let _ = this.update(cx, |this: &mut App, cx| {
                    let evicted = this.thumbs.finish_video(key, made);
                    this.retired_images.extend(evicted);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }

    /// 격자 보기의 행들. 한 행에 `grid_cols`개의 칸이 들어간다.
    pub(crate) fn grid_rows(&mut self, idx: usize, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cols = self.panels[idx].grid_cols.max(1);
        let tile_h = self.panels[idx].grid_tile.1;
        let count = self.panels[idx].entries.len() + self.panels[idx].parent_offset();
        range
            .map(|row| {
                let start = row * cols;
                let end = (start + cols).min(count);
                let cells = if start < end { self.rows(idx, start..end, cx) } else { Vec::new() };
                div().h(px(tile_h)).flex().flex_row().items_start().children(cells).into_any_element()
            })
            .collect()
    }

    /// 목록의 줄들. 상위 폴더가 있으면 0번이 ".." 줄이다.
    pub(crate) fn rows(&mut self, idx: usize, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let grid = self.panels[idx].draws_grid(self.settings.is_grid());
        let (tile_w, tile_icon, thumb_w, thumb_h) = self.settings.tile();
        let is_active = self.active == idx;
        let t = self.theme.clone();
        let w = Widths::of(self.settings.col_widths[idx]);
        let panel_width = self.panel_width(idx);
        let mut shown = columns(panel_width, self.wanted_columns(), w);
        if self.settings.view == "simple" {
            // 간단히: 이름만 보인다.
            shown = Columns { date: false, kind: false, size: false, created: false, link: false, attrs: false, tags: false };
        }
        let name_w = effective_name_width(panel_width, w, shown);
        let offset = self.panels[idx].parent_offset();
        // 선택과 헷갈리지 않게, 마우스를 올린 줄은 가는 테두리만 그린다.
        let hover_line = Rgba { a: 0.6, ..t.selected_bg };
        if self.settings.folder_size && shown.size && !grid && self.panels[idx].archive_inner().is_none() {
            let dirs: Vec<PathBuf> = range
                .clone()
                .filter_map(|item| item.checked_sub(offset))
                .filter_map(|i| self.panels[idx].entries.get(i))
                .filter(|e| e.is_dir && e.pc.is_none())
                .map(|e| self.panels[idx].path().join(&e.name))
                .filter(|path| !netjobs::is_remote(path))
                .collect();
            self.ensure_folder_sizes(&dirs);
        }
        let mut rows = Vec::with_capacity(range.len());
        let folder = self.panels[idx].archive_inner().is_none().then(|| self.panels[idx].path().clone());
        let archive_inner = self.panels[idx].archive_inner().map(|x| x.to_string());
        let zip_path = self.panels[idx].path().clone();
        for item in range {
            if item < offset {
                // ".."에 끌어다 놓는 곳도 위로 가는 곳과 같게 맞춘다(알려진 폴더면 내 PC라 놓을 수 없다).
                let up = self.panels[idx].up_target();
                rows.push(
                    div()
                        .id(("parent", idx))
                        .when(!grid, |d| d.h(px(ROW_H)).w_full().flex().flex_row().items_center().gap_2().px(px(6.)))
                        .when(grid, |d| d.w(px(tile_w)).h(px(thumb_h + 44.)).p_2().flex().flex_col().items_center())
                        .rounded(px(4.))
                        .border_1()
                        .border_color(rgba(0))
                        .cursor_pointer()
                        .hover(move |s| s.border_color(hover_line))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active = idx;
                            this.cancel_input();
                            this.nav(idx, netjobs::Nav::Up);
                            cx.notify();
                        }))
                        .map(|d| match (&archive_inner, up) {
                            // 압축 안 상위 폴더, 맨 위면 zip이 있는 실제 폴더에 놓는다.
                            (Some(inner), _) if !inner.is_empty() => {
                                let parent = inner.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default();
                                drop_target_archive(d, &t, zip_path.clone(), parent, cx)
                            }
                            (Some(_), _) => match zip_path.parent() {
                                Some(parent) => drop_target(d, &t, parent.to_path_buf(), cx),
                                None => d,
                            },
                            (None, Some(up)) if !network::is_server_path(&up) && !crate::mypc::is(&up) => drop_target(d, &t, up, cx),
                            (None, _) => d,
                        })
                        .child(icon(winicons::Kind::Folder, 18.))
                        .child("..")
                        .into_any_element(),
                );
                continue;
            }
            let i = item - offset;
            let Some(entry) = self.panels[idx].entries.get(i).cloned() else { continue };
            if entry.group_header {
                rows.push(
                    div()
                        .id(("group", idx * 10_000_000 + i))
                        .h(px(26.))
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px(px(6.))
                        .pt(px(6.))
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(t.text).child(lang::tx_owned(&entry.name)))
                        .child(div().flex_1().h(px(1.)).bg(t.border))
                        .into_any_element(),
                );
                continue;
            }
            let (thumb, video_duration) = if grid && self.panels[idx].archive_inner().is_none() {
                let path = self.panels[idx].path().join(&entry.name);
                if thumbs::is_image(&path) {
                    (self.thumb_path(&path, entry.modified, entry.size, thumbs::THUMB_SIZE, cx), None)
                } else if media_preview::kind_of(&path) == Some(media_preview::MediaKind::Video) {
                    match self.video_thumb(&path, entry.modified, entry.size, cx) {
                        Some((path, duration)) => (Some(path), Some(duration)),
                        None => (None, None),
                    }
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };
            let full = self.panels[idx].path().join(&entry.name);
            // 폴더 크기 계산은 self를 바꾸므로 패널 빌림 전에 한다.
            let folder_size = if entry.is_dir
                && entry.pc.is_none()
                && self.settings.folder_size
                && shown.size
                && !grid
                && !netjobs::is_remote(&full)
                && self.panels[idx].archive_inner().is_none()
            {
                Some(self.folder_size_text(&full))
            } else {
                None
            };
            let panel = &self.panels[idx];
            let renaming = is_active && self.input_mode == InputMode::Rename && self.input_targets.first() == Some(&full);
            let selected = panel.selected.contains(&i);
            let cursor = panel.cursor == Some(i) && is_active;
            let pc = entry.pc.clone();
            let size_text = match &pc {
                Some(item) if item.total > 0 => fmt_size(item.total),
                Some(_) => String::new(),
                None if entry.is_dir => folder_size.clone().unwrap_or_default(),
                None => fmt_size(entry.size),
            };
            let date_text = match &pc {
                Some(item) if shown.date && item.total > 0 => fmt_size(item.free),
                Some(_) => String::new(),
                None if shown.date => fmt_date(entry.modified),
                None => String::new(),
            };
            let kind_text = match &pc {
                Some(item) => item.kind.clone(),
                None if shown.kind => winicons::type_name(&winicons::Kind::of(&entry.name, entry.is_dir)),
                None => String::new(),
            };
            let icon_kind = if let Some(item) = &pc {
                // 알려진 폴더와 드라이브는 탐색기와 같은 그 자리의 아이콘. 네트워크는 묻다가 멈출 수 있어 기본 아이콘.
                if item.group == 2 { winicons::Kind::Stock(9) } else { winicons::Kind::Path(entry.name.clone()) }
            } else if self.panels[idx].archive_inner().is_none() {
                winicons::Kind::of_path(&full, entry.is_dir)
            } else {
                winicons::Kind::of(&entry.name, entry.is_dir)
            };
            let shown_name = match &pc {
                Some(item) => item.label.clone(),
                // 확장명을 숨겨도 점으로 시작하는 이름(.gitignore)은 그대로 둔다.
                None if !self.settings.show_ext && !entry.is_dir => match entry.name.rfind('.') {
                    Some(dot) if dot > 0 => entry.name[..dot].to_string(),
                    _ => entry.name.clone(),
                },
                None => entry.name.clone(),
            };
            let middle = (entry.is_dir && self.panels[idx].archive_inner().is_none()).then(|| full.clone());
            let drop_into = (entry.is_dir && folder.is_some()).then(|| full.clone());
            let archive_drop: Option<(PathBuf, String)> = if entry.is_dir {
                archive_inner
                    .as_ref()
                    .map(|inner| (zip_path.clone(), if inner.is_empty() { entry.name.clone() } else { format!("{inner}/{}", entry.name) }))
            } else if archive_inner.is_none() && archive::is_archive(&full) {
                Some((full.clone(), String::new()))
            } else {
                None
            };
            // 고른 항목을 끌 때만 고른 것 전체를 싣는다. 경로는 끌기 시작할 때 만든다.
            let pressed = full.clone();
            let drag = DragPaths::new(
                tf!("{} {}개", entry.name, if selected { panel.selected.len() } else { 1 }),
                if panel.is_mypc() || network::is_server_path(panel.path()) {
                    None
                } else {
                    Some((idx, i, selected))
                },
            );
            let faded = if selected { t.selected_text } else { t.muted };
            let name_color = if selected {
                None
            } else {
                tools::ext_color(&self.settings.ext_colors, &entry.name, entry.is_dir).map(rgb)
            };
            let name: AnyElement = if renaming {
                div()
                    .when(grid, |d| d.flex_1())
                    .when(!grid, |d| d.flex_none().w(px(name_w)))
                    .min_w(px(0.))
                    .overflow_hidden()
                    .px_1()
                    .rounded(px(4.))
                    .bg(t.input_bg)
                    .text_color(t.text)
                    .border_1()
                    .border_color(t.accent)
                    .child(input_line(&self.input, &t))
                    .into_any_element()
            } else {
                div()
                    .when(grid, |d| d.flex_1())
                    .when(!grid, |d| d.flex_none().w(px(name_w)))
                    .min_w(px(0.))
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    // 아이콘 보기에서는 칸 폭 안에서 가운데에 두고, 넘치면 줄인다.
                    .when(grid, |d| d.w_full().justify_center())
                    .when(entry.label != 0, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .w(px(9.))
                                .h(px(9.))
                                .mr(px(5.))
                                .mt(px(5.))
                                .rounded(px(4.5))
                                .bg(rgb(classify::LABEL_COLORS[entry.label.min(6) as usize])),
                        )
                    })
                    .child({
                        let room = if grid { tile_w - 18. } else { name_w };
                        let full_name = tip::overflows(&shown_name, crate::settings::font_px(), room).then(|| SharedString::from(shown_name.clone()));
                        let (bg, fg, border) = (t.menu_bg, t.text, t.border);
                        div()
                            .id(("name", idx * 10_000_000 + i))
                            .when_some(name_color, |d, color| d.text_color(color))
                            .min_w(px(0.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, _| this.on_name_text = true))
                            .when_some(full_name, |d, text| {
                                d.tooltip(move |_, cx| cx.new(|_| tip::Tip { text: text.clone(), bg, fg, border }).into())
                            })
                            .child(shown_name.clone())
                    })
                    .into_any_element()
            };
            // 드라이브·네트워크 줄은 탐색기처럼 크게: 벡터 아이콘 + 용량 막대.
            let drive_item = pc.as_ref().filter(|item| item.group > 0).cloned();
            let drive_mid: Option<AnyElement> = drive_item.as_ref().map(|item| {
                let ratio = if item.total > 0 { 1.0 - item.free as f32 / item.total as f32 } else { 0. };
                let bar_w = (panel_width - 130.).clamp(80., 420.);
                let bar_color = if ratio >= 0.9 { t.danger } else { rgb(0x3a7bd5) };
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .overflow_hidden()
                            .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(item.label.clone()))
                            .child(div().flex_none().text_size(px(12.5)).text_color(faded).child(item.kind.clone())),
                    )
                    .when(item.total > 0, |d| {
                        d.child(
                            div()
                                .w(px(bar_w))
                                .h(px(7.))
                                .rounded(px(3.5))
                                .bg(t.border)
                                .child(div().w(px((bar_w * ratio.clamp(0., 1.)).max(2.))).h(px(7.)).rounded(px(3.5)).bg(bar_color)),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(faded)
                                .child(tf!("{total} 중 {free} 사용 가능"; total = fmt_size(item.total), free = fmt_size(item.free))),
                        )
                    })
                    .into_any_element()
            });
            let has_thumb = thumb.is_some();
            let row = div()
                .id(("entry", idx * 10_000_000 + i))
                .flex()
                .when(grid, |d| d.flex_col().w(px(tile_w)).h(px(thumb_h + 44.)).items_center().p_2().gap_1())
                .when(!grid, |d| d.flex_row().items_center().gap_2().w_full().h(px(if drive_item.is_some() { 60. } else { ROW_H })).px(px(6.)))
                .rounded(px(4.))
                .border_1()
                .border_color(if cursor && !selected { t.selected_bg } else { rgba(0) })
                .cursor_pointer()
                .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                .when(!selected, |d| d.hover(move |s| s.border_color(hover_line)))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    let (count, mods) = match event {
                        ClickEvent::Mouse(m) => (m.up.click_count, m.up.modifiers),
                        _ => (1, Modifiers::default()),
                    };
                    if this.suppress_click {
                        return;
                    }
                    // 그냥 두 번 누르기는 누를 때 이미 처리했다.
                    if this.opened_by_press || (count >= 2 && !mods.control && !mods.shift) {
                        return;
                    }
                    this.click(idx, i, count, mods, cx);
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        // 파일 이름(과 아이콘) 위에서 누른 끌기만 파일 끌어내기다.
                        // 줄의 나머지 어디서든 끌면 탐색기처럼 네모로 여러 줄을 고른다. 그냥 누르면 그 줄을 고른다.
                        let blank = !std::mem::take(&mut this.on_name_text);
                        this.suppress_click = false;
                        if blank && !renaming && !(event.click_count >= 2 && this.last_press.as_ref() == Some(&pressed)) {
                            this.row_pressed = false;
                            this.last_press = Some(pressed.clone());
                            this.opened_by_press = false;
                            this.start_band(idx, event.position, event.modifiers, Some(i));
                            this.row_pressed = true;
                            // 움직이지 않고 떼면 마우스를 뗄 때 그 줄을 누른 것으로 처리한다(바깥 누름 처리와 겹치지 않게 클릭은 무시).
                            this.suppress_click = true;
                            cx.notify();
                            return;
                        }
                        this.row_pressed = true;
                        let same = this.last_press.as_ref() == Some(&pressed);
                        this.last_press = Some(pressed.clone());
                        this.opened_by_press = press_opens(event.click_count, event.modifiers, same);
                        if this.opened_by_press {
                            this.click(idx, i, event.click_count, event.modifiers, cx);
                            cx.notify();
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.active = idx;
                        this.cancel_input();
                        this.open_menu = None;
                        if !this.panels[idx].selected.contains(&i) {
                            this.panels[idx].selected.clear();
                            this.panels[idx].selected.insert(i);
                        }
                        this.panels[idx].cursor = Some(i);
                        this.context_blank = false;
                        this.open_context_submenu = None;
                        this.context_menu = Some((f32::from(event.position.x), f32::from(event.position.y)));
                        cx.notify();
                    }),
                )
                .on_drag(drag, {
                    let app = cx.entity().downgrade();
                    move |info: &DragPaths, _position, _, cx| {
                        if crate::BAND_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) {
                            // 빈 곳에서 시작한 끌기는 파일을 끌어내지 않는다.
                            return cx.new(|_| DragPaths::empty());
                        }
                        // 여기서 처음 경로 목록을 만든다 (실제 끌기 시작 시 1회).
                        // 압축 안 항목은 실제 파일이 없어 임시 폴더에 풀어 넘긴다.
                        let (archive_drag, paths) = app
                            .upgrade()
                            .map(|entity| {
                                let app = entity.read(cx);
                                (info.archive_drag(app), info.paths(app))
                            })
                            .unwrap_or_default();
                        if let Some(archive_drag) = archive_drag {
                            crate::watch_drag_out_archive(app.clone(), archive_drag, cx);
                        } else {
                            crate::watch_drag_out(app.clone(), paths, cx);
                        }
                        cx.new(|_| info.clone())
                    }
                })
                .when_some(middle, |d, folder| {
                    d.on_mouse_down(MouseButton::Middle, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        // 가운데 버튼: 폴더를 새 탭에 열되 지금 탭에 머문다(브라우저처럼).
                        cx.stop_propagation();
                        this.panels[idx].tabs.push(Tab { path: folder.clone(), archive_inner: None, back: vec![], fwd: vec![] });
                        this.status = tx("새 탭에 열었습니다").into();
                        cx.notify();
                    }))
                })
                .map(|d| match (drop_into, archive_drop) {
                    (Some(dest), _) => drop_target(d, &t, dest, cx),
                    (_, Some((zip, inner))) => drop_target_archive(d, &t, zip, inner, cx),
                    (None, None) => d,
                })
                // 그림 미리보기도 아이콘처럼 잡고 끌면 파일 끌기다.
                .when_some(thumb, |d, tp| {
                    d.child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_shrink_0()
                            .w(px(thumb_w))
                            .h(px(thumb_h))
                            .overflow_hidden()
                            .rounded(px(6.))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, _| this.on_name_text = true))
                            .child(img(tp).w(px(thumb_w)).h(px(thumb_h)))
                            .when_some(video_duration, |d, duration| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right(px(3.))
                                        .bottom(px(3.))
                                        .px_1()
                                        .rounded(px(4.))
                                        .bg(gpui::rgba(0x000000bb))
                                        .text_color(gpui::rgb(0xffffff))
                                        .text_size(px(11.))
                                        .child(media_preview::format_time(duration)),
                                )
                            }),
                    )
                })
                .when(!has_thumb, |d| {
                    d.child(
                        div()
                            .flex_shrink_0()
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, _| this.on_name_text = true))
                            .child(match &drive_item {
                                Some(item) => drive_icon(&t, item.drive),
                                None => icon(icon_kind.clone(), if grid { tile_icon } else { 18. }),
                            }),
                    )
                })
                .child(match drive_mid {
                    Some(mid) => mid,
                    None => name,
                })
                .when(!grid && drive_item.is_none(), |d| {
                    let cell = |width: f32| div().flex_none().min_w(px(0.)).w(px(width)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.5)).text_color(faded);
                    d.when(shown.date, |d| d.child(cell(w.date).child(date_text)))
                        .when(shown.kind, |d| d.child(cell(w.kind).child(kind_text)))
                        .when(shown.size, |d| {
                            let mut size_cell = cell(w.size).id(("size", idx * 10_000_000 + i)).flex().justify_end();
                            if entry.is_dir && self.folder_size_from_index(&full) {
                                let (bg, fg, border) = (t.menu_bg, t.text, t.border);
                                let text: SharedString = tx("색인 기준 폴더 크기입니다. F5 새로고침으로 다시 계산합니다").into();
                                size_cell = size_cell.tooltip(move |_, cx| cx.new(|_| tip::Tip { text: text.clone(), bg, fg, border }).into());
                            }
                            d.child(size_cell.child(size_text))
                        })
                        .when(shown.created, |d| d.child(cell(w.created).child(if entry.created == 0 { String::new() } else { fmt_date(entry.created) })))
                        .when(shown.link, |d| d.child(cell(w.link).child(entry.link_target.clone())))
                        .when(shown.attrs, |d| d.child(cell(w.attrs).child(entry.attrs_text())))
                        .when(shown.tags, |d| d.child(cell(w.tags).child(entry.tags.clone())))
                });
            rows.push(row.into_any_element());
        }
        rows
    }
}

/// 빈 목록 자리에 무엇을 보여 줄지.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyState {
    Loading,
    Failed,
    Empty,
}
