//! 창 위치·크기 기억. 파일 형식은 0.17과 같은 `window-v1.txt`다.

use gpui::{point, px, size, Bounds, Window, WindowBounds};

use crate::winstate::{WindowState, MIN_SIZE};

fn file() -> std::path::PathBuf {
    crate::settings::settings_path().with_file_name("window-v1.txt")
}

pub fn load() -> Option<WindowState> {
    WindowState::parse(&std::fs::read_to_string(file()).ok()?)
}

pub fn save(state: WindowState) {
    let file = file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, state.serialize());
}

/// 지금 창 상태. 최대화했으면 되돌릴 크기와 함께 적는다.
pub fn of(window: &Window) -> WindowState {
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
    };
    WindowState {
        pos: Some((f32::from(bounds.origin.x), f32::from(bounds.origin.y))),
        size: (f32::from(bounds.size.width), f32::from(bounds.size.height)),
        maximized,
    }
}

/// 저장한 상태로 창을 연다. 위치를 모르면 `centered`의 위치를 쓴다.
pub fn restore(state: WindowState, centered: Bounds<gpui::Pixels>) -> WindowBounds {
    let origin = state.pos.map_or(centered.origin, |(x, y)| point(px(x), px(y)));
    let bounds = Bounds { origin, size: size(px(state.size.0), px(state.size.1)) };
    if state.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

pub fn min_size() -> gpui::Size<gpui::Pixels> {
    size(px(MIN_SIZE.0), px(MIN_SIZE.1))
}
