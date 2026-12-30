//! 검색 창: 메인 창과 따로 뜨는 파일 찾기 창.
//! 이름 조건에 종류(이미지·문서·압축 …)와 드라이브 조건을 겹쳐 걸고, 이름·경로·크기·수정한 날짜 열로 본다.
//! 찾는 일은 메인 창이 가진 색인에 맡긴다 (색인을 한 벌만 두려고).

use std::ops::Range;
use std::path::PathBuf;

use gpui::prelude::*;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Root, Theme as ComponentTheme, ThemeMode};

use crate::kinds::{self, Kind};
use crate::media_ui::{self, MediaChange, MediaPlayer, MediaSettings};
use crate::lang::tx;
use crate::preview::{self, Preview};
use crate::search::Found;
use crate::theme::Theme;
use crate::App as MainApp;

/// 한 번에 가져오는 가장 많은 개수. 넘으면 일부만 보인다고 알려 준다.
const LIMIT: usize = 2_000;
/// 글을 치는 동안 매 글자마다 찾지 않게 기다리는 시간.
const DEBOUNCE_MS: u64 = 120;
const ROW_H: f32 = 26.;

/// 미리보기 칸의 상태.
enum Slot {
    Empty,
    Loading,
    Ready(Preview),
}

/// 열려 있는 검색 창 (하나만 둔다).
#[derive(Default)]
struct Opened(Option<(AnyWindowHandle, WeakEntity<SearchView>)>);

impl Global for Opened {}

/// 검색 창을 연다. 이미 열려 있으면 앞으로 가져온다.
pub fn open(app: WeakEntity<MainApp>, theme: Theme, query: &str, cx: &mut App) {
    crate::editor_window::init_components(cx);
    if !cx.has_global::<Opened>() {
        cx.set_global(Opened::default());
    }
    let live = cx.global::<Opened>().0.as_ref().and_then(|(handle, view)| view.upgrade().map(|_| *handle));
    if let Some(handle) = live {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        });
        return;
    }
    // 이 창을 연 쪽이 메인 창이다. 나중에 위치를 보여 줄 때 앞으로 가져오려고 기억해 둔다.
    let main_window = cx.active_window();
    let query = query.to_string();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1360.), px(760.)), cx))),
        titlebar: Some(TitlebarOptions { title: Some(format!("{} - R.S AllDir", tx("검색 창")).into()), ..Default::default() }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let dark = theme.bg.r + theme.bg.g + theme.bg.b < 1.5;
        ComponentTheme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        let view = cx.new(|cx| SearchView::new(app, main_window, theme, &query, window, cx));
        cx.global_mut::<Opened>().0 = Some((window.window_handle(), view.downgrade()));
        window.activate_window();
        cx.new(|cx| Root::new(view, window, cx))
    })
    .detach_and_log_err(cx);
}

#[derive(Clone, Copy, PartialEq)]
enum Column {
    Name,
    Path,
    Size,
    Date,
}

impl Drop for SearchView {
    fn drop(&mut self) {
        // 검색 창이 닫히면 결과·후보가 잡았던 메모리를 돌려준다.
        crate::memtrim::trim("search-window-close");
    }
}

struct SearchView {
    app: WeakEntity<MainApp>,
    main_window: Option<AnyWindowHandle>,
    theme: Theme,
    input: Entity<InputState>,
    /// 켜 둔 종류의 비트 모음. 0이면 모든 종류.
    kinds: u8,
    /// 문서 내부 검색. 평소 꺼져 있고, 켤 때만 문서 내용을 읽는다.
    content: bool,
    saved_searches: Vec<crate::classify::SavedSearch>,
    /// 켜 둔 드라이브 글자. 비면 모든 드라이브.
    drives: Vec<char>,
    available_drives: Vec<char>,
    results: Vec<Found>,
    /// 색인에 아직 안 담긴 것이 있을 수 있다.
    scanning: bool,
    indexed: usize,
    truncated: bool,
    sort: (Column, bool),
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    note: SharedString,
    show_preview: bool,
    media_player: MediaPlayer,
    media_settings: MediaSettings,
    /// 검색어를 고치는 동안 옛 결과의 재생을 다시 시작하지 않는다.
    media_suppressed: bool,
    preview: Slot,
    doc_pane: Option<Entity<crate::docpane::DocPane>>,
    /// 늦게 끝난 옛 요청이 새 미리보기를 덮지 않게 하는 번호.
    preview_ticket: u64,
    preview_page: usize,
    preview_zoom: f32,
    preview_rotate: u8,
    preview_flip: bool,
    preview_scroll: ScrollHandle,
    preview_drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// 늦게 끝난 옛 검색이 새 결과를 덮지 않게 하는 번호.
    search_ticket: u64,
    search_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    searching: bool,
    /// 문서 내용 검색 진행 숫자(본 파일/전체).
    progress: Option<std::sync::Arc<crate::search::ContentProgress>>,
    _changes: Subscription,
    thumbs: crate::thumbs::ThumbCache,
}

impl SearchView {
    fn new(app: WeakEntity<MainApp>, main_window: Option<AnyWindowHandle>, theme: Theme, query: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tx("이름, *.pdf, ext:jpg;png")).default_value(query.to_string()));
        input.update(cx, |state, cx| state.focus(window, cx));
        let changes = cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.media_suppressed = true;
                this.media_player.shutdown();
                this.refresh_debounced(cx);
            }
        });
        let available_drives = crate::mypc::drive_roots()
            .into_iter()
            .filter_map(|d| d.chars().next())
            .map(|c| c.to_ascii_uppercase())
            .filter(|c| !matches!(c, 'A' | 'B'))
            .collect();
        let media_settings = app
            .update(cx, |app, _| MediaSettings::from(&app.settings))
            .unwrap_or_default();
        let mut view = SearchView {
            app,
            main_window,
            theme,
            input,
            kinds: 0,
            content: false,
            saved_searches: Vec::new(),
            drives: Vec::new(),
            available_drives,
            results: Vec::new(),
            scanning: false,
            indexed: 0,
            truncated: false,
            sort: (Column::Name, true),
            selected: None,
            scroll: UniformListScrollHandle::new(),
            note: SharedString::default(),
            show_preview: true,
            media_player: MediaPlayer::new(),
            media_settings,
            media_suppressed: false,
            preview: Slot::Empty,
            doc_pane: None,
            preview_ticket: 0,
            preview_page: 0,
            preview_zoom: 1.0,
            preview_rotate: 0,
            preview_flip: false,
            preview_scroll: ScrollHandle::new(),
            preview_drag: None,
            search_ticket: 0,
            search_cancel: Default::default(),
            searching: false,
            progress: None,
            _changes: changes,
            thumbs: crate::thumbs::ThumbCache::default(),
        };
        view.refresh(cx);
        view
    }

    /// 조건이 바뀔 때마다 색인에서 다시 찾는다. 찾는 일은 백그라운드에서 한다:
    /// 색인이 수십만 개라 화면 스레드에서 훑으면 글자를 칠 때마다 창이 멈췄다.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.refresh_after(0, cx);
    }

    /// 글 입력은 잠깐 기다렸다가 찾는다. 그 사이 또 치면 앞의 것은 버려진다.
    fn refresh_debounced(&mut self, cx: &mut Context<Self>) {
        self.refresh_after(DEBOUNCE_MS, cx);
    }

    fn refresh_after(&mut self, wait_ms: u64, cx: &mut Context<Self>) {
        self.media_suppressed = true;
        self.media_player.shutdown();
        self.search_ticket += 1;
        let ticket = self.search_ticket;
        // 옛 검색은 결과만 버리지 않고 색인 훑기도 멈춘다.
        self.search_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.search_cancel = Default::default();
        let cancel = self.search_cancel.clone();
        if let Ok(saved) = self.app.update(cx, |app, _| app.settings.saved_searches.clone()) {
            self.saved_searches = saved;
        }
        let text = self.input.read(cx).value().to_string();
        let (kinds, drives, content) = (self.kinds, self.drives.clone(), self.content);
        let progress = (content && !text.trim().is_empty())
            .then(|| std::sync::Arc::new(crate::search::ContentProgress::default()));
        self.progress = progress.clone();
        if content && text.trim().is_empty() {
            self.searching = false;
            self.results.clear();
            self.selected = None;
            self.preview = Slot::Empty;
            self.note = SharedString::default();
            cx.notify();
            return;
        }
        // 색인 공유본만 받아 온다. 실제 검색은 아래 백그라운드에서 한다.
        // 문서 내용 색인(캐시) 설정도 함께 받아 온다. 꺼져 있으면 매번 읽는다.
        let shared = self.app.update(cx, |app, _| (app.indexing.shared_index(), app.settings.content_index));
        let Ok((shared, content_index)) = shared else {
            self.searching = false;
            self.note = tx("메인 창이 닫혀 찾을 수 없습니다").into();
            cx.notify();
            return;
        };
        self.searching = true;
        // 진행 숫자가 화면에 반영되게 잠깐마다 다시 그린다.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let alive = this
                .update(cx, |this: &mut Self, cx| {
                    let alive = this.search_ticket == ticket && this.searching;
                    if alive {
                        cx.notify();
                    }
                    alive
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            if wait_ms > 0 {
                cx.background_executor().timer(std::time::Duration::from_millis(wait_ms)).await;
            }
            // 기다리는 사이 새 입력이 왔으면 이 검색은 시작도 하지 않는다.
            let current = this.update(cx, |this: &mut Self, _| this.search_ticket == ticket).unwrap_or(false);
            if !current {
                return;
            }
            let hits = cx
                .background_executor()
                .spawn(async move {
                    if content {
                        let candidates = {
                            let index = shared.read().unwrap_or_else(|e| e.into_inner());
                            let (candidates, total) =
                                crate::indexing::content_candidates(&index, crate::search::CONTENT_LIMIT);
                            if total > candidates.len() {
                                if let Some(p) = &progress {
                                    p.set_capped(total);
                                }
                            }
                            candidates
                        };
                        if content_index {
                            crate::content_index::search_contents_in_progress(candidates, &text, LIMIT, progress.as_deref())
                        } else {
                            crate::search::search_contents_in_progress(candidates, &text, LIMIT, progress.as_deref())
                        }
                            .into_iter()
                            .map(|h| Found { path: h.path, is_dir: h.is_dir, size: h.size, secs: h.secs, snippet: h.snippet })
                            .collect()
                    } else {
                        let index = shared.read().unwrap_or_else(|e| e.into_inner());
                        crate::indexing::search_in_cancel(&index, &text, kinds, &drives, LIMIT, Some(&cancel))
                    }
                })
                .await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                if this.search_ticket != ticket {
                    return;
                }
                this.searching = false;
                if let Ok((indexed, scanning)) = this.app.update(cx, |app, _| (app.indexing.len(), app.indexing.is_scanning())) {
                    this.indexed = indexed;
                    this.scanning = scanning;
                }
                this.truncated = hits.len() >= LIMIT;
                this.results = hits;
                this.selected = None;
                this.preview = Slot::Empty;
                this.note = SharedString::default();
                this.sort_results();
                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn sort_results(&mut self) {
        // 이름·경로 키는 항목마다 한 번만 만든다. 비교마다 소문자로 바꾸면
        // 2,000건 정렬에서 수만 번 할당하게 된다. 자연 정렬(숫자 순서)은 그대로 둔다.
        let (column, ascending) = self.sort;
        let mut decorated: Vec<((crate::NameKey, crate::NameKey), Found)> = std::mem::take(&mut self.results)
            .into_iter()
            .map(|f| {
                let name = f.path.file_name().map(|n| crate::name_key(&n.to_string_lossy())).unwrap_or_else(|| crate::name_key(""));
                let parent = if column == Column::Path {
                    f.path.parent().map(|p| crate::name_key(&p.to_string_lossy())).unwrap_or_else(|| crate::name_key(""))
                } else {
                    crate::name_key("")
                };
                ((parent, name), f)
            })
            .collect();
        decorated.sort_by(|a, b| {
            let order = match column {
                Column::Name => a.0 .1.cmp(&b.0 .1),
                Column::Path => a.0 .0.cmp(&b.0 .0).then_with(|| a.0 .1.cmp(&b.0 .1)),
                Column::Size => a.1.size.cmp(&b.1.size),
                Column::Date => a.1.secs.cmp(&b.1.secs),
            };
            if ascending { order } else { order.reverse() }
        });
        self.results = decorated.into_iter().map(|(_, f)| f).collect();
    }

    fn set_sort(&mut self, column: Column, cx: &mut Context<Self>) {
        // 크기와 날짜는 큰 값부터 보는 게 자연스럽다.
        self.sort = if self.sort.0 == column {
            (column, !self.sort.1)
        } else {
            (column, matches!(column, Column::Name | Column::Path))
        };
        self.sort_results();
        cx.notify();
    }

    fn toggle_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.kinds ^= kind.bit();
        self.refresh(cx);
    }

    fn toggle_drive(&mut self, letter: char, cx: &mut Context<Self>) {
        match self.drives.iter().position(|d| *d == letter) {
            Some(i) => {
                self.drives.remove(i);
            }
            None => self.drives.push(letter),
        }
        self.refresh(cx);
    }

    fn apply_saved(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.saved_searches.get(index).cloned() else { return };
        self.kinds = saved.kinds;
        self.content = saved.content;
        self.input.update(cx, |state, cx| state.set_value(saved.query.clone(), window, cx));
        self.refresh(cx);
    }

    fn delete_saved(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.saved_searches.len() {
            return;
        }
        self.saved_searches.remove(index);
        let saved = self.saved_searches.clone();
        let _ = self.app.update(cx, |app, _| {
            app.settings.saved_searches = saved;
            app.save_settings();
        });
        cx.notify();
    }

    fn selected_found(&self) -> Option<&Found> {
        self.selected.and_then(|i| self.results.get(i))
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.media_suppressed = false;
        self.media_player.shutdown();
        if let Ok(settings) = self.app.update(cx, |app, _| MediaSettings::from(&app.settings)) {
            self.media_settings = settings;
        }
        self.selected = Some(index.min(self.results.len().saturating_sub(1))).filter(|_| !self.results.is_empty());
        if let Some(i) = self.selected {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        self.preview_page = 0;
        self.reset_preview_view();
        self.load_preview(cx);
        cx.notify();
    }

    /// 보던 미리보기를 비우고 그림 자산을 뺀다.
    fn clear_preview(&mut self, cx: &mut Context<Self>) {
        if let Slot::Ready(preview) = std::mem::replace(&mut self.preview, Slot::Empty) {
            if let Some(path) = preview.image_path() {
                crate::release_image(cx, path);
            }
            preview.remove_temp();
        }
    }

    /// 고른 파일의 미리보기를 준비한다. 그림도 축소본을 백그라운드에서 만든다.
    fn load_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_ticket += 1;
        let ticket = self.preview_ticket;
        self.clear_preview(cx);
        let Some(found) = self.selected_found().filter(|f| !f.is_dir && self.show_preview).cloned() else {
            return;
        };
        self.preview = Slot::Loading;
        let page = self.preview_page;
        let (rotate, flip) = (self.preview_rotate, self.preview_flip);
        let path = found.path;
        cx.spawn(async move |this, cx| {
            let target = path.clone();
            let loaded = cx.background_executor().spawn(async move { preview::load_page(&target, page, rotate, flip) }).await;
            let _ = this.update(cx, |this: &mut Self, cx| {
                if this.preview_ticket == ticket {
                    this.clear_preview(cx);
                    this.preview = Slot::Ready(loaded);
                    cx.notify();
                } else {
                    loaded.remove_temp();
                }
            });
        })
        .detach();
    }

    fn reset_preview_view(&mut self) {
        self.preview_zoom = 1.0;
        self.preview_rotate = 0;
        self.preview_flip = false;
        self.preview_drag = None;
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn zoom_preview(&mut self, step: i32) {
        self.preview_zoom = preview::zoom_step(self.preview_zoom, step);
        if self.preview_zoom <= 1.0 {
            self.preview_scroll.set_offset(point(px(0.), px(0.)));
        }
    }

    /// 그림·PDF 미리보기 스크롤 칸. 왼쪽 위에 붙이고 끌어서 옮길 수 있다.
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
            .child(body)
            .into_any_element()
    }

    fn turn_page(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.preview_page = self.preview_page.saturating_add_signed(delta);
        self.load_preview(cx);
        cx.notify();
    }

    fn apply_media_change(&mut self, change: MediaChange, window: &mut Window, cx: &mut Context<Self>) {
        match change {
            MediaChange::Volume(value) => {
                self.media_settings.volume = value.min(100);
                self.media_settings.muted = false;
            }
            MediaChange::Muted(muted) => self.media_settings.muted = muted,
            MediaChange::Subtitles(on) => self.media_settings.subtitles = on,
            MediaChange::Focused => {
                // 검색 칸 초점을 풀어야 Space가 글자가 아니라 재생 조작이 된다.
                window.blur(cx);
                return;
            }
        }
        let _ = self.app.update(cx, |app, _| app.apply_media_change(change));
    }

    fn preview_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        let hover = t.hover_bg;
        let media_desired = if self.show_preview && !self.media_suppressed {
            self.selected_found()
                .filter(|found| !found.is_dir)
                .and_then(|found| crate::media_preview::kind_of(&found.path).map(|kind| (found.path.clone(), kind)))
        } else {
            None
        };
        self.media_player.sync(
            media_desired.clone(),
            self.media_settings,
            window,
            cx,
            |this: &mut SearchView| &mut this.media_player,
        );
        let body: AnyElement = if media_desired.is_some() {
            media_ui::element(
                &mut self.media_player,
                &t,
                self.media_settings,
                "search-window-media",
                376.,
                window,
                cx,
                |this: &mut SearchView| &mut this.media_player,
                |this: &mut SearchView, change, window, cx| this.apply_media_change(change, window, cx),
            )
        } else {
            match &self.preview {
                Slot::Empty => div().text_color(t.muted).child(tx("파일을 고르면 여기에 미리보기가 보입니다")).into_any_element(),
                Slot::Loading => div().text_color(t.muted).child(tx("읽는 중…")).into_any_element(),
                Slot::Ready(Preview::Image(path)) => {
                    let (w, h) = preview::display_size(path, 380., 560., self.preview_zoom);
                    let body = div().flex_none().w(px(w)).h(px(h)).child(img(path.clone()).size_full()).into_any_element();
                    self.preview_scroller("pv_img", body, cx)
                }
                Slot::Ready(Preview::Pdf(png, _, _)) => {
                    let (w, h) = preview::display_size(png, 380., 560., self.preview_zoom);
                    let body = div().flex_none().w(px(w)).h(px(h)).child(img(png.clone()).size_full()).into_any_element();
                    self.preview_scroller("pv_pdf", body, cx)
                }
                Slot::Ready(Preview::Doc(blocks)) => crate::docpane::cached_doc(&mut self.doc_pane, blocks, &t, "pv_doc", cx),
                Slot::Ready(Preview::Media(_, _)) => div().text_color(t.muted).child(tx("읽는 중…")).into_any_element(),
                Slot::Ready(Preview::Text(text)) => div().id("pv_text").size_full().overflow_y_scroll().text_sm().child(text.clone()).into_any_element(),
                Slot::Ready(Preview::None(msg)) => div().text_color(t.muted).child(msg.clone()).into_any_element(),
            }
        };
        let (pdf_page, pdf_total, zoomable, is_image) = match &self.preview {
            Slot::Ready(Preview::Pdf(_, page, total)) => (Some(*page), Some(*total), true, false),
            Slot::Ready(Preview::Image(_)) => (None, None, true, true),
            _ => (None, None, false, false),
        };
        let zoom = self.preview_zoom;
        let info = self.selected_found().map(|f| {
            let name = f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let detail = if f.is_dir { String::new() } else { format!("{} · {}", crate::fmt_size(f.size), crate::fmt_date(f.secs)) };
            let small = |id: &'static str, label: String| {
                div().id(id).px_1().flex_none().whitespace_nowrap().rounded(px(4.)).cursor_pointer().hover(move |s| s.bg(hover)).child(label)
            };
            div()
                .flex_none()
                .pb_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(tf!("미리보기 ({})", name)))
                        .when(zoomable, |d| {
                            d.child(small("pv_zoom_out", "−".into()).on_click(cx.listener(|this, _, _, cx| { this.zoom_preview(-1); cx.notify(); })))
                                .child(small("pv_zoom", format!("{}%", (zoom * 100.).round() as i32)).on_click(cx.listener(|this, _, _, cx| { this.reset_preview_view(); this.load_preview(cx); cx.notify(); })))
                                .child(small("pv_zoom_in", "+".into()).on_click(cx.listener(|this, _, _, cx| { this.zoom_preview(1); cx.notify(); })))
                                .child(crate::ui_panel::with_tip(small("pv_rotate", "⟳".into()), &t, tx("회전").into()).on_click(cx.listener(|this, _, _, cx| { this.preview_rotate = (this.preview_rotate + 1) % 4; this.preview_scroll.set_offset(point(px(0.), px(0.))); this.load_preview(cx); cx.notify(); })))
                                .when(is_image, |d| d.child(crate::ui_panel::with_tip(small("pv_flip", "⇋".into()), &t, tx("좌우 반전").into()).on_click(cx.listener(|this, _, _, cx| { this.preview_flip = !this.preview_flip; this.load_preview(cx); cx.notify(); }))))
                        })
                        .when(pdf_total.is_some_and(|total| total > 1), |d| {
                            let (page, total) = (pdf_page.unwrap_or(0), pdf_total.unwrap_or(1));
                            d.child(small("pv_prev", tx("◀ 이전").to_string()).on_click(cx.listener(|this, _, _, cx| this.turn_page(-1, cx))))
                                .child(div().flex_none().whitespace_nowrap().child(tf!("{} / {}쪽", page + 1, total)))
                                .child(small("pv_next", tx("다음 ▶").to_string()).on_click(cx.listener(|this, _, _, cx| this.turn_page(1, cx))))
                        }),
                )
                .child(div().text_color(t.muted).child(detail))
        });
        div()
            .w(px(400.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .p_2()
            .rounded(px(8.))
            .bg(t.header_bg)
            .border_1()
            .border_color(t.border)
            .overflow_hidden()
            .children(info)
            .child(div().flex_1().min_h(px(0.)).child(body))
            .into_any_element()
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let next = match self.selected {
            Some(i) => i.saturating_add_signed(delta),
            None if delta >= 0 => 0,
            None => self.results.len().saturating_sub(1),
        };
        self.select(next, cx);
    }

    /// 파일은 연결 프로그램으로, 폴더는 메인 창에서 연다.
    fn open_selected(&mut self, cx: &mut Context<Self>) {
        self.media_player.shutdown();
        let Some(found) = self.selected_found().cloned() else { return };
        if found.is_dir {
            self.show_in_main(found.path, cx);
        } else if let Err(why) = crate::fs_ops::open_path(&found.path) {
            self.note = why.into();
            cx.notify();
        }
    }

    /// 메인 창의 지금 패널을 이 폴더(파일이면 그 파일이 든 폴더)로 옮기고 앞으로 가져온다.
    fn show_in_main(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.media_player.shutdown();
        self.media_suppressed = true;
        let folder = if path.is_dir() { path } else { path.parent().map(PathBuf::from).unwrap_or(path) };
        let moved = self.app.update(cx, |app, cx| app.show_folder(folder, cx));
        if moved.is_err() {
            self.note = tx("메인 창이 닫혀 있습니다").into();
            cx.notify();
            return;
        }
        if let Some(handle) = self.main_window {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            });
        }
    }

    fn reveal_selected(&mut self) {
        if let Some(found) = self.selected_found() {
            crate::fs_ops::reveal(&found.path);
        }
    }

    fn chip(&self, id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Stateful<Div> {
        let t = &self.theme;
        let hover = t.hover_bg;
        div()
            .id(id)
            .px_3()
            .py(px(3.))
            .rounded(px(12.))
            .border_1()
            .border_color(if on { t.selected_bg } else { t.border })
            .cursor_pointer()
            .whitespace_nowrap()
            .when(on, |d| d.bg(t.selected_bg).text_color(t.selected_text))
            .when(!on, |d| d.bg(t.button_bg).hover(move |s| s.bg(hover)))
            .child(label.into())
    }

    fn header(&self, column: Column, label: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.theme;
        let hover = t.hover_bg;
        let arrow = if self.sort.0 == column { if self.sort.1 { " ▲" } else { " ▼" } } else { "" };
        div()
            .id(("column", column as usize))
            .px_2()
            .py_1()
            .cursor_pointer()
            .whitespace_nowrap()
            .overflow_hidden()
            .text_color(t.muted)
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| this.set_sort(column, cx)))
            .child(format!("{}{arrow}", tx(label)))
    }

    fn rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.theme.clone();
        let mut out = Vec::new();
        for i in range {
            let Some(found) = self.results.get(i).cloned() else { continue };
            let selected = self.selected == Some(i);
            let name = found.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let record = crate::classify::lookup(&found.path);
            let label_color = record.as_ref().filter(|r| r.label != 0).and_then(|r| crate::classify::LABEL_COLORS.get(r.label as usize).copied());
            let tags = record.map(|r| r.tags.join(", ")).unwrap_or_default();
            let name_label = if tags.is_empty() { name } else { format!("{name}  #{tags}") };
            let parent = if found.snippet.is_empty() {
                found.path.parent().map(|p| p.display().to_string()).unwrap_or_default()
            } else {
                found.snippet.clone()
            };
            let size = if found.is_dir { String::new() } else { crate::fmt_size(found.size) };
            let hover = t.hover_bg;
            let cell = |w: Option<f32>| {
                let base = div().px_2().overflow_hidden().whitespace_nowrap().text_ellipsis();
                match w {
                    Some(w) => base.w(px(w)).flex_none(),
                    None => base.flex_1().min_w(px(0.)),
                }
            };
            let video = if !found.is_dir
                && crate::media_preview::kind_of(&found.path) == Some(crate::media_preview::MediaKind::Video)
                && !crate::netjobs::is_remote(&found.path)
            {
                let key = crate::thumbs::ThumbKey::new(&found.path, found.secs, found.size, crate::thumbs::THUMB_SIZE);
                if let Some(ready) = self.thumbs.cached_video(&key) {
                    Some(ready)
                } else {
                    if self.thumbs.begin_video(&key) {
                        cx.spawn(async move |this, cx| {
                            let work = key.clone();
                            let made = cx.background_executor().spawn(async move { crate::thumbs::decode_video_thumb(&work) }).await;
                            let _ = this.update(cx, |this: &mut SearchView, cx| {
                                for path in this.thumbs.finish_video(key, made) {
                                    crate::release_image(cx, &path);
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                    None
                }
            } else {
                None
            };
            let lead: AnyElement = match video {
                Some((path, duration)) => div()
                    .relative()
                    .flex_none()
                    .w(px(42.))
                    .h(px(24.))
                    .overflow_hidden()
                    .rounded(px(4.))
                    .child(img(path).w(px(42.)).h(px(24.)))
                    .child(
                        div()
                            .absolute()
                            .right(px(1.))
                            .bottom(px(1.))
                            .px(px(2.))
                            .rounded(px(3.))
                            .bg(rgba(0x000000bb))
                            .text_color(rgb(0xffffff))
                            .text_size(px(9.5))
                            .child(crate::media_preview::format_time(duration)),
                    )
                    .into_any_element(),
                None => crate::ui_panel::icon(crate::winicons::Kind::of_path(&found.path, found.is_dir), 16.).into_any_element(),
            };
            out.push(
                div()
                    .id(("found", i))
                    .w_full()
                    .h(px(ROW_H))
                    .flex()
                    .flex_row()
                    .items_center()
                    .cursor_pointer()
                    .when(selected, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                    .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        this.select(i, cx);
                        if matches!(event, ClickEvent::Mouse(m) if m.up.click_count >= 2) {
                            this.open_selected(cx);
                        }
                    }))
                    .child(
                        cell(Some(260.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(lead)
                            .when_some(label_color, |d, color| {
                                d.child(div().w(px(9.)).h(px(9.)).flex_none().rounded_full().bg(rgb(color)))
                            })
                            .child(name_label),
                    )
                    .child(cell(None).child(parent))
                    .child(cell(Some(90.)).flex().justify_end().child(size))
                    .child(cell(Some(150.)).child(crate::fmt_date(found.secs)))
                    .into_any_element(),
            );
        }
        out
    }

    fn action_button(&self, id: &'static str, label: &'static str, enabled: bool, cx: &mut Context<Self>, run: impl Fn(&mut Self, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let t = &self.theme;
        let d = crate::ui_panel::small_button(t, id)
            .when(!enabled, |d| d.text_color(t.disabled))
            .child(tx(label));
        let d = if enabled {
            d.on_click(cx.listener(move |this, _, _, cx| run(this, cx)))
        } else {
            d
        };
        let tip: SharedString = if enabled { tx(label).into() } else { format!("{} · {}", tx(label), tx("결과를 먼저 고르세요")).into() };
        crate::ui_panel::with_tip(d, t, tip)
    }
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.clone();
        let nothing_asked = self.results.is_empty() && self.input.read(cx).value().trim().is_empty() && self.kinds == 0;

        let mut kind_row = div().flex().flex_row().flex_wrap().items_center().gap_2().child(div().w(px(60.)).text_color(t.muted).child(tx("종류")));
        kind_row = kind_row.child(
            self.chip("kind_all", tx("전체"), self.kinds == 0).on_click(cx.listener(|this, _, _, cx| {
                this.kinds = 0;
                this.refresh(cx);
            })),
        );
        for kind in kinds::ALL {
            let on = self.kinds & kind.bit() != 0;
            kind_row = kind_row.child(self.chip(("kind", kind as usize), tx(kind.label()), on).on_click(cx.listener(move |this, _, _, cx| this.toggle_kind(kind, cx))));
        }
        kind_row = kind_row.child(self.chip("content", tx("문서 내용"), self.content).on_click(cx.listener(|this, _, _, cx| {
            this.content = !this.content;
            if !this.content {
                crate::memtrim::trim("content-chip-off-window");
            }
            this.refresh(cx);
        })));

        let mut drive_row = div().flex().flex_row().flex_wrap().items_center().gap_2().child(div().w(px(60.)).text_color(t.muted).child(tx("드라이브")));
        drive_row = drive_row.child(
            self.chip("drive_all", tx("전체"), self.drives.is_empty()).on_click(cx.listener(|this, _, _, cx| {
                this.drives.clear();
                this.refresh(cx);
            })),
        );
        for letter in self.available_drives.clone() {
            let on = self.drives.contains(&letter);
            drive_row = drive_row.child(self.chip(("drive", letter as usize), format!("{letter}:"), on).on_click(cx.listener(move |this, _, _, cx| this.toggle_drive(letter, cx))));
        }

        let mut saved_row = div().flex().flex_row().flex_wrap().items_center().gap_2().child(div().w(px(60.)).text_color(t.muted).child(tx("저장 검색")));
        for (i, saved) in self.saved_searches.iter().take(24).enumerate() {
            saved_row = saved_row.child(
                self.chip(("saved", i), saved.name.clone(), false)
                    .on_click(cx.listener(move |this, _, window, cx| this.apply_saved(i, window, cx))),
            );
            saved_row = saved_row.child(
                self.chip(("saved_del", i), "✕", false)
                    .on_click(cx.listener(move |this, _, _, cx| this.delete_saved(i, cx))),
            );
        }
        if self.saved_searches.is_empty() {
            saved_row = saved_row.child(div().text_color(t.muted).child(tx("메인 검색에서 저장하면 여기에 나옵니다")));
        }
        let status = if self.content && self.input.read(cx).value().trim().is_empty() {
            tx("문서 내용에서 찾을 낱말을 입력하세요").to_string()
        } else if self.searching {
            match self.progress.as_ref().map(|p| p.snapshot()) {
                Some((done, total)) if total > 0 => {
                    format!(
                        "{}{}",
                        tf!("문서 내용 찾는 중… {} / {}개 파일", crate::format::fmt_count(done as u64), crate::format::fmt_count(total as u64)),
                        crate::search::capped_note(self.progress.as_deref())
                    )
                }
                Some(_) => tx("문서 내용 후보 모으는 중…").to_string(),
                None => tx("찾는 중…").to_string(),
            }
        } else if self.indexed == 0 && !crate::query::Query::new(&self.input.read(cx).value()).has_classify() {
            tx("색인이 꺼져 있거나 아직 비어 있습니다. 설정의 검색에서 색인을 켜세요.").to_string()
        } else if nothing_asked {
            tx("찾을 이름을 입력하거나 종류를 고르세요").to_string()
        } else if self.truncated {
            tf!("{}개 이상 (일부만 보임)", LIMIT)
        } else if self.results.is_empty() {
            format!("{}{}", tx("결과 없음"), crate::search::capped_note(self.progress.as_deref()))
        } else {
            format!("{}{}", tf!("{}개", self.results.len()), crate::search::capped_note(self.progress.as_deref()))
        };
        let scanning = if self.scanning { format!(" · {}", tx("색인을 읽는 중이라 결과가 모자랄 수 있습니다")) } else { String::new() };

        let list = uniform_list("found_list", self.results.len(), cx.processor(|this, range: Range<usize>, _, cx| this.rows(range, cx)))
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h(px(0.));
        if !self.show_preview {
            self.media_player.sync(
                None,
                self.media_settings,
                window,
                cx,
                |this: &mut SearchView| &mut this.media_player,
            );
        }
        let preview_pane = if self.show_preview { Some(self.preview_pane(window, cx)) } else { None };
        let preview_on = self.show_preview;
        let have = self.selected.is_some();

        div()
            .when_some(crate::ui_font(crate::lang::current()), |d, font| d.font_family(font))
            .size_full()
            .text_size(px(crate::settings::font_px()))
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(crate::settings::font_px()))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // 미리보기를 누른 뒤에는 Space·←/→가 재생 조작이다. 검색 칸을
                // 다시 누르면 초점이 풀려 Space가 글자 입력으로 돌아간다.
                if this.media_player.focused
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.alt
                    && !event.keystroke.modifiers.shift
                    && matches!(event.keystroke.key.as_str(), "space" | "left" | "right")
                {
                    match event.keystroke.key.as_str() {
                        "space" => this.media_player.toggle(),
                        "left" => this.media_player.seek_by(-5.0),
                        _ => this.media_player.seek_by(5.0),
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if event.keystroke.modifiers.control {
                    match event.keystroke.key.as_str() {
                        "=" | "+" | "equal" | "equals" | "plus" => this.zoom_preview(1),
                        "-" | "minus" | "underscore" => this.zoom_preview(-1),
                        "0" => { this.reset_preview_view(); this.load_preview(cx); }
                        _ => {}
                    }
                    if matches!(event.keystroke.key.as_str(), "=" | "+" | "-" | "0" | "equal" | "equals" | "plus" | "minus" | "underscore") {
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
                let handled = match event.keystroke.key.as_str() {
                    "down" => {
                        this.step(1, cx);
                        true
                    }
                    "up" => {
                        this.step(-1, cx);
                        true
                    }
                    "pagedown" => {
                        this.step(15, cx);
                        true
                    }
                    "pageup" => {
                        this.step(-15, cx);
                        true
                    }
                    "enter" => {
                        this.open_selected(cx);
                        true
                    }
                    "escape" => {
                        window.remove_window();
                        true
                    }
                    _ => false,
                };
                if handled {
                    cx.stop_propagation();
                }
            }))
            .child(Input::new(&self.input).cleanable(true))
            .child(kind_row)
            .child(drive_row)
            .child(saved_row)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .border_b_1()
                                    .border_color(t.border)
                                    .child(self.header(Column::Name, "이름", cx).w(px(260.)).flex_none())
                                    .child(self.header(Column::Path, "경로", cx).flex_1().min_w(px(0.)))
                                    .child(self.header(Column::Size, "크기", cx).w(px(90.)).flex_none().flex().justify_end())
                                    .child(self.header(Column::Date, "수정한 날짜", cx).w(px(150.)).flex_none()),
                            )
                            .child(list),
                    )
                    .children(preview_pane),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(format!("{status}{scanning} {}", self.note)))
                    .child(
                        self.action_button("act_preview", "미리보기", true, cx, |this, cx| {
                            this.show_preview = !this.show_preview;
                            if this.show_preview {
                                this.media_suppressed = false;
                            } else {
                                this.media_player.shutdown();
                            }
                            this.load_preview(cx);
                            cx.notify();
                        })
                        .when(preview_on, |d| d.bg(t.selected_bg).text_color(t.selected_text)),
                    )
                    .child(self.action_button("act_basket", "바구니에 담기", have, cx, |this, cx| {
                        if let Some(found) = this.selected_found().cloned() {
                            let item = (found.path, found.size, found.is_dir);
                            let _ = this.app.update(cx, |app, _| app.add_paths_to_basket(vec![item]));
                            this.note = tx("담기 바구니에 담았습니다").into();
                        }
                        cx.notify();
                    }))
                    .child(self.action_button("act_open", "열기", have, cx, |this, cx| this.open_selected(cx)))
                    .child(self.action_button("act_main", "메인 창에서 위치 보기", have, cx, |this, cx| {
                        if let Some(path) = this.selected_found().map(|f| f.path.clone()) {
                            this.show_in_main(path, cx);
                        }
                    }))
                    .child(self.action_button("act_reveal", "탐색기로 보기", have, cx, |this, _| this.reveal_selected())),
            )
    }
}
