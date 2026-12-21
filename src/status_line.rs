//! 상태 줄 피드백: 종류(정보·완료·오류) 구분, 최근 기록, 오류 최소 표시 시간.
//!
//! 상태 문구는 앱 곳곳에서 `self.status = ...`로 갈아 끼워진다. 그래서 종류는
//! 문구를 만드는 자리에서 [`StatusLine::from`]이 글자를 보고 정한다. 네 언어
//! 문구가 모두 이 길을 지나므로, 실패·완료 낱말을 언어별로 함께 본다.
//! 기록과 오류 유지는 [`Feed`]가 맡는다. 화면 그리기가 새 문구를 발견하면
//! `push`하고, 그릴 때마다 `tick`으로 유지 시간이 지난 오류를 넘긴다.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Info,
    Done,
    Error,
}

impl Kind {
    /// 상태 줄 왼쪽에 붙는 표시. 색만으로 구분하지 않게 모양도 다르게 둔다.
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Info => "ⓘ",
            Kind::Done => "✓",
            Kind::Error => "⚠",
        }
    }
}

/// 문구의 종류를 정한다. 오류 낱말이 완료 낱말보다 먼저다
/// ("복사 완료"와 "복사 실패"가 한 문구에 섞이면 실패 쪽을 보여야 한다).
pub fn classify(text: &str) -> Kind {
    let lower = text.to_ascii_lowercase();
    const ERROR: &[&str] = &[
        // 한국어
        "실패", "오류", "못했", "못합니다", "할 수 없습니다", "없습니다", "중단되", "막혔", "거부", "필요합니다", "먼저 선택", "골라 주세요", "선택하세요", "입력하세요", "다시 하세요", "확인하세요",
        // English
        "failed", "failure", "error", "cannot", "can't", "could not", "unable", "nothing to", "select a", "select files", "enter a", "try again", "blocked", "denied",
        // 日本語
        "失敗", "エラー", "できません", "ありません", "選んでください", "入力してください", "中断",
        // 中文
        "失败", "错误", "无法", "不能", "没有可", "请选择", "请输入", "已中断",
    ];
    if ERROR.iter().any(|word| lower.contains(word)) {
        return Kind::Error;
    }
    const DONE: &[&str] = &[
        "완료", "했습니다", "됐습니다", "되었습니다", "넣었습니다", "열었습니다", "켬", "끔",
        "done", "completed", "finished", "copied", "moved", "deleted", "created",
        "完了", "しました", "できました",
        "完成", "已复制", "已移动", "已删除", "已创建", "已打开",
    ];
    if DONE.iter().any(|word| lower.contains(word)) {
        return Kind::Done;
    }
    Kind::Info
}

/// 상태 줄 문구 하나와 그 종류. `String`·`&str`에서 바로 만들 수 있어
/// 기존 `self.status = ...into()` 자리가 그대로 동작한다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusLine {
    pub text: String,
    pub kind: Kind,
}

impl StatusLine {
    pub fn new(text: String) -> StatusLine {
        let kind = classify(&text);
        StatusLine { text, kind }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

impl From<String> for StatusLine {
    fn from(text: String) -> StatusLine {
        StatusLine::new(text)
    }
}

impl From<&str> for StatusLine {
    fn from(text: &str) -> StatusLine {
        StatusLine::new(text.to_string())
    }
}

impl PartialEq<&str> for StatusLine {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl PartialEq<String> for StatusLine {
    fn eq(&self, other: &String) -> bool {
        &self.text == other
    }
}

/// 오류를 최소한 이만큼은 보여 준다. 그 사이 온 단순 정보(선택·이동 안내)는
/// 뒤로 미뤘다가 시간이 지나면 보여 준다. 완료·오류는 바로 갈아 끼운다.
pub const ERROR_HOLD: Duration = Duration::from_secs(6);
/// 상태 줄 도움말에 남길 최근 기록 수.
pub const HISTORY_LIMIT: usize = 8;

#[derive(Clone, Debug)]
struct Entry {
    line: StatusLine,
    at: Instant,
}

/// 지금 보여 줄 문구와 최근 기록. 문구가 덮어써져도 기록에는 남는다.
#[derive(Default)]
pub struct Feed {
    shown: Option<Entry>,
    pending: Option<Entry>,
    history: Vec<StatusLine>,
    /// 마지막으로 받아들인 문구. 같은 문구를 거듭 그려도 기록이 늘지 않게 한다.
    seen: String,
}

impl Feed {
    /// 새 문구가 왔으면 받아들인다. 작업 진행 숫자처럼 자주 바뀌는 문구는
    /// 부르는 쪽에서 `record`를 꺼서 기록을 채우지 않는다.
    pub fn push(&mut self, line: &StatusLine, now: Instant, record: bool) {
        if line.text == self.seen {
            return;
        }
        self.seen = line.text.clone();
        if line.is_empty() {
            return;
        }
        if record && self.history.last() != Some(line) {
            self.history.push(line.clone());
            if self.history.len() > HISTORY_LIMIT {
                self.history.remove(0);
            }
        }
        let entry = Entry { line: line.clone(), at: now };
        // 작업 진행 숫자(record=false)는 오류 유지를 건너뛰고 바로 보여 준다.
        let holding_error = record && self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.line.kind == Kind::Error && now.duration_since(shown.at) < ERROR_HOLD);
        if holding_error && line.kind == Kind::Info {
            self.pending = Some(entry);
        } else {
            self.shown = Some(entry);
            self.pending = None;
        }
    }

    /// 오류 유지 시간이 지났으면 미뤄 둔 문구를 보여 준다.
    /// 미뤄 둔 문구가 아직 기다리면 `true` (화면이 다시 그려지게 깨워야 한다).
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(pending) = self.pending.take() else { return false };
        let expired = self
            .shown
            .as_ref()
            .is_none_or(|shown| now.duration_since(shown.at) >= ERROR_HOLD);
        if expired {
            self.shown = Some(pending);
            false
        } else {
            self.pending = Some(pending);
            true
        }
    }

    pub fn shown(&self) -> Option<&StatusLine> {
        self.shown.as_ref().map(|entry| &entry.line)
    }

    pub fn history(&self) -> &[StatusLine] {
        &self.history
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_error_done_info_in_four_languages() {
        assert_eq!(classify("복사 실패: 권한 없음"), Kind::Error);
        assert_eq!(classify("붙여넣을 것이 없습니다"), Kind::Error);
        assert_eq!(classify("Copy failed: denied"), Kind::Error);
        assert_eq!(classify("コピーに失敗しました"), Kind::Error);
        assert_eq!(classify("复制失败"), Kind::Error);
        assert_eq!(classify("3개 복사 완료"), Kind::Done);
        assert_eq!(classify("새 탭에 열었습니다"), Kind::Done);
        assert_eq!(classify("Compression done: a.zip"), Kind::Done);
        assert_eq!(classify("圧縮完了: a.zip"), Kind::Done);
        assert_eq!(classify("压缩完成: a.zip"), Kind::Done);
        assert_eq!(classify("파일 a.txt · 선택 1개"), Kind::Info);
        assert_eq!(classify("복사 중… 3 / 10"), Kind::Info);
        // 실패와 완료가 섞이면 오류로 본다.
        assert_eq!(classify("2개 완료, 1개 실패"), Kind::Error);
    }

    #[test]
    fn error_is_held_while_info_waits_but_done_replaces_it() {
        let t0 = Instant::now();
        let mut feed = Feed::default();
        feed.push(&StatusLine::from("삭제 실패"), t0, true);
        feed.push(&StatusLine::from("파일 a.txt · 선택 1개"), t0 + Duration::from_secs(1), true);
        assert_eq!(feed.shown().map(|l| l.text.as_str()), Some("삭제 실패"), "오류는 최소 시간 동안 남는다");
        assert!(feed.tick(t0 + Duration::from_secs(2)), "미룬 문구가 기다리는 중");
        assert!(!feed.tick(t0 + ERROR_HOLD));
        assert_eq!(feed.shown().map(|l| l.text.as_str()), Some("파일 a.txt · 선택 1개"));

        feed.push(&StatusLine::from("열기 실패"), t0 + Duration::from_secs(10), true);
        feed.push(&StatusLine::from("복사 완료"), t0 + Duration::from_secs(11), true);
        assert_eq!(feed.shown().map(|l| l.text.as_str()), Some("복사 완료"), "완료는 오류를 바로 바꾼다");
    }

    #[test]
    fn history_keeps_overwritten_messages_without_duplicates() {
        let t0 = Instant::now();
        let mut feed = Feed::default();
        for i in 0..(HISTORY_LIMIT + 3) {
            feed.push(&StatusLine::from(format!("메시지 {i}")), t0, true);
        }
        assert_eq!(feed.history().len(), HISTORY_LIMIT);
        assert_eq!(feed.history().last().map(|l| l.text.as_str()), Some("메시지 10"));
        // 같은 문구를 다시 그려도 기록이 늘지 않는다.
        feed.push(&StatusLine::from("메시지 10"), t0, true);
        assert_eq!(feed.history().len(), HISTORY_LIMIT);
        // 기록을 끈 문구(진행 숫자)는 남지 않는다.
        feed.push(&StatusLine::from("복사 중… 3 / 10"), t0, false);
        assert_eq!(feed.history().len(), HISTORY_LIMIT);
    }
}
