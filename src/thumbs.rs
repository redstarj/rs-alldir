//! 이미지 썸네일 (3단계): 백그라운드 스레드에서 96px 썸네일을 만들고
//! UI 스레드에서 egui 텍스처로 올린다. 한 번 만든 썸네일은 캐시한다.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use eframe::egui;

/// 썸네일 한 변의 최대 크기.
pub const THUMB_SIZE: u32 = 96;
/// 썸네일 텍스처에 쓰는 메모리 한도 (96px 썸네일 900개 안팎).
const BUDGET: usize = 32 * 1024 * 1024;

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
    /// 텍스처가 차지하는 바이트와 한도.
    bytes: usize,
    budget: usize,
    /// 마지막으로 화면에 쓰인 때 (화면 번호).
    used: HashMap<PathBuf, u64>,
    frame: u64,
}

impl ThumbCache {
    pub fn new() -> Self {
        let (req_tx, req_rx) = channel::<PathBuf>();
        let (res_tx, res_rx) = channel::<ThumbResult>();
        thread::spawn(move || {
            while let Ok(path) = req_rx.recv() {
                let msg = match crate::preview::open_scaled(&path, THUMB_SIZE).ok() {
                    Some(img) => {
                        let rgba = img.to_rgba8();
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
            bytes: 0,
            budget: BUDGET,
            used: HashMap::new(),
            frame: 0,
        }
    }

    /// 화면에 보이는 줄에서 부른다. 아직 요청하지 않은 경로면 백그라운드 생성을 요청한다.
    pub fn request(&mut self, path: &PathBuf) {
        match self.used.get_mut(path) {
            Some(frame) => *frame = self.frame,
            None => {
                self.used.insert(path.clone(), self.frame);
            }
        }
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
            self.insert(ctx, msg.path, msg.width, msg.height, &msg.rgba);
        }
    }

    fn insert(&mut self, ctx: &egui::Context, path: PathBuf, width: usize, height: usize, rgba: &[u8]) {
        let image = egui::ColorImage::from_rgba_unmultiplied([width, height], rgba);
        let tex = ctx.load_texture(format!("thumb:{}", path.to_string_lossy()), image, egui::TextureOptions::LINEAR);
        self.bytes += width * height * 4;
        self.used.entry(path.clone()).or_insert(self.frame);
        if let Some(old) = self.textures.insert(path, tex) {
            self.bytes -= old.byte_size();
        }
    }

    /// 전부 버린다. 다시 보이면 새로 만든다.
    pub fn clear(&mut self) {
        // 아직 만드는 중인 것은 요청해 둔 채로 두어 도착하면 받는다.
        for path in self.textures.keys() {
            self.requested.remove(path);
        }
        self.textures.clear();
        self.used.clear();
        self.bytes = 0;
    }

    /// 화면을 그리기 전에 부른다. 직전 화면에 쓰인 썸네일은 버리지 않는다.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// 한도를 넘으면 오래 안 보인 것부터 버린다 (다시 보이면 새로 만든다).
    pub fn evict(&mut self) {
        if self.bytes <= self.budget {
            return;
        }
        let recent = self.frame.saturating_sub(1);
        let mut old: Vec<(u64, PathBuf)> = self
            .textures
            .keys()
            .map(|p| (self.used.get(p).copied().unwrap_or(0), p.clone()))
            .filter(|(frame, _)| *frame < recent)
            .collect();
        old.sort_unstable_by_key(|(frame, _)| *frame);
        // 조금 넉넉히 비워 매번 다시 정렬하지 않는다.
        let target = self.budget - self.budget / 4;
        for (_, path) in old {
            if self.bytes <= target {
                break;
            }
            if let Some(tex) = self.textures.remove(&path) {
                self.bytes -= tex.byte_size();
            }
            self.requested.remove(&path);
            self.used.remove(&path);
        }
    }

    /// 아직 만드는 중인 썸네일이 있는지 (있으면 화면을 계속 갱신해야 한다).
    pub fn has_pending(&self) -> bool {
        self.pending > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_thumbnails_go_first_when_over_the_budget_and_visible_ones_stay() {
        let ctx = egui::Context::default();
        let mut cache = ThumbCache::new();
        cache.budget = 10 * 40_000;
        let path = |i: usize| PathBuf::from(format!("C:/p/{i}.png"));
        for i in 0..30 {
            cache.next_frame();
            cache.insert(&ctx, path(i), 100, 100, &vec![0; 40_000]);
        }
        cache.next_frame();
        cache.request(&path(0));
        cache.request(&path(29));
        cache.insert(&ctx, path(0), 100, 100, &vec![0; 40_000]);
        cache.evict();
        assert!(cache.bytes <= cache.budget, "{}", cache.bytes);
        assert_eq!(cache.bytes, cache.textures.len() * 40_000, "같은 파일을 다시 넣어도 두 번 세지 않는다");
        assert!(cache.textures.contains_key(&path(0)) && cache.textures.contains_key(&path(29)), "지금 보이는 것");
        assert!(cache.textures.contains_key(&path(28)) && !cache.textures.contains_key(&path(1)), "오래된 것부터");
    }

    #[test]
    fn what_is_on_screen_stays_even_over_the_budget() {
        let ctx = egui::Context::default();
        let mut cache = ThumbCache::new();
        cache.budget = 40_000;
        cache.next_frame();
        for i in 0..5 {
            cache.insert(&ctx, PathBuf::from(format!("{i}")), 100, 100, &vec![0; 40_000]);
        }
        cache.evict();
        assert_eq!(cache.textures.len(), 5);
    }
}
