//! 잘린 이름에 마우스를 올리면 전체를 보이는 작은 말풍선.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

pub struct Tip {
    pub text: SharedString,
    pub bg: Rgba,
    pub fg: Rgba,
    pub border: Rgba,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .when_some(crate::ui_font(crate::lang::current()), |d, font| d.font_family(font))
            .mt(px(16.))
            .px_2()
            .py_1()
            .max_w(px(600.))
            .rounded(px(6.))
            .border_1()
            .border_color(self.border)
            .bg(self.bg)
            .text_color(self.fg)
            .text_size(px(crate::settings::font_px()))
            .child(self.text.clone())
    }
}

/// 글이 `room` 폭을 넘을 것 같은지. 한글·한자는 한 글자를 글자 크기만큼, 영문은 그 절반 남짓으로 친다.
pub fn overflows(text: &str, font: f32, room: f32) -> bool {
    let width: f32 = text.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.0 } * font).sum();
    width > room
}
