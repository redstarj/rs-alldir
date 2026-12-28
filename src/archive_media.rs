//! 압축 내부 영상·음성 미리보기용 임시 추출 상태.
//!
//! 압축 안 미디어는 직접 재생할 수 없어 앱 전용 임시 폴더에 한 개만 풀어
//! 기존 미리보기 패널에서 재생한다. 선택이 바뀌거나 미리보기가 닫히면
//! 추출을 취소하고 임시 폴더를 지운다.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::media_preview::MediaKind;

pub const VIDEO_LIMIT: u64 = 512 * 1024 * 1024;
pub const AUDIO_LIMIT: u64 = 128 * 1024 * 1024;

pub fn limit_for(kind: MediaKind) -> u64 {
    match kind {
        MediaKind::Video => VIDEO_LIMIT,
        MediaKind::Audio => AUDIO_LIMIT,
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub archive: PathBuf,
    pub inner: String,
    pub name: String,
    pub size: u64,
    pub kind: MediaKind,
    pub archive_len: u64,
    pub archive_modified: Option<std::time::SystemTime>,
}

impl Request {
    pub fn new(archive: PathBuf, inner: String, name: String, size: u64, kind: MediaKind) -> Self {
        let meta = std::fs::metadata(&archive).ok();
        Self {
            archive_len: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            archive_modified: meta.and_then(|m| m.modified().ok()),
            archive,
            inner,
            name,
            size,
            kind,
        }
    }
}

#[derive(Clone)]
pub enum State {
    Idle,
    Extracting {
        request: Request,
        done: Arc<AtomicU64>,
        total: u64,
        cancel: Arc<AtomicBool>,
    },
    Ready {
        request: Request,
        dir: PathBuf,
        media_path: PathBuf,
        has_subtitle: bool,
    },
    Error {
        request: Request,
        message: String,
    },
}

impl Default for State {
    fn default() -> Self {
        Self::Idle
    }
}

impl State {
    pub fn request(&self) -> Option<&Request> {
        match self {
            Self::Idle => None,
            Self::Extracting { request, .. }
            | Self::Ready { request, .. }
            | Self::Error { request, .. } => Some(request),
        }
    }

    pub fn cancel_and_clear(&mut self) {
        match std::mem::take(self) {
            Self::Extracting { cancel, .. } => cancel.store(true, Ordering::Relaxed),
            Self::Ready { dir, .. } => {
                let _ = std::fs::remove_dir_all(dir);
            }
            Self::Idle | Self::Error { .. } => {}
        }
    }

    pub fn ready_media(&self, request: &Request) -> Option<PathBuf> {
        match self {
            Self::Ready { request: ready, media_path, .. } if ready == request => {
                Some(media_path.clone())
            }
            _ => None,
        }
    }
}

pub fn temp_root() -> PathBuf {
    std::env::temp_dir()
        .join("rs-alldir-archive-media")
        .join(std::process::id().to_string())
}

/// 앱 시작 때 지난 실행의 임시 추출 잔여물을 지운다.
/// 같은 실행 파일을 두 번 켜면 기존 창을 앞으로 꺼내므로 다른 실행의
/// 사용 중인 임시 폴더를 지울 걱정은 없다.
pub fn cleanup_stale() {
    let parent = std::env::temp_dir().join("rs-alldir-archive-media");
    let current = std::process::id().to_string();
    if let Ok(entries) = std::fs::read_dir(parent) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy() != current {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

pub fn cleanup_current() {
    let _ = std::fs::remove_dir_all(temp_root());
}

fn safe_stem(name: &str) -> String {
    let stem = std::path::Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "media".into());
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']).to_string();
    if cleaned.is_empty() { "media".into() } else { cleaned }
}

pub fn extract(request: &Request, ticket: u64, cancel: &AtomicBool, done: &AtomicU64) -> Result<(PathBuf, PathBuf, bool), String> {
    let limit = limit_for(request.kind);
    if request.size > limit {
        return Err(tf!(
            "압축 안 파일이 너무 커서 임시로 풀지 않았습니다 ({} · 제한 {})",
            crate::format::fmt_size(request.size),
            crate::format::fmt_size(limit)
        ));
    }
    let root = temp_root();
    std::fs::create_dir_all(&root).map_err(|e| tf!("임시 폴더를 만들지 못했습니다: {e}"; e))?;
    let dir = root.join(format!("preview-{ticket}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| tf!("임시 폴더를 만들지 못했습니다: {e}"; e))?;
    let ext = std::path::Path::new(&request.name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let media_name = format!("{}.{}", safe_stem(&request.name), ext);
    let result = crate::archive::extract_preview_pw(
        &request.archive,
        &request.inner,
        &dir,
        &media_name,
        limit,
        crate::archive_password(&request.archive).as_deref(),
        cancel,
        done,
    );
    match result {
        Ok(has_subtitle) => Ok((dir.clone(), dir.join(media_name), has_subtitle)),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_explicit() {
        assert_eq!(limit_for(MediaKind::Video), 512 * 1024 * 1024);
        assert_eq!(limit_for(MediaKind::Audio), 128 * 1024 * 1024);
    }

    #[test]
    fn safe_stem_blocks_path_escape() {
        assert_eq!(safe_stem("../evil.mp4"), "evil");
        assert_eq!(safe_stem("a:b?.mp4"), "a_b_");
        assert_eq!(safe_stem("...mp4"), "media");
    }
}
