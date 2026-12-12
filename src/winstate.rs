//! 창 위치·크기 저장. 다음 실행 때 같은 자리에 열기 위해 한 줄짜리 글로 남긴다.

/// 저장하는 창 상태. 위치는 모르면 None.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    pub pos: Option<(f32, f32)>,
    pub size: (f32, f32),
    pub maximized: bool,
}

pub const MIN_SIZE: (f32, f32) = (900.0, 600.0);

/// 모니터에서 보일 만한 위치인지.
pub fn on_screen(x: f32, y: f32) -> bool {
    (-3000.0..=8000.0).contains(&x) && (-100.0..=4000.0).contains(&y)
}

impl WindowState {
    pub fn serialize(&self) -> String {
        let (x, y) = self.pos.unwrap_or((f32::NAN, f32::NAN));
        format!(
            "{} {} {} {} {}",
            x,
            y,
            self.size.0,
            self.size.1,
            u8::from(self.maximized)
        )
    }

    /// 저장된 글을 읽는다. 깨졌거나 화면 밖으로 나갈 값이면 None (기본 위치를 쓴다).
    pub fn parse(text: &str) -> Option<Self> {
        let v: Vec<&str> = text.split_whitespace().collect();
        if v.len() != 5 {
            return None;
        }
        let f = |s: &str| s.parse::<f32>().ok();
        let (x, y, w, h) = (f(v[0])?, f(v[1])?, f(v[2])?, f(v[3])?);
        if !(w.is_finite() && h.is_finite()) || !(MIN_SIZE.0..=10000.0).contains(&w) || !(MIN_SIZE.1..=10000.0).contains(&h) {
            return None;
        }
        // 모니터를 뗀 뒤 보이지 않는 곳에 열리지 않게, 터무니없는 위치는 버린다.
        let pos = on_screen(x, y).then_some((x, y));
        Some(Self { pos, size: (w, h), maximized: v[4] == "1" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let w = WindowState { pos: Some((120.0, 80.0)), size: (1500.0, 940.0), maximized: true };
        assert_eq!(WindowState::parse(&w.serialize()), Some(w));
        let no_pos = WindowState { pos: None, size: (1000.0, 700.0), maximized: false };
        assert_eq!(WindowState::parse(&no_pos.serialize()), Some(no_pos));
    }

    #[test]
    fn garbage_and_absurd_values_are_rejected() {
        assert_eq!(WindowState::parse(""), None);
        assert_eq!(WindowState::parse("a b c d e"), None);
        assert_eq!(WindowState::parse("10 10 50 50 0"), None, "너무 작은 창");
        assert_eq!(WindowState::parse("10 10 99999 800 0"), None, "너무 큰 창");
    }

    #[test]
    fn an_offscreen_position_is_dropped_but_the_size_is_kept() {
        let w = WindowState::parse("-30000 50 1200 800 0").unwrap();
        assert_eq!(w.pos, None);
        assert_eq!(w.size, (1200.0, 800.0));
    }
}
