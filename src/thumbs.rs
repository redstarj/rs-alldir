//! 이미지 썸네일 (3단계): 백그라운드 스레드에서 96px 썸네일을 만들고
//! UI 스레드에서 egui 텍스처로 올린다. 한 번 만든 썸네일은 캐시한다.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use eframe::egui;

/// 썸네일 한 변의 최대 크기.
pub const THUMB_SIZE: u32 = 96;

pub struct ThumbResult {
    pub path: PathBuf,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub struct ThumbCache {
    request_tx: Sender<PathBuf>,
    result_rx: Receiver<ThumbResult>,
    requested: HashSet<PathBuf>,
    /// 요청했지만 아직 결과(성공이든 실패든)를 못 받은 개수.
    pending: usize,
    pub textures: HashMap<PathBuf, egui::TextureHandle>,
}

impl ThumbCache {
    pub fn new() -> Self {
        let (req_tx, req_rx) = channel::<PathBuf>();
        let (res_tx, res_rx) = channel::<ThumbResult>();
        thread::spawn(move || {
            while let Ok(path) = req_rx.recv() {
                let msg = match crate::preview::open_image(&path) {
                    Some(img) => {
                        let rgba = img.thumbnail(THUMB_SIZE, THUMB_SIZE).to_rgba8();
                        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                        ThumbResult { path, width: w, height: h, rgba: rgba.into_raw() }
                    }
                    // 열 수 없는 파일: 빈 결과로 "끝났다"만 알린다 (썸네일 없음).
                    None => ThumbResult { path, width: 0, height: 0, rgba: Vec::new() },
                };
                if res_tx.send(msg).is_err() {
                    return;
                }
            }
        });
        Self {
            request_tx: req_tx,
            result_rx: res_rx,
            requested: HashSet::new(),
            pending: 0,
            textures: HashMap::new(),
        }
    }

    /// 아직 요청하지 않은 경로면 백그라운드 생성을 요청한다.
    pub fn request(&mut self, path: &PathBuf) {
        if self.textures.contains_key(path) || self.requested.contains(path) {
            return;
        }
        self.requested.insert(path.clone());
        self.pending += 1;
        let _ = self.request_tx.send(path.clone());
    }

    /// 도착한 썸네일을 텍스처로 올리고, 해당 폴더의 썸네일을 캐시한다.
    pub fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.result_rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            if msg.width == 0 {
                continue;
            }
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [msg.width, msg.height],
                &msg.rgba,
            );
            let tex = ctx.load_texture(
                format!("thumb:{}", msg.path.to_string_lossy()),
                image,
                egui::TextureOptions::LINEAR,
            );
            self.textures.insert(msg.path, tex);
        }
    }

    /// 아직 만드는 중인 썸네일이 있는지 (있으면 화면을 계속 갱신해야 한다).
    pub fn has_pending(&self) -> bool {
        self.pending > 0
    }

    /// 어느 패널에도 보이지 않는 파일의 썸네일은 버린다 (많이 쌓였을 때만).
    pub fn prune<'a>(&mut self, visible: impl Iterator<Item = &'a PathBuf>) {
        if self.textures.len() < 400 {
            return;
        }
        let keep: HashSet<&PathBuf> = visible.collect();
        self.textures.retain(|p, _| keep.contains(p));
        self.requested.retain(|p| keep.contains(p));
    }

    /// 선택이 바뀌면(다른 폴더로 이동) 이전 폴더 썸네일 텍스처를 비운다.
    /// 메모리 폭주 방지용으로, 현재 폴더의 것만 유지한다.
    #[allow(dead_code)]
    pub fn retain_folder(&mut self, paths: &[PathBuf]) {
        let keep: HashSet<&PathBuf> = paths.iter().collect();
        self.textures.retain(|p, _| keep.contains(p));
        self.requested.retain(|p| keep.contains(p));
    }
}
