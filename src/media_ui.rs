//! 메인 미리보기·검색 오버레이·검색 창이 함께 쓰는 영상·음성 미리보기 부품.
//!
//! 표면마다 세션은 따로 두지만 컨트롤과 상태 전이는 여기 한 벌만 둔다.
//! 동시에 소리가 나지 않게 하는 일은 `media_preview`의 재생 조정자가 맡는다.

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::*;

use crate::lang::tx;
use crate::media_preview::{self, MediaKind, MediaSession};
use crate::theme::Theme;

/// 세 표면이 공유하는 재생 설정.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaSettings {
    pub autoplay: bool,
    /// 0~100.
    pub volume: u32,
    pub muted: bool,
    pub subtitles: bool,
}

impl Default for MediaSettings {
    fn default() -> Self {
        Self { autoplay: false, volume: 70, muted: false, subtitles: true }
    }
}

impl From<&crate::settings::Settings> for MediaSettings {
    fn from(settings: &crate::settings::Settings) -> Self {
        Self {
            autoplay: settings.media_autoplay,
            volume: settings.media_volume.min(100),
            muted: settings.media_muted,
            subtitles: settings.media_subtitles,
        }
    }
}

/// 컨트롤에서 바뀐 공유 설정. 표면 쪽이 저장한다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaChange {
    Volume(u32),
    Muted(bool),
    Subtitles(bool),
    /// 미리보기를 눌러 키보드 초점을 가져왔다. 검색 입력이 있으면 풀어야 한다.
    Focused,
}

type PlayerOf<T> = fn(&mut T) -> &mut MediaPlayer;
type OnChange<T> = fn(&mut T, MediaChange, &mut Window, &mut Context<T>);

/// 한 표면의 재생 상태. 고른 파일이 바뀌면 세션을 버려 즉시 멈춘다.
pub struct MediaPlayer {
    session: Option<MediaSession>,
    desired: Option<(PathBuf, MediaKind)>,
    pub focused: bool,
    ticker: u64,
    seek_handle: ScrollHandle,
    volume_handle: ScrollHandle,
    applied_volume: Option<u32>,
    applied_muted: Option<bool>,
}

impl Default for MediaPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaPlayer {
    pub fn new() -> Self {
        Self {
            session: None,
            desired: None,
            focused: false,
            ticker: 0,
            seek_handle: ScrollHandle::new(),
            volume_handle: ScrollHandle::new(),
            applied_volume: None,
            applied_muted: None,
        }
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    pub fn toggle(&self) {
        if let Some(session) = &self.session {
            session.toggle();
        }
    }

    pub fn seek_by(&self, seconds: f64) {
        if let Some(session) = &self.session {
            session.seek_by(seconds);
        }
    }

    /// 창을 닫는 중처럼 그릴 수 없을 때 세션만 버린다.
    pub fn shutdown(&mut self) {
        self.ticker += 1;
        self.desired = None;
        self.focused = false;
        self.session = None;
        self.applied_volume = None;
        self.applied_muted = None;
    }

    fn stop<T>(&mut self, window: Option<&mut Window>, cx: &mut Context<T>) {
        self.ticker += 1;
        self.desired = None;
        self.focused = false;
        self.applied_volume = None;
        self.applied_muted = None;
        if let Some(mut session) = self.session.take() {
            if let Some(frame) = session.frame.take() {
                cx.drop_image(frame, window);
            }
        }
    }

    /// 고른 파일에 맞춰 세션을 만들고 버린다. 선택되지 않은 결과의 세션은 만들지 않는다.
    pub fn sync<T: 'static>(
        &mut self,
        desired: Option<(PathBuf, MediaKind)>,
        settings: MediaSettings,
        window: &mut Window,
        cx: &mut Context<T>,
        player_of: PlayerOf<T>,
    ) {
        if self.desired == desired && (desired.is_none() || self.session.is_some()) {
            self.apply_settings(settings);
            return;
        }
        self.stop(Some(window), cx);
        let Some((path, kind)) = desired.clone() else { return };
        self.desired = desired;
        self.applied_volume = Some(settings.volume.min(100));
        self.applied_muted = Some(settings.muted);
        self.session = Some(MediaSession::start(
            path,
            kind,
            settings.autoplay,
            settings.volume.min(100) as f32 / 100.0,
            settings.muted,
        ));
        self.ticker += 1;
        let ticker = self.ticker;
        cx.spawn(async move |this, cx| {
            let mut idle_ticks = 0u32;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(33))
                    .await;
                let keep = this
                    .update(cx, |this: &mut T, cx| {
                        let player = player_of(this);
                        let keep = player.ticker == ticker && player.session.is_some();
                        if keep {
                            let playing = player
                                .session
                                .as_ref()
                                .is_some_and(|session| session.snapshot().playing);
                            idle_ticks = if playing { 0 } else { idle_ticks + 1 };
                            if playing || idle_ticks % 10 == 1 {
                                cx.notify();
                            }
                        }
                        keep
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_settings(&mut self, settings: MediaSettings) {
        let Some(session) = &self.session else { return };
        let volume = settings.volume.min(100);
        if self.applied_volume != Some(volume) {
            session.set_volume(volume as f32 / 100.0);
            self.applied_volume = Some(volume);
        }
        if self.applied_muted != Some(settings.muted) {
            session.set_muted(settings.muted);
            self.applied_muted = Some(settings.muted);
        }
    }
}

/// 미리보기 영역 안의 무대와 최소 컨트롤. 별도 창은 만들지 않는다.
#[allow(clippy::too_many_arguments)]
pub fn element<T: 'static>(
    player: &mut MediaPlayer,
    theme: &Theme,
    settings: MediaSettings,
    id_prefix: &'static str,
    stage_width: f32,
    window: &mut Window,
    cx: &mut Context<T>,
    player_of: PlayerOf<T>,
    on_change: OnChange<T>,
) -> AnyElement {
    player.apply_settings(settings);
    let Some(session) = player.session.as_mut() else {
        return div().text_color(theme.muted).child(tx("미리보기 없음")).into_any_element();
    };
    if let Some(old) = session.take_frame() {
        cx.drop_image(old, Some(window));
    }
    let snapshot = session.snapshot();
    let kind = session.kind;
    let frame = session.frame.clone();
    let (frame_w, frame_h) = (session.frame_width, session.frame_height);
    let subtitle = if settings.subtitles {
        session.subtitle_at(snapshot.position)
    } else {
        None
    };
    let has_subtitles = session.has_subtitles();
    let t = theme;
    let hover = t.hover_bg;
    let button = |slot: usize, label: String| {
        div()
            .id((id_prefix, slot))
            .px_2()
            .py(px(3.))
            .flex_none()
            .whitespace_nowrap()
            .rounded(px(6.))
            .border_1()
            .border_color(t.border)
            .bg(t.header_bg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(label)
    };
    let ratio = if snapshot.duration > 0.0 {
        (snapshot.position / snapshot.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let duration = snapshot.duration;
    let seek = div()
        .id((id_prefix, 10usize))
        .flex_1()
        .min_w(px(40.))
        .h(px(18.))
        .flex()
        .items_center()
        .cursor_pointer()
        .track_scroll(&player.seek_handle)
        .child(
            div()
                .w_full()
                .h(px(5.))
                .rounded(px(3.))
                .bg(t.border)
                .child(div().w(relative(ratio)).h_full().rounded(px(3.)).bg(t.accent)),
        )
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            if duration > 0.0 {
                let player = player_of(this);
                let bounds = player.seek_handle.bounds();
                let x = f32::from(event.position().x - bounds.left());
                let width = f32::from(bounds.size.width).max(1.0);
                if let Some(session) = &player.session {
                    session.seek(duration * f64::from((x / width).clamp(0.0, 1.0)));
                }
                player.focused = true;
                on_change(this, MediaChange::Focused, window, cx);
                cx.notify();
            }
        }));
    let volume = settings.volume.min(100);
    let volume_ratio = volume as f32 / 100.0;
    let volume_bar = div()
        .id((id_prefix, 11usize))
        .w(px(64.))
        .h(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .cursor_pointer()
        .track_scroll(&player.volume_handle)
        .child(
            div()
                .w_full()
                .h(px(5.))
                .rounded(px(3.))
                .bg(t.border)
                .child(div().w(relative(volume_ratio)).h_full().rounded(px(3.)).bg(t.accent)),
        )
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            let player = player_of(this);
            let bounds = player.volume_handle.bounds();
            let x = f32::from(event.position().x - bounds.left());
            let width = f32::from(bounds.size.width).max(1.0);
            let value = ((x / width).clamp(0.0, 1.0) * 100.0).round() as u32;
            player.applied_volume = Some(value);
            player.applied_muted = Some(false);
            if let Some(session) = &player.session {
                session.set_volume(value as f32 / 100.0);
                session.set_muted(false);
            }
            player.focused = true;
            on_change(this, MediaChange::Volume(value), window, cx);
            on_change(this, MediaChange::Focused, window, cx);
            cx.notify();
        }));

    let stage: AnyElement = if let Some(error) = &snapshot.error {
        let message = match error {
            media_preview::MediaError::Unsupported => {
                tx("이 파일은 Windows 내장 재생기로 열 수 없습니다. 코덱이 없거나 지원하지 않는 형식입니다. 전문 플레이어로 열어 보세요.")
            }
            media_preview::MediaError::Failed(_) => {
                tx("미리보기 재생에 실패했습니다. 파일이 손상됐거나 지원하지 않는 코덱일 수 있습니다. 전문 플레이어로 열어 보세요.")
            }
        };
        div()
            .w_full()
            .min_h(px(120.))
            .p_3()
            .rounded(px(8.))
            .bg(t.header_bg)
            .border_1()
            .border_color(t.border)
            .text_color(t.muted)
            .child(message)
            .into_any_element()
    } else if kind == MediaKind::Audio {
        div()
            .w_full()
            .min_h(px(120.))
            .rounded(px(8.))
            .bg(t.header_bg)
            .border_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(42.))
            .text_color(t.muted)
            .child("♪")
            .into_any_element()
    } else if let Some(frame) = frame {
        let height = if frame_w > 0 {
            (stage_width * frame_h as f32 / frame_w as f32).clamp(90.0, 240.0)
        } else {
            180.0
        };
        div()
            .w(px(stage_width))
            .h(px(height))
            .max_w_full()
            .rounded(px(8.))
            .overflow_hidden()
            .bg(t.header_bg)
            .child(img(frame).size_full())
            .into_any_element()
    } else {
        div()
            .w_full()
            .min_h(px(150.))
            .rounded(px(8.))
            .bg(t.header_bg)
            .border_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .justify_center()
            .text_color(t.muted)
            .child(tx("읽는 중…"))
            .into_any_element()
    };

    div()
        .id((id_prefix, 0usize))
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                player_of(this).focused = true;
                on_change(this, MediaChange::Focused, window, cx);
                cx.notify();
            }),
        )
        .on_mouse_down_out(cx.listener(move |this, _: &MouseDownEvent, _, _| {
            player_of(this).focused = false;
        }))
        .child(stage)
        .when(subtitle.is_some(), |d| {
            d.child(
                div()
                    .w_full()
                    .px_2()
                    .py_1()
                    .rounded(px(6.))
                    .bg(t.header_bg)
                    .border_1()
                    .border_color(t.border)
                    .text_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(subtitle.unwrap_or_default()),
            )
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(button(1, "−10".into()).on_click(cx.listener(move |this, _, window, cx| {
                    let player = player_of(this);
                    player.seek_by(-10.0);
                    player.focused = true;
                    on_change(this, MediaChange::Focused, window, cx);
                    cx.notify();
                })))
                .child(
                    button(2, if snapshot.playing { tx("일시정지").into() } else { tx("재생").into() })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let player = player_of(this);
                            player.toggle();
                            player.focused = true;
                            on_change(this, MediaChange::Focused, window, cx);
                            cx.notify();
                        })),
                )
                .child(button(3, "+10".into()).on_click(cx.listener(move |this, _, window, cx| {
                    let player = player_of(this);
                    player.seek_by(10.0);
                    player.focused = true;
                    on_change(this, MediaChange::Focused, window, cx);
                    cx.notify();
                })))
                .child(seek)
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(t.muted)
                        .child(format!(
                            "{} / {}",
                            media_preview::format_time(snapshot.position),
                            media_preview::format_time(snapshot.duration)
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    button(4, if settings.muted { tx("음소거 해제").into() } else { tx("음소거").into() })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let player = player_of(this);
                            let muted = !settings.muted;
                            player.applied_muted = Some(muted);
                            if let Some(session) = &player.session {
                                session.set_muted(muted);
                            }
                            player.focused = true;
                            on_change(this, MediaChange::Muted(muted), window, cx);
                            on_change(this, MediaChange::Focused, window, cx);
                            cx.notify();
                        })),
                )
                .child(volume_bar)
                .child(div().flex_none().text_color(t.muted).child(format!("{volume}%")))
                .when(has_subtitles, |d| {
                    d.child(
                        button(5, if settings.subtitles { tx("자막 끄기").into() } else { tx("자막 켜기").into() })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                player_of(this).focused = true;
                                on_change(this, MediaChange::Subtitles(!settings.subtitles), window, cx);
                                on_change(this, MediaChange::Focused, window, cx);
                                cx.notify();
                            })),
                    )
                }),
        )
        .into_any_element()
}
