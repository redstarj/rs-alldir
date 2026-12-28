//! 표시용 글자 만들기: 크기·날짜·탭 이름 등. main.rs에서 분리했다.

use crate::lang::{self, tx};
use crate::panel::Tab;
use crate::theme::Theme;
use crate::{input, mypc};
use gpui::*;

pub(crate) fn input_line(input: &input::TextInput, t: &Theme) -> AnyElement {
    let (before, selected, after) = input.parts();
    div()
        .flex()
        .flex_row()
        .whitespace_nowrap()
        .child(before)
        .child(div().bg(t.selected_bg).child(selected))
        .child(after)
        .into_any_element()
}

/// 개수에 쉼표를 넣는다: 5000 -> "5,000".
pub(crate) fn fmt_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 지난 시간: 65 -> "01:05", 3661 -> "1:01:01".
pub(crate) fn fmt_elapsed(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub(crate) fn fmt_size(size: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// 목록의 수정한 날짜: 이 PC의 시간대로 "2026-12-15 05:00".
pub(crate) fn fmt_date(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    fmt_local(secs.saturating_add_signed(utc_offset(secs)))
}

/// 시간대를 이미 더한 유닉스 초를 날짜와 시각 글로 바꾼다.
pub(crate) fn fmt_local(secs: u64) -> String {
    let (mut y, mut d) = (1970u64, secs / 86400);
    let leap = |y: u64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    while d >= 365 + leap(y) as u64 {
        d -= 365 + leap(y) as u64;
        y += 1;
    }
    let mut m = 1;
    for days in [31, 28 + leap(y) as u64, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if d < days {
            break;
        }
        d -= days;
        m += 1;
    }
    format!("{y:04}-{m:02}-{:02} {:02}:{:02}", d + 1, secs % 86400 / 3600, secs % 3600 / 60)
}

/// 그 시각에 이 PC의 시간대가 UTC와 벌어진 초 (서머타임 포함).
#[cfg(windows)]
pub(crate) fn utc_offset(secs: u64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    /// 1601년부터 1970년까지의 초.
    const EPOCH: u64 = 11_644_473_600;
    let ticks = secs.saturating_add(EPOCH).saturating_mul(10_000_000);
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc_time, mut local_time, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let converted = unsafe {
        FileTimeToSystemTime(&utc, &mut utc_time).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc_time, &mut local_time).is_ok()
            && SystemTimeToFileTime(&local_time, &mut local).is_ok()
    };
    if !converted {
        return 0;
    }
    let local = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    // SYSTEMTIME은 밀리초까지만 담으므로 초 단위로 반올림한다.
    (local as i64 - ticks as i64 + 5_000_000).div_euclid(10_000_000)
}

#[cfg(not(windows))]
pub(crate) fn utc_offset(_secs: u64) -> i64 {
    0
}

pub(crate) fn tab_label(tab: &Tab) -> String {
    if mypc::is(&tab.path) {
        return tx("내 PC").into();
    }
    if tab.archive_inner.is_some() {
        return tab
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tx("압축").into());
    }
    tab.path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| tab.path.to_string_lossy().into_owned())
}

/// 미리보기 위치 설정값의 화면 이름.
pub(crate) fn side_text(side: &str) -> &'static str {
    match side {
        "bottom" => tx("아래"),
        "off" => tx("끔"),
        _ => tx("오른쪽"),
    }
}

/// 기본 글꼴 대신 쓸 글꼴. 한국어는 기본 글꼴.
/// 영어는 한글 Windows의 기본 글꼴(맑은 고딕)이 `\`를 `₩`로 그려서 바꾼다.
pub(crate) fn ui_font(language: lang::Lang) -> Option<&'static str> {
    match language {
        lang::Lang::En => Some("Segoe UI"),
        lang::Lang::Ja => Some("Yu Gothic UI"),
        lang::Lang::Zh => Some("Microsoft YaHei UI"),
        _ => None,
    }
}


#[cfg(test)]
mod tests {
    use super::{fmt_count, fmt_elapsed};

    /// 영어 화면은 `\`가 원화 기호로 보이지 않는 글꼴을 쓴다.
    #[test]
    fn english_ui_uses_a_font_with_a_real_backslash() {
        assert_eq!(super::ui_font(crate::lang::Lang::En), Some("Segoe UI"));
        assert_eq!(super::ui_font(crate::lang::Lang::Ko), None);
    }

    #[test]
    fn sizes_use_familiar_unit_labels() {
        assert_eq!(super::fmt_size(512), "512 B");
        assert_eq!(super::fmt_size(1024), "1.0 KB");
        assert_eq!(super::fmt_size(512 * 1024 * 1024), "512.0 MB");
        assert_eq!(super::fmt_size(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(super::fmt_size(1024_u64.pow(4)), "1.0 TB");
    }

    #[test]
    fn counts_and_elapsed() {
        assert_eq!(fmt_count(200_000), "200,000");
        assert_eq!(fmt_elapsed(0), "00:00");
        assert_eq!(fmt_elapsed(65), "01:05");
        assert_eq!(fmt_elapsed(3661), "1:01:01");
    }
}
