//! 화면에 열린 폴더만 지켜본다.
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

pub struct Watch {
    watcher: RecommendedWatcher,
    events: Receiver<notify::Result<notify::Event>>,
    watched: HashSet<PathBuf>,
    /// 모아 둔 변경. 다운로드처럼 계속 바뀌는 폴더를 매번 다시 읽지 않게 잠깐 모은다.
    pending: HashSet<PathBuf>,
    last_event: Option<std::time::Instant>,
}

impl Watch {
    pub fn new() -> Option<Watch> {
        let (tx, events) = channel();
        let watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })
        .ok()?;
        Some(Watch { watcher, events, watched: HashSet::new(), pending: HashSet::new(), last_event: None })
    }

    /// 지켜볼 폴더를 맞추고, 지난 호출 뒤로 안의 내용이 바뀐 폴더를 돌려준다.
    pub fn changed(&mut self, folders: &[PathBuf]) -> HashSet<PathBuf> {
        let wanted: HashSet<PathBuf> = folders.iter().cloned().collect();
        for old in self.watched.difference(&wanted) {
            let _ = self.watcher.unwatch(old);
        }
        for new in wanted.difference(&self.watched) {
            let _ = self.watcher.watch(new, RecursiveMode::NonRecursive);
        }
        self.watched = wanted;
        for event in self.events.try_iter().flatten() {
            if event.kind.is_access() {
                continue;
            }
            for path in event.paths {
                if let Some(parent) = path.parent() {
                    if self.watched.contains(parent) {
                        self.pending.insert(parent.to_path_buf());
                        self.last_event = Some(std::time::Instant::now());
                    }
                }
            }
        }
        // 마지막 변경 뒤 0.4초 조용해지면 한 번만 다시 읽는다.
        if self.last_event.is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(400)) {
            self.last_event = None;
            return std::mem::take(&mut self.pending);
        }
        HashSet::new()
    }
}
