//! 업데이트 확인·설치의 화면 쪽. 실제 작업은 0.17과 같은 [`crate::update`]가 한다.

use gpui::Context;

use crate::{jobs, update, App};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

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
    }

    /// 설정의 "업데이트" 줄을 눌렀을 때: 새 버전이 있으면 설치, 아니면 다시 확인.
    pub(crate) fn update_clicked(&mut self) {
        let update::Flow::Done(update::Status::Newer(version)) = &self.update else {
            return self.check_update();
        };
        let version = version.clone();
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
        match &next {
            update::Flow::Done(update::Status::Newer(v)) => {
                self.status = tf!("새 버전 {v} — 설정 > 일반 > 업데이트에서 설치"; v);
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
