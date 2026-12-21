//! 업데이트 확인·설치의 화면 쪽. 실제 작업은 0.17과 같은 [`crate::update`]가 한다.

use gpui::Context;

use crate::{jobs, update, App};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 켜 둔 동안 다시 확인하는 간격. 확인에 실패했으면 더 일찍 다시 본다.
pub(crate) const UPDATE_INTERVAL_SECS: u64 = 3600;
pub(crate) const UPDATE_RETRY_SECS: u64 = 900;

/// 마지막 확인에서 이만큼 지났으면 다시 확인할 때인가.
pub(crate) fn due_after(elapsed_secs: u64, failed: bool) -> bool {
    elapsed_secs >= if failed { UPDATE_RETRY_SECS } else { UPDATE_INTERVAL_SECS }
}

impl App {
    /// GitHub에 새 버전을 묻는다. 확인 중이거나 설치한 뒤에는 아무것도 하지 않는다.
    pub(crate) fn check_update(&mut self) {
        if matches!(self.update, update::Flow::Checking(_) | update::Flow::Installing(_) | update::Flow::Installed(Ok(()))) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(VERSION));
        });
        self.update = update::Flow::Checking(rx);
        self.update_checked_at = Some(std::time::Instant::now());
    }

    /// 주기 확인 때가 됐는가. 새 버전이 이미 보여도 간격이 지나면 다시 묻는다.
    /// 안 그러면 켜 둔 동안 나온 더 새 버전을 못 보고, 설치·재시작을 버전마다 반복하게 된다.
    pub(crate) fn update_due(&self) -> bool {
        if matches!(self.update, update::Flow::Checking(_) | update::Flow::Installing(_) | update::Flow::Installed(_)) {
            return false;
        }
        let failed = matches!(self.update, update::Flow::Done(update::Status::Failed));
        self.update_checked_at.is_none_or(|at| due_after(at.elapsed().as_secs(), failed))
    }

    /// 정보 및 업데이트 화면에 들어왔을 때: 아직 모르거나 오래됐으면 바로 확인한다.
    /// 새 버전이 보여도 오래됐으면 다시 확인해 가장 최신을 보여 준다.
    pub(crate) fn check_update_on_info(&mut self) {
        let stale = self.update_checked_at.is_none_or(|at| at.elapsed().as_secs() >= UPDATE_RETRY_SECS);
        if stale {
            self.check_update();
        }
    }

    /// 메뉴 줄 오른쪽 배지에 보일 글. 새 버전이 있을 때만 보인다.
    pub(crate) fn update_badge(&self) -> Option<String> {
        match &self.update {
            update::Flow::Done(update::Status::Newer(v)) => Some(tf!("업데이트 {v}"; v)),
            update::Flow::Installing(_) => Some(crate::lang::tx("업데이트 설치 중…").into()),
            _ => None,
        }
    }

    /// 정보 및 업데이트 화면의 상태 설명.
    pub(crate) fn update_status_text(&self) -> String {
        match &self.update {
            update::Flow::Idle => crate::lang::tx("아직 확인하지 않았습니다").into(),
            update::Flow::Checking(_) => crate::lang::tx("새 버전이 있는지 확인 중입니다").into(),
            update::Flow::Done(update::Status::Newer(v)) => tf!("새 버전 {v}이(가) 있습니다"; v),
            update::Flow::Done(update::Status::Latest(_)) => crate::lang::tx("최신 버전을 쓰고 있습니다").into(),
            update::Flow::Done(update::Status::Failed) => crate::lang::tx("확인하지 못했습니다. 네트워크를 보고 다시 시도하세요").into(),
            update::Flow::Installing(_) => crate::lang::tx("새 버전을 받아 설치하는 중입니다").into(),
            update::Flow::Installed(Ok(())) => crate::lang::tx("설치가 끝나 다시 시작합니다").into(),
            update::Flow::Installed(Err(_)) => crate::lang::tx("설치에 실패했습니다").into(),
        }
    }

    /// 설정의 "업데이트" 줄을 눌렀을 때: 새 버전이 있으면 최신을 다시 확인한 뒤 설치한다.
    /// 배지에 뜬 버전만 설치하면, 그 사이 나온 더 새 버전을 놓치고 한 버전씩 올라가게 된다.
    pub(crate) fn update_clicked(&mut self) {
        let update::Flow::Done(update::Status::Newer(version)) = &self.update else {
            return self.check_update();
        };
        self.update_install_pending = Some(version.clone());
        self.check_update();
    }

    /// 확인된 버전을 받아 설치한다.
    fn start_install(&mut self, version: String) {
        let Ok(exe) = std::env::current_exe() else {
            self.update = update::Flow::Installed(Err("current_exe".into()));
            return;
        };
        let portable = exe.parent().is_some_and(|dir| dir.join("portable.txt").is_file());
        let (tx, rx) = std::sync::mpsc::channel();
        update::INSTALLING.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let result = update::install(&version, &exe, portable);
            update::INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
            let _ = tx.send(result);
        });
        self.update = update::Flow::Installing(rx);
    }

    /// 확인·설치 결과를 받는다. 화면을 다시 그려야 하면 true.
    pub(crate) fn poll_update(&mut self, cx: &mut Context<Self>) -> bool {
        // 설치했으면 파일 작업이 끝난 뒤에 새 버전으로 다시 연다.
        if matches!(self.update, update::Flow::Installed(Ok(())))
            && !jobs::BUSY.load(std::sync::atomic::Ordering::SeqCst)
            && !crate::editor_window::has_unsaved(cx) {
            let restarted = std::env::current_exe()
                .and_then(|exe| std::process::Command::new(exe).args(["--wait-pid", &std::process::id().to_string()]).spawn());
            match restarted {
                Ok(_) => {
                    self.quit_requested = true;
                    self.stop_tray();
                    cx.quit();
                }
                Err(e) => self.update = update::Flow::Installed(Err(e.to_string())),
            }
            return true;
        }
        let next = match &self.update {
            update::Flow::Checking(rx) => rx.try_recv().ok().map(update::Flow::Done),
            update::Flow::Installing(rx) => rx.try_recv().ok().map(update::Flow::Installed),
            _ => None,
        };
        let Some(next) = next else { return false };
        // 설치를 눌러 다시 확인한 경우: 그때의 최신으로 바로 설치한다.
        // 확인이 실패했으면 아까 본 새 버전으로 설치한다.
        if let Some(pending) = self.update_install_pending.take() {
            match &next {
                update::Flow::Done(update::Status::Newer(v)) => {
                    let version = v.clone();
                    self.update = next;
                    self.start_install(version);
                    return true;
                }
                update::Flow::Done(update::Status::Failed) => {
                    self.update = next;
                    self.start_install(pending);
                    return true;
                }
                _ => {}
            }
        }
        match &next {
            update::Flow::Done(update::Status::Newer(v)) => {
                self.status = tf!("새 버전 {v} — 위쪽 업데이트 단추를 눌러 설치"; v);
            }
            update::Flow::Installed(Err(e)) => self.status = tf!("업데이트 설치 실패: {e}"; e),
            _ => {}
        }
        self.update = next;
        true
    }

    pub(crate) fn update_text(&self) -> String {
        match &self.update {
            update::Flow::Idle => tf!("{VERSION} · 눌러서 확인"; VERSION),
            update::Flow::Checking(_) => crate::lang::tx("확인 중…").into(),
            update::Flow::Done(update::Status::Newer(v)) => tf!("{v} 설치하기"; v),
            update::Flow::Done(update::Status::Latest(_)) => tf!("{VERSION} · 최신입니다"; VERSION),
            update::Flow::Done(update::Status::Failed) => crate::lang::tx("확인하지 못함 · 다시 시도").into(),
            update::Flow::Installing(_) => crate::lang::tx("받아서 설치하는 중…").into(),
            update::Flow::Installed(Ok(())) => crate::lang::tx("설치 완료 · 다시 시작합니다").into(),
            update::Flow::Installed(Err(e)) => tf!("실패: {e}"; e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::due_after;

    #[test]
    fn periodic_update_check_waits_an_hour_and_retries_sooner() {
        assert!(!due_after(3599, false));
        assert!(due_after(3600, false));
        assert!(!due_after(899, true));
        assert!(due_after(900, true));
    }
}
