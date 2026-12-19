//! 네트워크 접속·드라이브 연결을 화면 스레드 밖에서 돌린다 (`network.rs`가 실제 일을 한다).
//! 파일 작업(`jobs.rs`)과 달리 창을 닫는 것을 막지 않고, 새 요청이 오면 이전 기다림은 버린다.
use super::*;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

/// 기다리는 일: 결과가 올 채널, 시작 시각, 결과를 보여 줄 패널.
/// `nav`가 있으면 열린 뒤 그 방향으로 이동한다(뒤로·앞으로·위로의 기록을 지켜야 해서).
pub(crate) struct NetWait {
    rx: Receiver<network::Done>,
    started: Instant,
    panel: usize,
    nav: Option<Nav>,
    /// 같은 요청을 또 시작하지 않기 위한 열쇠.
    key: String,
}

/// 버려진 기다림까지 합쳐 동시에 돌 수 있는 네트워크 작업 수.
const NET_INFLIGHT_MAX: usize = 4;

fn job_key(job: &network::Job) -> String {
    match job {
        network::Job::Browse(server) => format!("browse:{server}"),
        network::Job::Open(path) => format!("open:{}", path.display()),
        network::Job::Map { share, letter, .. } => format!("map:{share}:{letter}"),
        network::Job::Unmap { letter } => format!("unmap:{letter}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Nav {
    Back,
    Fwd,
    Up,
}

/// 묻다가 화면이 멈출 수 있는 곳인지: UNC 공유 아래, 또는 네트워크 드라이브.
/// `\\서버` 목록 화면은 받아 둔 목록으로 그리므로 멈추지 않는다.
pub(crate) fn is_remote(path: &std::path::Path) -> bool {
    if mypc::is(path) || network::is_server_path(path) {
        return false;
    }
    network::is_unc(path) || mypc::is_network_drive(path)
}

impl App {
    fn start_net(&mut self, panel: usize, job: network::Job, label: String) {
        self.start_net_nav(panel, job, label, None);
    }

    fn start_net_nav(&mut self, panel: usize, job: network::Job, label: String, nav: Option<Nav>) {
        let key = job_key(&job);
        // 같은 곳을 이미 기다리는 중이면 또 묻지 않는다.
        if self.net.as_ref().is_some_and(|wait| wait.key == key) {
            self.status = label;
            return;
        }
        // 버려진 기다림의 스레드도 Windows가 포기할 때까지 남으므로 총수를 묶는다.
        if self.net_inflight.load(std::sync::atomic::Ordering::Relaxed) >= NET_INFLIGHT_MAX {
            self.status = tx("네트워크 작업이 이미 여럿 돌고 있습니다. 잠시 뒤에 다시 하세요").into();
            return;
        }
        self.net_inflight.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let inflight = self.net_inflight.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(network::run(job));
            inflight.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        });
        // 이전 기다림의 채널은 여기서 버려지므로 늦게 온 옛 결과는 무시된다.
        self.net = Some(NetWait { rx, started: Instant::now(), panel, nav, key });
        self.status = label;
    }

    /// `\\서버`는 공유 폴더 목록을, `\\서버\공유[\폴더]`는 그 폴더를 연다. 기다리는 동안 화면은 멈추지 않는다.
    pub(crate) fn open_unc(&mut self, panel: usize, path: PathBuf) {
        let Some(unc) = network::parse(&path.to_string_lossy()) else { return };
        self.active = panel;
        self.cancel_input();
        let shown = unc.canonical().display().to_string();
        let label = tf!("{shown}에 연결하는 중…"; shown);
        let job = if unc.share.is_none() { network::Job::Browse(unc.server) } else { network::Job::Open(unc.canonical()) };
        self.start_net(panel, job, label);
    }

    /// 네트워크 드라이브처럼 UNC가 아닌 먼 곳도 같은 길로 연다.
    pub(crate) fn open_remote(&mut self, panel: usize, path: PathBuf) {
        if network::is_unc(&path) {
            self.open_unc(panel, path);
            return;
        }
        self.active = panel;
        self.cancel_input();
        let shown = path.display().to_string();
        let label = tf!("{shown}에 연결하는 중…"; shown);
        self.start_net(panel, network::Job::Open(path), label);
    }

    /// 뒤로·앞으로·위로. 갈 곳이 먼 곳이면 먼저 비동기로 열어 보고, 열릴 때만 기록을 움직인다.
    pub(crate) fn nav(&mut self, panel: usize, dir: Nav) {
        self.active = panel;
        let p = &self.panels[panel];
        let (target, inner) = match dir {
            Nav::Back => match p.tabs[p.tab].back.last() {
                Some((path, inner)) => (path.clone(), inner.clone()),
                None => return,
            },
            Nav::Fwd => match p.tabs[p.tab].fwd.last() {
                Some((path, inner)) => (path.clone(), inner.clone()),
                None => return,
            },
            Nav::Up => match p.up_target() {
                Some(path) => (path, None),
                None => return,
            },
        };
        let (h, s) = (self.show_hidden(), self.sort());
        // 압축 안, 내 PC, 로컬, 받아 둔 공유 목록은 바로 간다.
        if inner.is_some() || !is_remote(&target) {
            match dir {
                Nav::Back => self.panels[panel].go_back(h, &s),
                Nav::Fwd => self.panels[panel].go_fwd(h, &s),
                Nav::Up => self.panels[panel].go_up(h, &s),
            }
            return;
        }
        self.cancel_input();
        let shown = target.display().to_string();
        let label = tf!("{shown}에 연결하는 중…"; shown);
        self.start_net_nav(panel, network::Job::Open(target), label, Some(dir));
    }

    /// 패널 하나 새로 고침. 먼 곳이면 비동기로 다시 열어 보고, 공유 목록이면 목록을 다시 받는다.
    pub(crate) fn refresh_panel(&mut self, panel: usize) {
        let path = self.panels[panel].path().clone();
        if self.panels[panel].archive_inner().is_none() && network::is_server_path(&path) {
            self.open_unc(panel, path);
        } else if self.panels[panel].archive_inner().is_none() && is_remote(&path) {
            self.open_remote(panel, path);
        } else {
            let (h, s) = (self.show_hidden(), self.sort());
            self.panels[panel].refresh(h, &s);
        }
    }

    /// 채널을 살핀다. 결과가 왔거나 기다림이 끝났으면 true(화면을 다시 그린다).
    pub(crate) fn poll_net(&mut self) -> bool {
        let Some(wait) = &self.net else { return false };
        let (panel, nav) = (wait.panel, wait.nav);
        let done = match wait.rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                if wait.started.elapsed() < Duration::from_secs(network::TIMEOUT_SECS) {
                    return false;
                }
                // 응답이 없다. 백그라운드 스레드는 Windows가 포기할 때까지 남지만 화면은 더 기다리지 않는다.
                self.net = None;
                self.status = tf!("{}초 안에 응답이 없어 기다리기를 그만두었습니다", network::TIMEOUT_SECS);
                return true;
            }
            Err(TryRecvError::Disconnected) => {
                self.net = None;
                self.status = tx("작업이 중단되었습니다").into();
                return true;
            }
        };
        self.net = None;
        self.apply_net(panel, nav, done);
        true
    }

    fn apply_net(&mut self, panel: usize, nav: Option<Nav>, done: network::Done) {
        let (h, s) = (self.show_hidden(), self.sort());
        match done {
            network::Done::Shares(server, Ok(shares)) => {
                let count = shares.len();
                network::store(&server, shares);
                let target = PathBuf::from(format!(r"\\{server}"));
                self.remember_unc(&target);
                if let Some(p) = self.panels.get_mut(panel) {
                    // 새로 고침으로 다시 받은 것이면 기록을 쌓지 않는다(go가 같은 곳을 걸러 준다).
                    p.go(target.clone(), None, h, &s);
                }
                self.status = tf!("{} · 공유 폴더 {count}개", target.display(); count);
            }
            network::Done::Opened(path, Ok(())) => {
                self.remember_unc(&path);
                if let Some(p) = self.panels.get_mut(panel) {
                    match nav {
                        Some(Nav::Back) => p.go_back(h, &s),
                        Some(Nav::Fwd) => p.go_fwd(h, &s),
                        Some(Nav::Up) => p.go_up(h, &s),
                        // 주소로 압축 파일을 가리켰으면 압축 안으로 들어간다.
                        None if path.is_file() && archive::is_archive(&path) => p.go(path.clone(), Some(String::new()), h, &s),
                        None => p.go(path.clone(), None, h, &s),
                    }
                }
                self.status = tf!("{} 로 이동", self.panels.get(panel).map_or_else(|| path.display().to_string(), |p| p.display_path()));
            }
            network::Done::Mapped { share, letter, result: Ok(()) } => {
                let letter = letter.to_ascii_uppercase();
                self.remember_unc(std::path::Path::new(&share));
                self.status = tf!("{share}을(를) {letter}: 드라이브로 연결했습니다"; share, letter);
                self.refresh_all();
            }
            network::Done::Unmapped { letter, result: Ok(()) } => {
                let letter = letter.to_ascii_uppercase();
                self.status = tf!("{letter}: 드라이브 연결을 끊었습니다"; letter);
                self.refresh_all();
            }
            network::Done::Shares(_, Err(code))
            | network::Done::Opened(_, Err(code))
            | network::Done::Mapped { result: Err(code), .. }
            | network::Done::Unmapped { result: Err(code), .. } => {
                self.status = network::describe(code);
            }
        }
        self.places = quick_places();
    }

    /// 최근 접속 주소에 넣고 저장한다.
    fn remember_unc(&mut self, path: &std::path::Path) {
        let before = self.settings.recent_unc.clone();
        network::push_recent(&mut self.settings.recent_unc, &path.to_string_lossy());
        if before != self.settings.recent_unc {
            self.save_settings();
        }
    }

    /// 고른 공유 폴더(목록에서)나 지금 보고 있는 공유 뿌리를 빈 드라이브 문자에 연결한다.
    /// `keep`이면 다음 로그온에도 다시 연결한다(CONNECT_UPDATE_PROFILE).
    pub(crate) fn net_map(&mut self, keep: bool) {
        let a = self.active;
        let p = &self.panels[a];
        let share = if let Some(server) = network::server_of(p.path()) {
            let Some(entry) = p.cursor.and_then(|i| p.entries.get(i)) else { return };
            format!(r"\\{server}\{}", entry.name)
        } else if let Some(root) = network::parse(&p.path().to_string_lossy()).and_then(|u| u.share_path()) {
            root.to_string_lossy().into_owned()
        } else {
            return;
        };
        let Some(letter) = network::free_letter(&mypc::drive_roots()) else {
            self.status = tx("비어 있는 드라이브 문자가 없습니다").into();
            return;
        };
        let label = tf!("{share}을(를) {letter}: 드라이브로 연결하는 중…"; share, letter);
        self.start_net(a, network::Job::Map { share, letter, keep }, label);
    }

    /// 내 PC에서 고른 네트워크 드라이브의 연결을 끊는다.
    pub(crate) fn net_unmap(&mut self) {
        let a = self.active;
        let p = &self.panels[a];
        let Some(entry) = p.cursor.and_then(|i| p.entries.get(i)).filter(|e| e.pc.as_ref().is_some_and(|i| i.group == 2)) else { return };
        let Some(letter) = entry.name.chars().next().filter(|c| c.is_ascii_alphabetic()) else { return };
        let label = tf!("{letter}: 드라이브 연결을 끊는 중…"; letter);
        self.start_net(a, network::Job::Unmap { letter }, label);
    }
}
