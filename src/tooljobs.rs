//! 도구 실행부: 동기 탐색, 작업공간, 목록 내보내기, 폴더 크기, 중복 파일, 폴더 비교.
//! 오래 걸리는 일은 백그라운드 스레드에서 돌리고 결과는 tick에서 받는다.

use super::*;
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

pub(crate) enum Done {
    Exported(PathBuf, Result<(), String>),
    Duplicates(scan_scope::ScanScope, Vec<(u64, Vec<tools::DupFile>)>, usize),
    PhotoCleanup(Box<photo_cleanup::PhotoCleanupState>),
    PhotoSimilar(Vec<photo_cleanup::SimilarGroup>, usize),
    PhotoSimilarCancelled(Vec<tools::DupFile>),
    Compared(PathBuf, PathBuf, tools::CompareReport),
    Space(space::SpaceReport),
    /// 삭제 직전 재검증 결과: (확인 내용, 제외할 파일 경로)
    CleanupVerified(Box<CleanupConfirm>, Vec<PathBuf>),
    CleanupVerifyCancelled(Box<CleanupConfirm>),
    Cancelled,
}

/// 중복·그림 정리에서 휴지통으로 보내기 전 확인 내용.
/// 기본 선택 전체가 한 번에 넘어가는 사고를 막는다.
#[derive(Clone, Debug)]
pub(crate) struct CleanupConfirm {
    pub title: String,
    pub scope: String,
    pub files: Vec<tools::DupFile>,
    /// 완전히 같은 묶음의 (선택 파일, 남길 파일). 휴지통으로 보내기 직전에
    /// 캐시 없이 새로 해시해 정말 같은지 다시 확인한다.
    /// 비슷한 그림·정리 후보·공간 정리 후보는 같은 파일이라는 주장이 아니고
    /// 사용자가 눈으로 고른 것이라 여기에 넣지 않는다.
    pub verify_pairs: Vec<(tools::DupFile, tools::DupFile)>,
    /// 재검증에서 제외된 파일이 있을 때 확인창에 보여 줄 안내.
    pub notice: Option<String>,
    /// 재검증을 이미 통과한 나머지인지. 제외 안내 뒤 다시 눌렀을 때 또 해시하지 않는다.
    pub verified: bool,
}

impl CleanupConfirm {
    pub fn count(&self) -> usize { self.files.len() }
    pub fn size(&self) -> u64 { self.files.iter().map(|f| f.size).sum() }
    pub fn needs_count_input(&self) -> bool { self.count() >= 100 }
}

/// 완전히 같은 묶음에서 고른 파일과 남길 파일의 쌍.
fn exact_verify_pairs(
    groups: &[duplicates::DupGroup],
    selected: &std::collections::HashSet<PathBuf>,
) -> Vec<(tools::DupFile, tools::DupFile)> {
    let mut pairs = Vec::new();
    for group in groups {
        let keep = &group.files[group.keep];
        for (i, file) in group.files.iter().enumerate() {
            if i != group.keep && selected.contains(&file.path) {
                pairs.push((file.clone(), keep.clone()));
            }
        }
    }
    pairs
}

/// 폴더 크기 캐시에 남기는 가장 많은 수.
const DIR_SIZE_CACHE_MAX: usize = 512;
/// 도구 창에 한 번에 그리는 줄 수 상한.
const TOOLS_LINES_MAX: usize = 1000;

/// 폴더 크기 캐시가 낡았다고 보는 시간.
const DIR_SIZE_TTL: Duration = Duration::from_secs(120);
/// 한 번에 계산하는 폴더 수 상한.
const DIR_SIZE_JOBS: usize = 4;

fn drive_root_of(path: &std::path::Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            Some(PathBuf::from(format!("{letter}:\\")))
        }
        _ if path == std::path::Path::new("/") => Some(PathBuf::from("/")),
        _ => None,
    }
}

impl App {
    pub(crate) fn toggle_sync_nav(&mut self) {
        self.settings.sync_nav = !self.settings.sync_nav;
        self.save_settings();
        self.last_paths = self.panels.iter().map(|p| p.path().clone()).collect();
        self.status = tx(if self.settings.sync_nav {
            "동기 탐색 켬: 패널이 함께 움직입니다"
        } else {
            "동기 탐색 끔"
        })
        .into();
    }

    pub(crate) fn toggle_folder_size(&mut self) {
        self.settings.folder_size = !self.settings.folder_size;
        if !self.settings.folder_size {
            // 끄면 돌던 계산을 취소하고 계산 중 표시를 지운다.
            self.dir_size_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.dir_size_cancel = Default::default();
            self.dir_size_gen += 1;
            self.dir_sizes.retain(|_, (size, _, _)| size.is_some());
        }
        self.save_settings();
        self.status = tx(if self.settings.folder_size { "폴더 크기 표시 켬" } else { "폴더 크기 표시 끔" }).into();
    }

    /// tick마다: 동기 탐색으로 따라가고, 도구 작업 결과를 받는다.
    pub(crate) fn poll_tools(&mut self) -> bool {
        let mut changed = self.sync_tick();
        if let Some(rx) = &self.space_tree_rx {
            while let Ok((path, items)) = rx.try_recv() {
                self.space_tree_loading.remove(&path);
                self.space_tree_children.insert(path, items);
                changed = true;
            }
        }
        if self.poll_dir_sizes() {
            changed = true;
        }
        if self.space_open && self.space_progress.is_some() {
            changed = true;
        }
        if self.cleanup_verify_progress.is_some() {
            changed = true;
        }
        if self.tools_open
            && (self.duplicate_scanning
                || self.photo_scanning
                || self.photo_state.as_ref().is_some_and(|state| state.similar_running))
        {
            changed = true;
        }
        let Some(rx) = &self.tools_rx else { return changed };
        match rx.try_recv() {
            Ok(done) => {
                self.tools_rx = None;
                self.apply_tools(done);
                true
            }
            Err(TryRecvError::Empty) => changed,
            Err(TryRecvError::Disconnected) => {
                self.tools_rx = None;
                changed
            }
        }
    }

    fn sync_tick(&mut self) -> bool {
        let now: Vec<PathBuf> = self.panels.iter().map(|p| p.path().clone()).collect();
        if now.len() != self.last_paths.len() {
            self.last_paths = now;
            return false;
        }
        if !self.settings.sync_nav || now.len() < 2 {
            self.last_paths = now;
            return false;
        }
        let Some(moved) = now.iter().zip(&self.last_paths).position(|(a, b)| a != b) else {
            return false;
        };
        let (old, new) = (self.last_paths[moved].clone(), now[moved].clone());
        self.last_paths = now;
        // 압축 안·내 PC·공유 목록으로의 이동은 따라가지 않는다.
        if self.panels[moved].archive_inner().is_some()
            || mypc::is(&old)
            || mypc::is(&new)
            || network::is_server_path(&old)
            || network::is_server_path(&new)
        {
            return false;
        }
        let (h, s) = (self.show_hidden(), self.sort());
        let mut changed = false;
        for i in 0..self.panels.len() {
            if i == moved || self.panels[i].archive_inner().is_some() || self.panels[i].is_mypc() {
                continue;
            }
            let Some(target) = tools::sync_target(&old, &new, self.panels[i].path()) else { continue };
            // 먼 곳은 묻다가 멈출 수 있어 로컬에 실제로 있는 폴더만 따라간다.
            if !netjobs::is_remote(&target) && target.is_dir() {
                self.panels[i].go(target, None, h, &s);
                changed = true;
            }
        }
        self.last_paths = self.panels.iter().map(|p| p.path().clone()).collect();
        changed
    }

    fn poll_dir_sizes(&mut self) -> bool {
        let mut changed = false;
        while let Ok((gen, path, size, from_index)) = self.dir_size_rx.try_recv() {
            self.dir_size_running = self.dir_size_running.saturating_sub(1);
            if gen == self.dir_size_gen && self.settings.folder_size {
                if let Some(size) = size {
                    self.dir_sizes.insert(path, (Some(size), Instant::now(), from_index));
                } else {
                    self.dir_sizes.remove(&path);
                }
            }
            changed = true;
        }
        // 캐시가 한없이 자라지 않게 오래된 완료 항목부터 버린다.
        while self.dir_sizes.len() > DIR_SIZE_CACHE_MAX {
            let oldest = self
                .dir_sizes
                .iter()
                .filter(|(_, (size, _, _))| size.is_some())
                .min_by_key(|(_, (_, at, _))| *at)
                .map(|(path, _)| path.clone());
            match oldest {
                Some(path) => {
                    self.dir_sizes.remove(&path);
                }
                None => break,
            }
        }
        changed
    }

    /// 보이는 폴더 크기를 한 번에 준비한다. 색인이 준비됐으면 색인 한 번 훑기로
    /// 묶어 계산하고, 아니면 기존처럼 폴더별 백그라운드 계산으로 돌아간다.
    pub(crate) fn ensure_folder_sizes(&mut self, paths: &[PathBuf]) {
        if !self.settings.folder_size {
            return;
        }
        let missing: Vec<PathBuf> = paths
            .iter()
            .filter(|path| match self.dir_sizes.get(*path) {
                Some((size, at, _)) => size.is_some() && at.elapsed() >= DIR_SIZE_TTL,
                None => true,
            })
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        let indexed: Vec<PathBuf> = missing.iter().filter(|path| self.indexing.ready_for_sizes(path)).cloned().collect();
        if !indexed.is_empty() && self.dir_size_running < DIR_SIZE_JOBS {
            self.dir_size_running += 1;
            for path in &indexed {
                self.dir_sizes.insert(path.clone(), (None, Instant::now(), true));
            }
            let tx = self.dir_size_tx.clone();
            let gen = self.dir_size_gen;
            let shared = self.indexing.shared_index();
            std::thread::spawn(move || {
                let sizes = {
                    let index = shared.read().unwrap_or_else(|e| e.into_inner());
                    index.folder_sizes(&indexed)
                };
                for path in indexed {
                    let size = sizes.get(&path).copied();
                    let _ = tx.send((gen, path, size, true));
                }
            });
        }
        for path in missing {
            if self.dir_sizes.contains_key(&path) {
                continue;
            }
            if self.dir_size_running >= DIR_SIZE_JOBS {
                break;
            }
            self.dir_size_running += 1;
            self.dir_sizes.insert(path.clone(), (None, Instant::now(), false));
            let tx = self.dir_size_tx.clone();
            let target = path;
            let cancel = self.dir_size_cancel.clone();
            let gen = self.dir_size_gen;
            std::thread::spawn(move || {
                let size = tools::dir_size_cancel(&target, &cancel);
                let _ = tx.send((gen, target, size, false));
            });
        }
    }

    /// 크기 칸 글과 색인 기준인지. 색인 값은 뒤에 작은 점을 붙여 구분한다.
    pub(crate) fn folder_size_text(&self, path: &PathBuf) -> String {
        match self.dir_sizes.get(path) {
            Some((Some(size), _, true)) => format!("{} ·", fmt_size(*size)),
            Some((Some(size), _, false)) => fmt_size(*size),
            _ => "…".into(),
        }
    }

    pub(crate) fn folder_size_from_index(&self, path: &PathBuf) -> bool {
        self.dir_sizes.get(path).is_some_and(|(size, _, from_index)| size.is_some() && *from_index)
    }

    /// 도구 작업이 이미 돌고 있으면 true이고 까닭을 상태 줄에 적는다.
    fn tools_busy(&mut self) -> bool {
        if self.tools_rx.is_some() {
            let message = tx("도구 작업이 이미 돌고 있습니다. 끝나거나 취소한 뒤에 다시 하세요").to_string();
            self.status = message.clone();
            self.tools_notice = Some(message);
            self.tools_open = true;
            self.space_open = false;
            true
        } else {
            false
        }
    }

    fn start_tools(&mut self, job: impl FnOnce(&std::sync::atomic::AtomicBool) -> Done + Send + 'static, label: String) {
        if self.tools_busy() {
            return;
        }
        self.tools_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel = self.tools_cancel.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(job(&cancel));
        });
        self.tools_rx = Some(rx);
        self.status = label;
    }

    pub(crate) fn cancel_tools(&mut self) {
        self.tools_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.status = tx("도구 작업 취소 중…").into();
    }

    /// 지금 패널의 목록을 CSV/TXT/HTML 파일로 같은 폴더에 쓴다.
    pub(crate) fn export_list(&mut self, format: &str) {
        if self.tools_busy() {
            return;
        }
        let a = self.active;
        let panel = &self.panels[a];
        if panel.archive_inner().is_some() || panel.is_mypc() || network::is_server_path(panel.path()) {
            self.status = tx("이 위치에서는 목록을 내보낼 수 없습니다").into();
            return;
        }
        let labels = tools::ListLabels {
            name: tx("이름"),
            kind: tx("종류"),
            size: tx("크기"),
            modified: tx("수정한 날짜"),
            folder: tx("폴더"),
            file: tx("파일"),
        };
        let rows: Vec<tools::ListRow> = panel
            .entries
            .iter()
            .map(|e| tools::ListRow {
                name: e.name.clone(),
                is_dir: e.is_dir,
                size: if e.is_dir {
                    self.dir_sizes.get(&panel.path().join(&e.name)).and_then(|(size, _, _)| *size)
                } else {
                    Some(e.size)
                },
                modified: fmt_date(e.modified),
                kind: winicons::type_name(&winicons::Kind::of(&e.name, e.is_dir)),
            })
            .collect();
        let title = panel.display_path();
        let text = match format {
            "csv" => tools::export_csv(&rows, &labels),
            "html" => tools::export_html(&rows, &title, &labels, fmt_size),
            _ => tools::export_txt(&rows, &title, &labels, fmt_size),
        };
        let stem = panel
            .path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tx("목록").into());
        let dest = fs_ops::unique_dest(panel.path(), &tf!("{stem}-목록.{format}"; stem, format));
        let shown = dest.clone();
        self.start_tools(
            move |_| {
                let result = std::fs::write(&dest, text).map_err(|e| e.to_string());
                Done::Exported(dest, result)
            },
            tx("목록 내보내는 중…").into(),
        );
        let _ = shown;
    }

    pub(crate) fn find_duplicates(&mut self) {
        self.open_scan_scope(scan_scope::ScanTool::Duplicates);
    }

    /// 범위 고르는 화면을 도구 창 맨 앞으로 가져온다.
    /// 사용량 지도가 열려 있어도 뒤에 가려지지 않게 먼저 닫는다.
    pub(crate) fn open_scan_scope(&mut self, tool: scan_scope::ScanTool) {
        self.space_open = false;
        self.tools_open = true;
        self.tools_title = tx(tool.title()).into();
        self.tools_lines.clear();
        if self.tools_rx.is_some() {
            self.tools_notice = Some(tx("도구 작업이 이미 돌고 있습니다. 끝나거나 취소한 뒤에 다시 하세요").into());
        } else {
            self.tools_notice = None;
        }
        let panel = &self.panels[self.active];
        let real_folder = panel.archive_inner().is_none() && !panel.is_mypc() && !network::is_server_path(panel.path());
        let current = real_folder.then(|| panel.path().clone());
        let selected_dirs: Vec<PathBuf> = if real_folder {
            panel.selected_paths().into_iter().filter(|p| p.is_dir()).collect()
        } else {
            Vec::new()
        };
        let selected = (selected_dirs.len() == 1).then(|| selected_dirs[0].clone());
        let drive_source = current.clone().or_else(|| selected.clone()).or_else(|| {
            if panel.is_mypc() {
                panel.cursor.and_then(|i| panel.entries.get(i)).map(|e| PathBuf::from(&e.name))
            } else {
                None
            }
        });
        let drive = drive_source.as_deref().and_then(drive_root_of);
        self.scan_choice = Some(scan_scope::ScopeChoice {
            tool,
            current,
            selected,
            picked: self.scan_choice.as_ref().and_then(|c| c.picked.clone()),
            drive,
            all_fixed: mypc::fixed_drive_roots(),
            min_size: self.scan_choice.as_ref().map(|c| c.min_size).unwrap_or(0),
        });
        self.status = tx("검사 범위를 고르세요").into();
    }

    pub(crate) fn start_scan_scope(&mut self, kind: scan_scope::ScopeKind) {
        if self.scan_choice.is_none() {
            let tool = if self.photo_state.is_some() {
                Some(scan_scope::ScanTool::Photo)
            } else if self.duplicate_state.is_some() {
                Some(scan_scope::ScanTool::Duplicates)
            } else {
                None
            };
            if let Some(tool) = tool {
                self.open_scan_scope(tool);
            }
        }
        let Some(choice) = self.scan_choice.clone() else {
            self.tools_open = true;
            self.space_open = false;
            self.tools_notice = Some(tx("검사 범위를 먼저 고르세요").into());
            return;
        };
        if self.tools_busy() {
            return;
        }
        let roots = choice.roots_for(kind);
        if roots.is_empty() {
            self.tools_notice = Some(tx("이 범위는 지금 위치에서 고를 수 없습니다. 다른 범위를 고르세요").into());
            self.status = tx("이 범위는 지금 위치에서 고를 수 없습니다. 다른 범위를 고르세요").into();
            return;
        }
        let mut scope = scan_scope::ScanScope::new(kind, roots);
        scope.min_size = choice.min_size;
        let use_index = kind.excludes_system()
            && scope.roots.iter().all(|root| self.indexing.ready_for_sizes(root));
        scope.from_index = use_index;
        self.scan_choice = None;
        self.tools_notice = None;
        self.space_open = false;
        self.tools_open = true;
        self.scan_scope_current = Some(scope.clone());
        match choice.tool {
            scan_scope::ScanTool::Duplicates => self.start_duplicate_scan(scope, use_index),
            scan_scope::ScanTool::Photo => self.start_photo_scan(scope, use_index),
        }
    }

    fn start_duplicate_scan(&mut self, scope: scan_scope::ScanScope, use_index: bool) {
        self.tools_title = tx("중복 파일 찾기").into();
        self.tools_lines.clear();
        self.duplicate_state = None;
        self.photo_state = None;
        self.photo_scanning = false;
        self.duplicate_scanning = true;
        let progress = std::sync::Arc::new(tools::DuplicateProgress::default());
        self.duplicate_progress = Some(progress.clone());
        let shared = self.indexing.shared_index();
        let cache_enabled = self.settings.scan_cache;
        let label = tx("중복 파일 찾는 중… (크기 → 해시)").into();
        self.start_tools(
            move |cancel| {
                let result = if use_index {
                    let collected = {
                        let index = shared.read().unwrap_or_else(|e| e.into_inner());
                        scan_scope::collect_from_index(
                            &index,
                            &scope,
                            scan_scope::ScanTool::Duplicates,
                            cancel,
                            &progress.scanned,
                        )
                    };
                    collected.and_then(|(files, scanned)| {
                        tools::find_duplicates_files_cached(files, scanned, cancel, &progress, cache_enabled, scope.min_size)
                    })
                } else {
                    tools::find_duplicates_roots_cached(
                        &scope.roots,
                        scope.kind.excludes_system(),
                        cancel,
                        &progress,
                        cache_enabled,
                        scope.min_size,
                    )
                };
                match result {
                    Some((groups, scanned)) => Done::Duplicates(scope, groups, scanned),
                    None => Done::Cancelled,
                }
            },
            label,
        );
    }

    pub(crate) fn duplicate_to_basket(&mut self) {
        let Some(state) = &self.duplicate_state else { return };
        let files = state.selected_files();
        if files.is_empty() {
            self.status = tx("담을 중복 파일을 먼저 고르세요").into();
            return;
        }
        self.add_paths_to_basket(files.into_iter().map(|f| (f.path, f.size, false)).collect());
    }

    pub(crate) fn duplicate_to_trash(&mut self) {
        let Some(state) = &self.duplicate_state else { return };
        let files = state.selected_files();
        if files.is_empty() {
            self.status = tx("휴지통으로 보낼 중복 파일을 먼저 고르세요").into();
            return;
        }
        let pairs = exact_verify_pairs(&state.groups, &state.selected);
        let scope = self.scope_summary(&state.scope);
        self.open_cleanup_confirm(tx("중복 파일 휴지통으로 보내기").into(), scope, files, pairs);
    }

    pub(crate) fn duplicate_group_to_trash(&mut self, group_index: usize) {
        let Some(state) = &self.duplicate_state else { return };
        let Some(group) = state.groups.get(group_index) else { return };
        let files: Vec<tools::DupFile> = group.files.iter().enumerate()
            .filter(|(i, f)| *i != group.keep && state.selected.contains(&f.path))
            .map(|(_, f)| f.clone()).collect();
        if files.is_empty() {
            self.status = tx("이 묶음에서 휴지통으로 보낼 파일을 먼저 고르세요").into();
            return;
        }
        let pairs = exact_verify_pairs(std::slice::from_ref(group), &state.selected);
        let scope = format!("{} · {}", self.scope_summary(&state.scope), tx("한 묶음만"));
        self.open_cleanup_confirm(tx("중복 한 묶음 휴지통으로 보내기").into(), scope, files, pairs);
    }

    pub(crate) fn open_cleanup_confirm(
        &mut self,
        title: String,
        scope: String,
        files: Vec<tools::DupFile>,
        verify_pairs: Vec<(tools::DupFile, tools::DupFile)>,
    ) {
        self.dialog_focus = 1;
        self.cleanup_confirm = Some(CleanupConfirm {
            title,
            scope,
            files,
            verify_pairs,
            notice: None,
            verified: false,
        });
        self.input.clear();
        self.input_mode = if self.cleanup_confirm.as_ref().is_some_and(|c| c.needs_count_input()) {
            InputMode::CleanupCount
        } else {
            InputMode::None
        };
    }

    pub(crate) fn cancel_cleanup_confirm(&mut self) {
        self.cleanup_confirm = None;
        if self.input_mode == InputMode::CleanupCount {
            self.input_mode = InputMode::None;
        }
        self.status = tx("휴지통으로 보내기를 취소했습니다. 파일은 그대로입니다").into();
    }

    pub(crate) fn confirm_cleanup_trash(&mut self) {
        let Some(confirm) = self.cleanup_confirm.clone() else { return };
        if confirm.needs_count_input() && self.input.text.trim().parse::<usize>().ok() != Some(confirm.count()) {
            self.status = tf!("안전 확인: 보낼 개수 {}를 그대로 입력하세요", confirm.count());
            return;
        }
        // 완전히 같은 묶음은 보내기 직전에 캐시 없이 새로 해시해 다시 확인한다.
        // 검사 캐시가 낡았어도 다른 파일이 휴지통으로 가지 않게 하는 최종 방어선이다.
        if !confirm.verify_pairs.is_empty() && !confirm.verified {
            if self.tools_busy() {
                return;
            }
            self.cleanup_confirm = None;
            self.input_mode = InputMode::None;
            let progress = std::sync::Arc::new(scan_cache::ScanProgress::default());
            self.cleanup_verify_progress = Some(progress.clone());
            let pairs = confirm.verify_pairs.clone();
            let label = tx("보내기 전에 같은 파일인지 다시 확인 중…").into();
            self.start_tools(
                move |cancel| match duplicates::verify_pairs(&pairs, cancel, &progress) {
                    Some(excluded) => Done::CleanupVerified(Box::new(confirm), excluded),
                    None => Done::CleanupVerifyCancelled(Box::new(confirm)),
                },
                label,
            );
            return;
        }
        self.execute_cleanup_trash(confirm);
    }

    fn execute_cleanup_trash(&mut self, confirm: CleanupConfirm) {
        let paths: Vec<PathBuf> = confirm.files.iter().map(|f| f.path.clone()).collect();
        let path_set: std::collections::HashSet<PathBuf> = paths.iter().cloned().collect();
        self.cleanup_confirm = None;
        self.input_mode = InputMode::None;
        // 영구 삭제는 하지 않는다. 기존 대기열·작업 기록·되돌리기를 그대로 쓴다.
        self.delete(paths, false);
        if let Some(state) = &mut self.duplicate_state {
            state.remove_paths(&path_set);
        }
        if let Some(state) = &mut self.photo_state {
            state.remove_paths(&path_set);
        }
        if let Some(report) = &mut self.space_report {
            report.candidates.retain(|c| !path_set.contains(&c.path));
            report.items.retain(|c| !path_set.contains(&c.path));
            report.large_files.retain(|c| !path_set.contains(&c.path));
        }
        self.space_selected.retain(|p| !path_set.contains(p));
        self.space_review = false;
        self.status = tf!("{}개를 휴지통 작업에 넣었습니다. 되돌리기로 복원할 수 있습니다", confirm.count());
    }

    pub(crate) fn open_photo_cleanup(&mut self) {
        self.open_scan_scope(scan_scope::ScanTool::Photo);
    }

    fn start_photo_scan(&mut self, scope: scan_scope::ScanScope, use_index: bool) {
        self.tools_title = tx("그림 정리").into();
        self.tools_lines.clear();
        self.duplicate_state = None;
        self.duplicate_scanning = false;
        self.photo_state = None;
        self.photo_scanning = true;
        let progress = std::sync::Arc::new(photo_cleanup::PhotoProgress::default());
        self.photo_progress = Some(progress.clone());
        let shared = self.indexing.shared_index();
        let cache_enabled = self.settings.scan_cache;
        let label = tx("그림 정리 검사 중…").into();
        self.start_tools(
            move |cancel| {
                let result = if use_index {
                    let collected = {
                        let index = shared.read().unwrap_or_else(|e| e.into_inner());
                        scan_scope::collect_from_index(
                            &index,
                            &scope,
                            scan_scope::ScanTool::Photo,
                            cancel,
                            &progress.scan.scanned,
                        )
                    };
                    collected.and_then(|(files, _)| {
                        photo_cleanup::scan_photo_cleanup_files(&scope, files, cancel, &progress, cache_enabled)
                    })
                } else {
                    photo_cleanup::scan_photo_cleanup_scope(&scope, cancel, &progress, cache_enabled)
                };
                match result {
                    Some(state) => Done::PhotoCleanup(Box::new(state)),
                    None => Done::Cancelled,
                }
            },
            label,
        );
    }

    /// 중간 결과를 먼저 보여 준 뒤 비슷한 그림 검사를 이어서 돌린다.
    pub(crate) fn start_photo_similar(&mut self) {
        let Some(state) = &mut self.photo_state else { return };
        if state.similar_running || state.similar_pending.is_empty() {
            return;
        }
        let root = state.root.clone();
        let pending = std::mem::take(&mut state.similar_pending);
        state.similar_running = true;
        let progress = std::sync::Arc::new(photo_cleanup::PhotoProgress::default());
        progress.similar_total.store(pending.len(), std::sync::atomic::Ordering::Relaxed);
        self.photo_progress = Some(progress.clone());
        let cache_enabled = self.settings.scan_cache;
        self.start_tools(
            move |cancel| {
                match photo_cleanup::scan_similar(&root, pending.clone(), cancel, &progress, cache_enabled) {
                    Some((groups, checked)) => Done::PhotoSimilar(groups, checked),
                    None => Done::PhotoSimilarCancelled(pending),
                }
            },
            tx("비슷한 그림 후보 확인 중…").into(),
        );
    }

    pub(crate) fn photo_to_basket(&mut self) {
        let Some(state) = &self.photo_state else { return };
        let files = state.selected_files();
        if files.is_empty() {
            self.status = tx("담을 그림을 먼저 고르세요").into();
            return;
        }
        self.add_paths_to_basket(files.into_iter().map(|f| (f.path, f.size, false)).collect());
    }

    pub(crate) fn photo_to_trash(&mut self) {
        let Some(state) = &self.photo_state else { return };
        let files = state.selected_files();
        if files.is_empty() {
            self.status = tx("휴지통으로 보낼 그림을 먼저 고르세요").into();
            return;
        }
        // 완전히 같은 그림만 재검증한다. 비슷한 그림·정리 후보는 사용자가
        // 눈으로 고른 것이라 같은 파일인지 해시로 따지지 않는다.
        let pairs = exact_verify_pairs(&state.exact.groups, &state.exact.selected);
        let scope = self.scope_summary(&state.scope);
        self.open_cleanup_confirm(tx("그림 휴지통으로 보내기").into(), scope, files, pairs);
    }

    pub(crate) fn photo_group_to_trash(&mut self, group_index: usize) {
        let Some(state) = &self.photo_state else { return };
        let Some(group) = state.exact.groups.get(group_index) else { return };
        let files: Vec<tools::DupFile> = group.files.iter().enumerate()
            .filter(|(i, f)| *i != group.keep && state.exact.selected.contains(&f.path))
            .map(|(_, f)| f.clone()).collect();
        if files.is_empty() {
            self.status = tx("이 묶음에서 휴지통으로 보낼 그림을 먼저 고르세요").into();
            return;
        }
        let pairs = exact_verify_pairs(std::slice::from_ref(group), &state.exact.selected);
        let scope = format!("{} · {}", self.scope_summary(&state.scope), tx("한 묶음만"));
        self.open_cleanup_confirm(tx("그림 한 묶음 휴지통으로 보내기").into(), scope, files, pairs);
    }

    pub(crate) fn photo_reveal_path(&self, id: &str) -> Option<PathBuf> {
        let state = self.photo_state.as_ref()?;
        let rest = id.strip_prefix("photo_reveal:")?;
        let mut parts = rest.split(':');
        let kind = parts.next()?;
        let first = parts.next()?.parse::<usize>().ok()?;
        match kind {
            "exact" => {
                let second = parts.next()?.parse::<usize>().ok()?;
                state.exact.groups.get(first)?.files.get(second).map(|f| f.path.clone())
            }
            "similar" => {
                let second = parts.next()?.parse::<usize>().ok()?;
                state.similar.get(first)?.files.get(second).map(|f| f.path.clone())
            }
            "candidate" => state.candidates.get(first).map(|c| c.file.path.clone()),
            _ => None,
        }
    }

    pub(crate) fn compare_folders(&mut self) {
        if self.tools_busy() {
            return;
        }
        if self.panels.len() < 2 {
            self.status = tx("비교할 반대 패널이 없습니다").into();
            return;
        }
        let a = self.active;
        let b = (a + 1) % self.panels.len();
        let (left, right) = (self.panels[a].path().clone(), self.panels[b].path().clone());
        let real = |i: usize| {
            self.panels[i].archive_inner().is_none() && !self.panels[i].is_mypc() && !network::is_server_path(self.panels[i].path())
        };
        if !real(a) || !real(b) {
            self.status = tx("두 패널 모두 실제 폴더여야 비교할 수 있습니다").into();
            return;
        }
        self.tools_title = tx("폴더 비교").into();
        self.tools_lines = vec![tx("폴더 비교 중…").into()];
        self.tools_open = true;
        let label = tx("폴더 비교 중…").into();
        self.start_tools(
            move |cancel| match tools::compare_dirs_cancel(&left, &right, cancel) {
                Some(report) => Done::Compared(left, right, report),
                None => Done::Cancelled,
            },
            label,
        );
    }

    fn apply_tools(&mut self, done: Done) {
        match done {
            Done::Cancelled => {
                if self.space_open {
                    if let Some(root) = self.space_pending_root.take() {
                        let large_tab = self.space_large_tab;
                        self.space_progress = None;
                        self.start_space(root, large_tab);
                        return;
                    }
                }
                self.scan_choice = None;
                self.scan_scope_current = None;
                self.space_progress = None;
                self.duplicate_scanning = false;
                self.duplicate_progress = None;
                self.photo_scanning = false;
                self.photo_progress = None;
                self.cleanup_verify_progress = None;
                self.tools_title = tx("도구").into();
                self.tools_lines.clear();
                self.tools_notice = Some(tx("취소했습니다. 검사는 중단됐고 파일은 바뀌지 않았습니다").into());
                self.status = tx("도구 작업을 취소했습니다").into();
            }
            Done::CleanupVerified(confirm, excluded) => {
                self.cleanup_verify_progress = None;
                let mut confirm = *confirm;
                if excluded.is_empty() {
                    self.execute_cleanup_trash(confirm);
                } else {
                    let excluded_set: std::collections::HashSet<PathBuf> = excluded.iter().cloned().collect();
                    confirm.files.retain(|f| !excluded_set.contains(&f.path));
                    confirm.verify_pairs.retain(|(f, _)| !excluded_set.contains(&f.path));
                    confirm.verified = true;
                    let names: Vec<String> = excluded
                        .iter()
                        .take(3)
                        .map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()))
                        .collect();
                    confirm.notice = Some(tf!(
                        "다시 확인해 보니 남길 파일과 내용이 달라 {}개를 제외했습니다: {}",
                        excluded.len(),
                        names.join(", ")
                    ));
                    if confirm.files.is_empty() {
                        self.status = tx("다시 확인한 결과 보낼 파일이 없습니다. 파일은 그대로입니다").into();
                        self.tools_notice = confirm.notice.clone();
                        self.tools_open = true;
                    } else {
                        self.dialog_focus = 1;
                        self.input.clear();
                        self.input_mode = if confirm.needs_count_input() {
                            InputMode::CleanupCount
                        } else {
                            InputMode::None
                        };
                        self.status = tx("내용이 다른 파일을 제외했습니다. 남은 개수를 확인하세요").into();
                        self.cleanup_confirm = Some(confirm);
                    }
                }
            }
            Done::CleanupVerifyCancelled(confirm) => {
                self.cleanup_verify_progress = None;
                self.dialog_focus = 1;
                self.input.clear();
                self.input_mode = if confirm.needs_count_input() {
                    InputMode::CleanupCount
                } else {
                    InputMode::None
                };
                self.cleanup_confirm = Some(*confirm);
                self.status = tx("다시 확인을 취소했습니다. 파일은 그대로입니다").into();
            }
            Done::Space(report) => {
                if let Some(root) = self.space_pending_root.take() {
                    if root != report.root {
                        let large_tab = self.space_large_tab;
                        self.space_progress = None;
                        self.start_space(root, large_tab);
                        return;
                    }
                }
                if self.space_root.as_ref() != Some(&report.root) {
                    return;
                }
                self.space_progress = None;
                self.status = tf!("공간 정리: {} · 파일 {}개", fmt_size(report.total), report.scanned);
                self.space_report = Some(report);
                self.space_open = true;
            }
            Done::Exported(path, Ok(())) => {
                self.status = tf!("목록 내보내기 완료: {}", path.display());
                self.refresh_all();
            }
            Done::Exported(_, Err(e)) => {
                self.status = tf!("목록 내보내기 실패: {e}"; e);
            }
            Done::Duplicates(scope, groups, scanned) => {
                self.scan_scope_current = None;
                let mut state = duplicates::DuplicateState::new(scope.first_root(), scanned, groups);
                state.scope = scope;
                let wasted = state.reclaimable();
                let group_count = state.groups.len();
                self.duplicate_state = Some(state);
                self.duplicate_scanning = false;
                self.duplicate_progress = None;
                self.tools_title = tx("중복 파일 찾기").into();
                self.tools_lines.clear();
                self.tools_open = true;
                self.status = tf!("{}개 파일 중 중복 {}묶음 · 아낄 수 있는 공간 {}", scanned, group_count, fmt_size(wasted));
            }
            Done::PhotoCleanup(state) => {
                self.scan_scope_current = None;
                let scanned = state.scanned;
                let exact_groups = state.exact.groups.len();
                let similar_groups = state.similar.len();
                let candidate_total = state.candidate_total;
                let (selected_count, selected_size) = state.selected_summary();
                self.photo_state = Some(*state);
                self.photo_scanning = false;
                self.tools_title = tx("그림 정리").into();
                self.tools_lines.clear();
                self.tools_open = true;
                self.status = tf!(
                    "그림 {}개 검사 · 같은 그림 {}묶음 · 정리 후보 {}개 · 선택 {}개 · {} · 비슷한 그림은 뒤에서 확인 중입니다",
                    scanned,
                    exact_groups,
                    candidate_total,
                    selected_count,
                    fmt_size(selected_size)
                );
                let _ = similar_groups;
                self.start_photo_similar();
            }
            Done::PhotoSimilar(groups, checked) => {
                if let Some(state) = &mut self.photo_state {
                    // 검사 중에 휴지통으로 보낸 파일은 결과에 남기지 않는다.
                    state.similar = groups
                        .into_iter()
                        .map(|mut group| {
                            group.files.retain(|f| f.path.exists());
                            group
                        })
                        .filter(|group| group.files.len() > 1)
                        .collect();
                    state.similar_checked = checked;
                    state.similar_running = false;
                    state.similar_pending.clear();
                    self.status = tf!("비슷한 그림 {}묶음 확인 완료", state.similar.len());
                }
                self.photo_progress = None;
                self.tools_title = tx("그림 정리").into();
                self.tools_open = true;
            }
            Done::PhotoSimilarCancelled(pending) => {
                if let Some(state) = &mut self.photo_state {
                    state.similar_running = false;
                    state.similar_pending = pending;
                }
                self.photo_progress = None;
                self.tools_title = tx("그림 정리").into();
                self.tools_open = true;
                self.tools_notice = Some(tx("비슷한 그림 검사를 취소했습니다. 같은 그림과 정리 후보는 그대로 볼 수 있습니다").into());
                self.status = tx("비슷한 그림 검사를 취소했습니다").into();
            }
            Done::Compared(left, right, report) => {
                let mut lines = vec![
                    format!("{}  ↔  {}", left.display(), right.display()),
                    tf!(
                        "왼쪽에만 {}개 · 오른쪽에만 {}개 · 다름 {}개 · 같음 {}개",
                        report.only_left.len(),
                        report.only_right.len(),
                        report.different.len(),
                        report.same
                    ),
                ];
                for (mark, list) in [
                    (tx("[왼쪽에만]"), &report.only_left),
                    (tx("[오른쪽에만]"), &report.only_right),
                    (tx("[다름]"), &report.different),
                ] {
                    if !list.is_empty() {
                        lines.push(mark.into());
                        lines.extend(list.iter().map(|rel| format!("    {rel}")));
                    }
                }
                self.tools_title = tx("폴더 비교").into();
                self.tools_lines = lines;
                self.tools_open = true;
                self.status = tf!(
                    "왼쪽에만 {}개 · 오른쪽에만 {}개 · 다름 {}개 · 같음 {}개",
                    report.only_left.len(),
                    report.only_right.len(),
                    report.different.len(),
                    report.same
                );
                // 왼쪽 패널에서 다른 항목을 골라 둔다.
                let names: std::collections::HashSet<&str> = report
                    .only_left
                    .iter()
                    .chain(&report.different)
                    .map(|rel| tools::top_name(rel))
                    .collect();
                let a = self.active;
                if self.panels[a].path() == &left {
                    self.panels[a].selected = (0..self.panels[a].entries.len())
                        .filter(|&i| names.contains(self.panels[a].entries[i].name.as_str()))
                        .collect();
                }
            }
        }
    }

    // ------------------------------------------------------------ 작업공간

    pub(crate) fn save_workspace(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let ws = tools::Workspace {
            name: name.to_string(),
            panels: self
                .panels
                .iter()
                .map(|p| {
                    let tabs = p
                        .tabs
                        .iter()
                        .map(|t| {
                            if t.archive_inner.is_some() {
                                t.path.parent().map(PathBuf::from).unwrap_or_else(|| t.path.clone())
                            } else {
                                t.path.clone()
                            }
                        })
                        .collect();
                    (p.tab, tabs)
                })
                .collect(),
        };
        // 같은 이름이면 갈아 끼운다.
        self.settings
            .workspaces
            .retain(|old| tools::workspace_decode(old).is_none_or(|w| w.name != name));
        self.settings.workspaces.push(tools::workspace_encode(&ws));
        self.save_settings();
        self.status = tf!("작업공간 저장: {name}"; name);
    }

    pub(crate) fn restore_workspace(&mut self, index: usize) {
        let Some(ws) = self.settings.workspaces.get(index).and_then(|text| tools::workspace_decode(text)) else {
            return;
        };
        let count = ws.panels.len().clamp(1, crate::settings::MAX_PANELS);
        self.set_panel_count(count);
        let (h, s) = (self.show_hidden(), self.sort());
        for (i, (current, tabs)) in ws.panels.into_iter().take(count).enumerate() {
            let wanted = tabs.get(current).cloned();
            let open: Vec<PathBuf> = tabs
                .into_iter()
                .filter(|p| session::openable(p) || network::parse(&p.to_string_lossy()).is_some())
                .collect();
            if open.is_empty() {
                continue;
            }
            self.panels[i].tab = wanted.and_then(|w| open.iter().position(|p| *p == w)).unwrap_or(0);
            self.panels[i].tabs = open
                .into_iter()
                .map(|path| Tab { path, archive_inner: None, back: vec![], fwd: vec![] })
                .collect();
            // UNC 탭은 비동기로 열어 보고, 로컬은 바로 읽는다.
            if network::is_unc(self.panels[i].path()) {
                let path = self.panels[i].path().clone();
                self.open_unc(i, path);
            } else {
                self.panels[i].reload(h, &s);
            }
        }
        self.active = self.active.min(count - 1);
        self.last_paths = self.panels.iter().map(|p| p.path().clone()).collect();
        self.tools_open = false;
        self.status = tf!("작업공간 복원: {}", ws.name);
    }

    pub(crate) fn delete_workspace(&mut self, index: usize) {
        if index < self.settings.workspaces.len() {
            let gone = self.settings.workspaces.remove(index);
            let name = tools::workspace_decode(&gone).map(|w| w.name).unwrap_or_default();
            self.save_settings();
            self.status = tf!("작업공간 삭제: {name}"; name);
        }
    }

    pub(crate) fn add_ext_rule(&mut self, text: &str) {
        match tools::parse_ext_rule(text) {
            Some(rule) => {
                self.settings.ext_colors.retain(|old| *old != rule);
                self.settings.ext_colors.insert(0, rule.clone());
                self.save_settings();
                self.status = tf!("확장자 색상 규칙 추가: {rule}"; rule);
            }
            None => {
                self.status = tx("규칙을 알아보지 못했습니다. 예: jpg,png=#e5c07b").into();
            }
        }
    }


    // ------------------------------------------------------------ 공간 정리

    /// 사용량 지도 기본 대상은 현재 폴더. 내 PC에서는 고른 드라이브가 기본이다.
    fn space_target(&self) -> Option<PathBuf> {
        let panel = &self.panels[self.active];
        if panel.archive_inner().is_some() || network::is_server_path(panel.path()) {
            return None;
        }
        if panel.is_mypc() {
            return panel.cursor.and_then(|i| panel.entries.get(i)).map(|e| PathBuf::from(&e.name)).filter(|p| p.is_dir());
        }
        Some(panel.path().clone())
    }

    pub(crate) fn open_space(&mut self, large_tab: bool) {
        let Some(root) = self.space_target() else {
            self.status = tx("이 위치에서는 공간 정리를 열 수 없습니다").into();
            return;
        };
        let panel = &self.panels[self.active];
        self.space_current_folder = if panel.is_mypc() { None } else { Some(panel.path().clone()) };
        self.space_selected_folder = panel.selected_paths().into_iter().find(|p| p.is_dir());
        self.scan_choice = None;
        self.tools_open = false;
        self.space_history.clear();
        self.space_expanded.clear();
        self.start_space(root, large_tab);
    }

    pub(crate) fn start_space(&mut self, root: PathBuf, large_tab: bool) {
        self.space_open = true;
        self.space_large_tab = large_tab;
        self.space_root = Some(root.clone());
        self.space_report = None;
        self.space_selected.clear();
        self.space_review = false;
        if self.tools_rx.is_some() {
            // 대상을 바꾸면 돌던 검사를 취소하고, 취소가 끝나면 새 대상만 검사한다.
            self.space_pending_root = Some(root);
            self.cancel_tools();
            self.status = tx("대상을 바꿔 다시 검사합니다").into();
            return;
        }
        self.space_pending_root = None;
        let progress = std::sync::Arc::new(space::SpaceProgress::default());
        self.space_progress = Some(progress.clone());
        let use_index = self.indexing.ready_for_sizes(&root);
        self.space_from_index = use_index;
        let shared = self.indexing.shared_index();
        let label = tx("공간 사용량 계산 중…").into();
        self.start_tools(
            move |cancel| {
                if use_index {
                    let report = {
                        let index = shared.read().unwrap_or_else(|e| e.into_inner());
                        index.space_usage(&root)
                    };
                    if let Some(report) = report {
                        progress.scanned.store(report.scanned, std::sync::atomic::Ordering::Relaxed);
                        progress.bytes.store(report.total, std::sync::atomic::Ordering::Relaxed);
                        return Done::Space(report);
                    }
                }
                match space::scan(&root, cancel, &progress) {
                    Some(report) => Done::Space(report),
                    None => Done::Cancelled,
                }
            },
            label,
        );
    }

    pub(crate) fn space_trash_selected(&mut self) {
        let Some(report) = &self.space_report else { return };
        let files: Vec<tools::DupFile> = report
            .candidates
            .iter()
            .filter(|c| c.grade != space::SafetyGrade::SystemExcluded && self.space_selected.contains(&c.path))
            .map(|c| tools::DupFile { path: c.path.clone(), size: c.size, modified: c.secs })
            .collect();
        if files.is_empty() {
            self.status = tx("정리 후보를 먼저 고르세요").into();
            return;
        }
        let scope = format!("{} · {}", tx("디스크 사용량 지도"), report.root.display());
        self.open_cleanup_confirm(tx("정리 후보 휴지통으로 보내기").into(), scope, files, Vec::new());
    }

    pub(crate) fn toggle_space_expand(&mut self, path: PathBuf) {
        if !self.space_expanded.remove(&path) {
            self.space_expanded.insert(path.clone());
            if !self.space_tree_children.contains_key(&path) && !self.space_tree_loading.contains(&path) {
                self.space_tree_loading.insert(path.clone());
                let (tx, rx) = std::sync::mpsc::channel();
                self.space_tree_rx = Some(rx);
                std::thread::spawn(move || {
                    let progress = space::SpaceProgress::default();
                    let cancel = std::sync::atomic::AtomicBool::new(false);
                    let items = space::scan(&path, &cancel, &progress)
                        .map(|report| report.items)
                        .unwrap_or_default();
                    let _ = tx.send((path, items));
                });
            }
        }
    }

    pub(crate) fn space_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.space_open {
            return None;
        }
        let t = self.theme.clone();
        let size = window.viewport_size();
        let width = (f32::from(size.width) - 40.).clamp(560., 1040.);
        let height = (f32::from(size.height) - 90.).clamp(380., 720.);
        let root = self.space_report.as_ref().map(|r| r.root.display().to_string()).or_else(|| self.space_root.as_ref().map(|p| p.display().to_string())).unwrap_or_default();
        let tab = |id: &'static str, label: &'static str, active: bool, cx: &mut Context<Self>| {
            ui_panel::small_button(&t, id)
                .when(active, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                .child(ui_panel::button_label(tx(label), active))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.action(id, cx);
                    cx.notify();
                }))
        };
        let mut body: Vec<AnyElement> = Vec::new();
        {
            let basis = if self.space_progress.is_some() {
                if self.space_from_index { tx("색인 기준") } else { tx("직접 검사") }
            } else if let Some(report) = &self.space_report {
                if report.from_index { tx("색인 기준") } else { tx("직접 검사") }
            } else {
                tx("직접 검사")
            };
            let (total_text, count_text) = if let Some(report) = &self.space_report {
                (fmt_size(report.total), report.scanned)
            } else if let Some(progress) = &self.space_progress {
                (
                    fmt_size(progress.bytes.load(std::sync::atomic::Ordering::Relaxed)),
                    progress.scanned.load(std::sync::atomic::Ordering::Relaxed),
                )
            } else {
                (fmt_size(0), 0)
            };
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(tf!("대상 {}", root.clone())))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("검사 기준 {} · 총 {} · 파일 {}개", basis, total_text, count_text)))
                    .when_some(self.space_report.as_ref().filter(|r| r.skipped_folders > 0 || r.read_errors > 0), |d, report| {
                        d.child(div().text_size(px(12.5)).text_color(t.muted).child(tf!(
                            "부분 검사: 권한 등으로 건너뛴 폴더 {}개 · 읽기 오류 {}개",
                            report.skipped_folders,
                            report.read_errors
                        )))
                    })
                    .into_any_element(),
            );
        }
        if let Some(progress) = &self.space_progress {
            let scanned = progress.scanned.load(std::sync::atomic::Ordering::Relaxed);
            let bytes = progress.bytes.load(std::sync::atomic::Ordering::Relaxed);
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(tx("공간 사용량 계산 중…")))
                    .child(div().text_color(t.muted).child(tf!("파일 {}개 · {}", scanned, fmt_size(bytes))))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("취소할 수 있습니다. 삭제는 하지 않습니다. 취소해도 지금까지 찾은 결과는 남습니다")))
                    .into_any_element(),
            );
            if let Ok(slot) = progress.partial.lock() {
                if let Some(partial) = slot.as_ref() {
                    body.push(div().font_weight(FontWeight::BOLD).child(tx("지금까지 찾은 큰 항목 (중간 결과)")).into_any_element());
                    for item in partial.items.iter().take(12) {
                        let percent = if partial.total > 0 { item.size as f64 * 100.0 / partial.total as f64 } else { 0.0 };
                        body.push(
                            div()
                                .flex()
                                .flex_row()
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(t.border)
                                .child(div().w(px(180.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(item.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| item.path.display().to_string())))
                                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(item.path.display().to_string()))
                                .child(div().w(px(92.)).flex_none().child(fmt_size(item.size)))
                                .child(div().w(px(76.)).flex_none().text_color(t.muted).child(tf!("전체 {}%", format!("{percent:.1}"))))
                                .into_any_element(),
                        );
                    }
                }
            }
        } else if let Some(report) = &self.space_report {
            let source = if report.from_index {
                tx("색인 기준")
            } else if report.partial {
                tx("일부 폴더를 읽지 못했습니다")
            } else {
                tx("지금 훑은 값")
            };
            body.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(fmt_size(report.total)))
                    .child(div().text_color(t.muted).child(tf!("파일 {}개 · {}", report.scanned, source)))
                    .into_any_element(),
            );
            // 필터와 정리 후보. 후보는 기본 선택 0개이며 이유·날짜·안전 등급을 함께 본다.
            {
                let query = if self.input_mode == InputMode::SpaceSearch {
                    self.input.text.clone()
                } else {
                    self.space_query.clone()
                };
                let kind_labels = ["전체 종류", "영상", "그림", "음성", "압축", "문서", "기타"];
                let mut filter_row = div().flex().flex_row().flex_wrap().items_center().gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(tx("필터")));
                for (i, label) in kind_labels.iter().enumerate() {
                    let id = format!("space_kind:{i}");
                    filter_row = filter_row.child(
                        ui_panel::small_button(&t, ("space-kind", i))
                            .when(self.space_kind_filter as usize == i, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                            .child(tx(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&id, cx);
                                cx.notify();
                            })),
                    );
                }
                let size_label = if self.space_min_size == 0 {
                    tx("크기 전체").to_string()
                } else {
                    tf!("{} 이상", fmt_size(self.space_min_size))
                };
                let age_label = if self.space_min_age_days == 0 {
                    tx("오래된 정도 전체").to_string()
                } else {
                    tf!("{}일 이상 오래됨", self.space_min_age_days)
                };
                filter_row = filter_row
                    .child(ui_panel::small_button(&t, "space_size_cycle").child(size_label).on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_size_cycle", cx);
                        cx.notify();
                    })))
                    .child(ui_panel::small_button(&t, "space_age_cycle").child(age_label).on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_age_cycle", cx);
                        cx.notify();
                    })))
                    .child(ui_panel::small_button(&t, "space_search").child(if query.is_empty() {
                        tx("검색").to_string()
                    } else {
                        tf!("검색: {}", query)
                    }).on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_search", cx);
                        cx.notify();
                    })));
                if self.input_mode == InputMode::SpaceSearch {
                    filter_row = filter_row.child(
                        div().px_2().py_1().rounded(px(6.)).border_1().border_color(t.accent).bg(t.header_bg)
                            .child(format!("{}▏", self.input.text)),
                    );
                }
                body.push(filter_row.into_any_element());
                body.push(
                    div().text_size(px(12.5)).text_color(t.muted).child(tx(
                        "색 구분: 영상 파랑 · 그림 초록 · 음성 보라 · 압축 주황 · 문서 청록 · 폴더/기타 회색",
                    )).into_any_element(),
                );

                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let matches = |path: &PathBuf, size: u64, secs: u64, is_dir: bool| {
                    let kind_ok = match self.space_kind_filter {
                        0 => true,
                        1 => !is_dir && space::file_kind(path) == space::FileKind::Video,
                        2 => !is_dir && space::file_kind(path) == space::FileKind::Image,
                        3 => !is_dir && space::file_kind(path) == space::FileKind::Audio,
                        4 => !is_dir && space::file_kind(path) == space::FileKind::Archive,
                        5 => !is_dir && space::file_kind(path) == space::FileKind::Document,
                        _ => is_dir || space::file_kind(path) == space::FileKind::Other,
                    };
                    kind_ok
                        && size >= self.space_min_size
                        && (self.space_min_age_days == 0
                            || now_secs.saturating_sub(secs) >= self.space_min_age_days * 86_400)
                        && (query.is_empty()
                            || path.to_string_lossy().to_lowercase().contains(&query.to_lowercase()))
                };
                let shown_candidates: Vec<(usize, &space::CleanupCandidate)> = report
                    .candidates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| matches(&c.path, c.size, c.secs, c.is_dir))
                    .collect();
                let selected: Vec<&space::CleanupCandidate> = report
                    .candidates
                    .iter()
                    .filter(|c| c.grade != space::SafetyGrade::SystemExcluded && self.space_selected.contains(&c.path))
                    .collect();
                let selected_size: u64 = selected.iter().map(|c| c.size).sum();
                body.push(
                    div().flex().flex_row().items_center().gap_2()
                        .child(div().flex_1().font_weight(FontWeight::BOLD).child(tf!(
                            "정리 후보 추천 {}개 · 고른 것 {}개 · {}",
                            shown_candidates.len(),
                            selected.len(),
                            fmt_size(selected_size)
                        )))
                        .child(ui_panel::small_button(&t, "space_review").child(tx("선택 항목 검토")).on_click(cx.listener(|this, _, _, cx| {
                            this.action("space_review", cx);
                            cx.notify();
                        })))
                        .into_any_element(),
                );
                body.push(div().text_size(px(12.5)).text_color(t.muted).child(tx(
                    "이름만으로 지워도 된다고 단정하지 않습니다. 이유와 마지막 수정 날짜를 보고 직접 고르세요. 기본 선택은 0개입니다",
                )).into_any_element());
                if self.space_review {
                    let mut review = div().flex().flex_col().gap_2().p_3().rounded(px(10.)).border_1()
                        .border_color(t.accent).bg(t.header_bg)
                        .child(div().font_weight(FontWeight::BOLD).child(tf!(
                            "선택 항목 검토 · {}개 · 합계 {}",
                            selected.len(),
                            fmt_size(selected_size)
                        )));
                    for cand in selected.iter().take(30) {
                        review = review.child(div().overflow_hidden().whitespace_nowrap().text_ellipsis()
                            .child(format!("{} · {}", fmt_size(cand.size), cand.path.display())));
                    }
                    if selected.len() > 30 {
                        review = review.child(div().text_color(t.muted).child(tf!("외 {}개", selected.len() - 30)));
                    }
                    review = review.child(
                        ui_panel::small_button(&t, "space_trash_selected")
                            .child(tx("검토한 항목 휴지통으로 보내기"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.action("space_trash_selected", cx);
                                cx.notify();
                            })),
                    );
                    body.push(review.into_any_element());
                }
                for (i, cand) in shown_candidates.iter().take(40) {
                    let select = format!("space_select:{i}");
                    let checked = self.space_selected.contains(&cand.path);
                    let selectable = cand.grade != space::SafetyGrade::SystemExcluded;
                    body.push(
                        div().flex_none().flex().flex_row().items_center().gap_2().px_2().py_1()
                            .rounded(px(8.)).border_1().border_color(t.border)
                            .child(
                                ui_panel::small_button(&t, ("space-select", *i))
                                    .when(checked, |d| d.bg(t.selected_bg).text_color(t.selected_text))
                                    .when(!selectable, |d| d.text_color(t.disabled))
                                    .child(if checked { "✓" } else { "○" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if selectable {
                                            this.action(&select, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(div().w(px(92.)).flex_none().font_weight(FontWeight::SEMIBOLD).child(fmt_size(cand.size)))
                            .child(
                                div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(1.))
                                    .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(cand.path.display().to_string()))
                                    .child(div().text_size(px(12.)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis()
                                        .child(tf!("{} · 마지막 수정 {}", tx(cand.reason), fmt_date(cand.secs)))),
                            )
                            .child(div().flex_none().px_2().py_1().rounded(px(6.)).bg(t.header_bg)
                                .child(tx(cand.grade.label())))
                            .into_any_element(),
                    );
                }
                if shown_candidates.is_empty() {
                    body.push(div().text_color(t.muted).child(tx("필터에 맞는 정리 후보가 없습니다")).into_any_element());
                }
            }
            if self.space_large_tab {
                body.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("고른 대상 아래 큰 파일 상위 목록입니다. 이름 검색의 size: 조건과는 별도입니다")).into_any_element());
                for (i, item) in report.large_files.iter().enumerate() {
                    let reveal = format!("space_reveal:large:{i}");
                    let basket = format!("space_basket:large:{i}");
                    body.push(
                        div()
                            .flex_none()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.border)
                            .child(div().w(px(92.)).flex_none().font_weight(FontWeight::SEMIBOLD).child(fmt_size(item.size)))
                            .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(item.path.display().to_string()))
                            .child(div().w(px(118.)).flex_none().text_color(t.muted).child(fmt_date(item.secs)))
                            .child(ui_panel::small_button(&t, ("space-reveal-large", i)).child(tx("위치 열기")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&reveal, cx);
                                cx.notify();
                            })))
                            .child(ui_panel::small_button(&t, ("space-basket-large", i)).child(tx("바구니에 담기")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&basket, cx);
                                cx.notify();
                            })))
                            .into_any_element(),
                    );
                }
                if report.large_files.is_empty() {
                    body.push(div().text_color(t.muted).child(tx("큰 파일이 없습니다")).into_any_element());
                }
            } else {
                // 막대: 길이는 전체 대비 비율 그대로다. 배경 전체 너비가 100%다.
                for (i, item) in report.items.iter().take(24).enumerate() {
                    let ratio = if report.total > 0 {
                        (item.size as f32 / report.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let percent = ratio as f64 * 100.0;
                    let name = item.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| item.path.display().to_string());
                    let open = if item.is_dir {
                        format!("space_drill:{i}")
                    } else {
                        format!("space_reveal:item:{i}")
                    };
                    let color = if item.is_dir {
                        0x8a8f98u32
                    } else {
                        match space::file_kind(&item.path) {
                            space::FileKind::Video => 0x3a7bd5,
                            space::FileKind::Image => 0x2f9e6e,
                            space::FileKind::Audio => 0x7c6bd9,
                            space::FileKind::Archive => 0xe07a5f,
                            space::FileKind::Document => 0x3aa6a0,
                            space::FileKind::Other => 0x8a8f98,
                        }
                    };
                    let tip_text: gpui::SharedString = format!(
                        "{} · {} · 전체 {:.1}%",
                        item.path.display(),
                        fmt_size(item.size),
                        percent
                    )
                    .into();
                    let bar = div()
                        .id(("space-map", i))
                        .flex_none()
                        .relative()
                        .h(px(38.))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(t.border)
                        .bg(t.header_bg)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.action(&open, cx);
                            cx.notify();
                        }))
                        .child(div().absolute().left(px(0.)).top(px(0.)).h_full().w(relative(ratio)).bg(rgba((color << 8) | 0x66)))
                        .child(
                            div()
                                .relative()
                                .h_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .text_color(t.text)
                                .child(div().w(px(180.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(name))
                                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(item.path.display().to_string()))
                                .child(div().w(px(92.)).flex_none().text_right().font_weight(FontWeight::SEMIBOLD).child(fmt_size(item.size)))
                                .child(div().w(px(76.)).flex_none().text_color(t.muted).child(tf!("전체 {}%", format!("{percent:.1}")))),
                        );
                    body.push(ui_panel::with_tip(bar, &t, tip_text).into_any_element());
                }
                body.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("폴더 막대를 누르면 그 폴더 안으로 들어가 하부를 봅니다")).into_any_element());
                body.push(div().flex_none().pt_2().font_weight(FontWeight::BOLD).child(tx("하부 트리")).into_any_element());
                body.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("▶를 누르면 하위 항목을 펼치고, 폴더 이름을 누르면 안으로 들어갑니다")).into_any_element());
                for (i, item) in report.items.iter().take(40).enumerate() {
                    let percent = if report.total > 0 { item.size as f64 * 100.0 / report.total as f64 } else { 0.0 };
                    let ratio = (percent / 100.0).clamp(0.0, 1.0) as f32;
                    let name = item.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| item.path.display().to_string());
                    let expanded = self.space_expanded.contains(&item.path);
                    let expand = format!("space_expand:{i}");
                    let drill = format!("space_drill:{i}");
                    body.push(
                        div().flex_none().relative().h(px(34.)).rounded(px(8.)).overflow_hidden().border_1().border_color(t.border).bg(t.header_bg)
                            .child(div().absolute().left(px(0.)).top(px(0.)).h_full().w(relative(ratio)).bg(rgba(0x3a7bd566)))
                            .child(
                                div().relative().h_full().flex().flex_row().items_center().gap_2().px_2()
                                    .child(if item.is_dir {
                                        ui_panel::small_button(&t, ("space-expand", i))
                                            .child(if expanded { "▼" } else { "▶" })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.action(&expand, cx);
                                                cx.notify();
                                            }))
                                            .into_any_element()
                                    } else {
                                        div().w(px(24.)).flex_none().into_any_element()
                                    })
                                    .child(
                                        div().id(("space-tree-name", i)).w(px(200.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD)
                                            .when(item.is_dir, |d| d.cursor_pointer())
                                            .child(name)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.action(&drill, cx);
                                                cx.notify();
                                            })),
                                    )
                                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(item.path.display().to_string()))
                                    .child(div().w(px(92.)).flex_none().text_right().font_weight(FontWeight::SEMIBOLD).child(fmt_size(item.size)))
                                    .child(div().w(px(76.)).flex_none().text_color(t.muted).child(tf!("전체 {}%", format!("{percent:.1}")))),
                            )
                            .into_any_element(),
                    );
                    if expanded {
                        if self.space_tree_loading.contains(&item.path) {
                            body.push(div().pl(px(36.)).text_color(t.muted).child(tx("하위 항목 읽는 중…")).into_any_element());
                        } else if let Some(children) = self.space_tree_children.get(&item.path) {
                            for child in children.iter().take(30) {
                                let child_percent = if report.total > 0 { child.size as f64 * 100.0 / report.total as f64 } else { 0.0 };
                                let child_ratio = (child_percent / 100.0).clamp(0.0, 1.0) as f32;
                                let child_name = child.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| child.path.display().to_string());
                                let drill_path = format!("space_drill_path:{}", child.path.display());
                                body.push(
                                    div().flex_none().relative().h(px(32.)).ml(px(28.)).rounded(px(8.)).overflow_hidden().border_1().border_color(t.border).bg(t.header_bg)
                                        .child(div().absolute().left(px(0.)).top(px(0.)).h_full().w(relative(child_ratio)).bg(rgba(0x2f9e6e55)))
                                        .child(
                                            div().relative().h_full().flex().flex_row().items_center().gap_2().px_2()
                                                .child(
                                                    div().id(child.path.display().to_string()).w(px(200.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis()
                                                        .when(child.is_dir, |d| d.cursor_pointer().font_weight(FontWeight::SEMIBOLD))
                                                        .child(child_name)
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.action(&drill_path, cx);
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(t.muted).child(child.path.display().to_string()))
                                                .child(div().w(px(92.)).flex_none().text_right().child(fmt_size(child.size)))
                                                .child(div().w(px(76.)).flex_none().text_color(t.muted).child(tf!("전체 {}%", format!("{child_percent:.1}")))),
                                        )
                                        .into_any_element(),
                                );
                            }
                            if children.is_empty() {
                                body.push(div().pl(px(36.)).text_color(t.muted).child(tx("하위 항목이 없습니다")).into_any_element());
                            }
                        }
                    }
                }
                body.push(div().flex_none().pt_2().font_weight(FontWeight::BOLD).child(tx("큰 폴더·파일")).into_any_element());
                for (i, item) in report.items.iter().enumerate() {
                    let open = format!("space_open:{i}");
                    let reveal = format!("space_reveal:item:{i}");
                    let basket = format!("space_basket:item:{i}");
                    body.push(
                        div()
                            .flex_none()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.border)
                            .child(div().w(px(92.)).flex_none().font_weight(FontWeight::SEMIBOLD).child(fmt_size(item.size)))
                            .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(item.path.display().to_string()))
                            .child(ui_panel::small_button(&t, ("space-open", i)).child(tx("열기")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&open, cx);
                                cx.notify();
                            })))
                            .child(ui_panel::small_button(&t, ("space-reveal", i)).child(tx("위치 열기")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&reveal, cx);
                                cx.notify();
                            })))
                            .child(ui_panel::small_button(&t, ("space-basket", i)).child(tx("바구니에 담기")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&basket, cx);
                                cx.notify();
                            })))
                            .into_any_element(),
                    );
                }
                if report.items.is_empty() {
                    body.push(div().text_color(t.muted).child(tx("표시할 항목이 없습니다")).into_any_element());
                }
            }
        }

        let target_button = |id: String, label: String, active: bool, enabled: bool, cx: &mut Context<Self>| {
            ui_panel::small_button(&t, id.clone())
                .when(active, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                .when(!enabled, |d| d.text_color(t.disabled).cursor_default())
                .child(ui_panel::button_label(label, active))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.action(&id, cx);
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        let current_root = self.space_root.clone();
        let mut target_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(tx("대상")))
            .child(target_button(
                "space_target:current".into(),
                tx("현재 폴더").into(),
                self.space_current_folder.is_some() && current_root == self.space_current_folder,
                self.space_current_folder.is_some(),
                cx,
            ))
            .child(target_button(
                "space_target:selected".into(),
                tx("목록에서 고른 폴더").into(),
                self.space_selected_folder.is_some() && current_root == self.space_selected_folder,
                self.space_selected_folder.is_some(),
                cx,
            ))
            .child(target_button("space_pick".into(), tx("폴더 직접 고르기").into(), false, true, cx));
        for drive in mypc::drive_roots() {
            let root = PathBuf::from(&drive);
            target_row = target_row.child(target_button(
                format!("space_drive:{drive}"),
                drive.clone(),
                current_root.as_ref() == Some(&root),
                true,
                cx,
            ));
        }
        let mut crumb_row = div().flex().flex_row().flex_wrap().items_center().gap_2()
            .child(
                ui_panel::small_button(&t, "space_back")
                    .when(self.space_history.is_empty(), |d| d.text_color(t.disabled))
                    .child(tx("뒤로"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_back", cx);
                        cx.notify();
                    })),
            )
            .child(
                ui_panel::small_button(&t, "space_up")
                    .child(tx("상위 폴더"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_up", cx);
                        cx.notify();
                    })),
            );
        if let Some(root_path) = self.space_root.clone() {
            let mut ancestors: Vec<PathBuf> = root_path.ancestors().map(|p| p.to_path_buf()).collect();
            ancestors.reverse();
            for (ci, ancestor) in ancestors.iter().enumerate() {
                let label = ancestor
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| ancestor.display().to_string());
                let id = format!("space_crumb:{}", ancestor.display());
                let active = ancestor == &root_path;
                crumb_row = crumb_row
                    .child(div().text_color(t.muted).child("›"))
                    .child(
                        ui_panel::small_button(&t, ("space-crumb", ci))
                            .when(active, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD))
                            .child(ui_panel::button_label(label, active))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&id, cx);
                                cx.notify();
                            })),
                    );
            }
        }
        let panel = div()
            .id("spacepanel")
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p_3()
            .rounded(px(12.))
            .bg(t.menu_bg)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(20.)).font_weight(FontWeight::BOLD).child(tf!("디스크 사용량 지도 · {root}"; root)))
                    .child(tab("space_tab:map", "사용량 지도", !self.space_large_tab, cx))
                    .child(tab("space_tab:large", "큰 파일 목록", self.space_large_tab, cx))
                    .when(self.space_progress.is_some(), |d| {
                        d.child(ui_panel::small_button(&t, "space_cancel").child(tx("작업 취소")).on_click(cx.listener(|this, _, _, cx| {
                            this.action("space_cancel", cx);
                            cx.notify();
                        })))
                    })
                    .child(ui_panel::small_button(&t, "space_refresh").child(tx("새로고침")).on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_refresh", cx);
                        cx.notify();
                    })))
                    .child(ui_panel::small_button(&t, "space_close").child(tx("닫기")).on_click(cx.listener(|this, _, _, cx| {
                        this.action("space_close", cx);
                        cx.notify();
                    }))),
            )
            .child(target_row)
            .child(crumb_row)
            .child(
                div()
                    .id("spacebody")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.space_scroll)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .children(body),
            );
        Some(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .justify_center()
                .pt(px(46.))
                .bg(rgba(0x00000070))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.space_open = false;
                    cx.notify();
                }))
                .child(panel)
                .into_any_element(),
        )
    }


    fn scope_summary(&self, scope: &scan_scope::ScanScope) -> String {
        let source = if scope.from_index {
            tx("색인에 있는 파일 기준")
        } else if scope.kind.excludes_system() {
            tx("직접 훑은 값")
        } else {
            tx("고른 폴더 아래 전체")
        };
        let excluded = if scope.kind.excludes_system() {
            if scope.from_index {
                tx("Windows·Program Files·AppData와 색인에서 뺀 폴더는 제외")
            } else {
                tx("Windows·Program Files·AppData 같은 시스템 폴더는 제외")
            }
        } else {
            tx("시스템 폴더 제외 없음")
        };
        let min_note = if scope.min_size > 0 {
            format!(" · {}", tf!("{} 이상만 검사", fmt_size(scope.min_size)))
        } else {
            String::new()
        };
        format!(
            "{} · {} · {} · {}{}",
            tx(scope.kind.label()),
            scope.roots_text(),
            source,
            excluded,
            min_note
        )
    }

    fn scope_body(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let choice = self.scan_choice.clone()?;
        let busy = self.tools_rx.is_some();
        let mut body: Vec<AnyElement> = Vec::new();
        body.push(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("검사 범위를 고르세요")))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("범위를 고르면 바로 검사를 시작합니다. 전체 검사에서도 시스템 폴더는 빼고, 그 사실을 결과에 표시합니다")))
                .into_any_element(),
        );
        if let Some(notice) = &self.tools_notice {
            body.push(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.danger)
                    .bg(t.header_bg)
                    .child(div().flex_1().min_w(px(0.)).font_weight(FontWeight::SEMIBOLD).child(notice.clone()))
                    .when(busy, |d| {
                        d.child(ui_panel::small_button(t, "scan_scope_cancel").child(tx("작업 취소")).on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_tools();
                            cx.notify();
                        })))
                    })
                    .into_any_element(),
            );
        }
        {
            // 크기 하한 프리셋. 기본은 전체(기존 동작)이고, 올리면 작은 파일을
            // 건너뛰어 드라이브 전체 검사가 크게 빨라진다.
            let presets: [(u64, &str); 3] = [
                (0, "전체"),
                (100 * 1024, "100KB 이상"),
                (1024 * 1024, "1MB 이상"),
            ];
            let mut row = div()
                .flex_none()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(tx("크기 하한")))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("작은 파일 중복은 아낄 공간이 적지만 개수는 대부분입니다. 하한을 올리면 검사가 빨라집니다")));
            for (value, label) in presets {
                let chosen = choice.min_size == value;
                let action = format!("scan_min_size:{value}");
                row = row.child(
                    ui_panel::small_button(t, format!("scan-min-{value}"))
                        .when(chosen, |d| d.bg(t.selected_bg).text_color(t.selected_text).font_weight(FontWeight::BOLD).border_color(t.accent))
                        .child(ui_panel::button_label(tx(label).to_string(), chosen))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.action(&action, cx);
                            cx.notify();
                        })),
                );
            }
            body.push(row.into_any_element());
        }
        for kind in [
            scan_scope::ScopeKind::Current,
            scan_scope::ScopeKind::Selected,
            scan_scope::ScopeKind::Picked,
            scan_scope::ScopeKind::Drive,
            scan_scope::ScopeKind::AllFixed,
        ] {
            let roots = choice.roots_for(kind);
            let available = !roots.is_empty();
            let desc = match kind {
                scan_scope::ScopeKind::Current => "지금 폴더와 하위 폴더만 검사합니다",
                scan_scope::ScopeKind::Selected => "목록에서 고른 폴더와 하위 폴더만 검사합니다",
                scan_scope::ScopeKind::Picked => "Windows 폴더 선택창으로 직접 고른 폴더와 하위 폴더만 검사합니다",
                scan_scope::ScopeKind::Drive => "이 드라이브의 사용자 파일 전체를 검사합니다. Windows·Program Files·AppData 같은 시스템 폴더는 뺍니다",
                scan_scope::ScopeKind::AllFixed => "모든 고정 드라이브의 사용자 파일 전체를 검사합니다. 네트워크·이동식 드라이브와 시스템 폴더는 뺍니다",
            };
            let roots_text = if available {
                roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(" · ")
            } else {
                match kind {
                    scan_scope::ScopeKind::Current => tx("지금 위치는 실제 폴더가 아닙니다").into(),
                    scan_scope::ScopeKind::Selected => tx("목록에서 폴더 하나를 고르면 여기에 실제 경로가 보입니다").into(),
                    scan_scope::ScopeKind::Picked => tx("아직 고른 폴더가 없습니다. 폴더 고르기를 누르세요").into(),
                    scan_scope::ScopeKind::Drive => tx("지금 위치의 드라이브를 알 수 없습니다").into(),
                    scan_scope::ScopeKind::AllFixed => tx("고정 드라이브를 찾지 못했습니다").into(),
                }
            };
            let index_note = if kind.excludes_system() && available {
                if roots.iter().all(|root| self.indexing.ready_for_sizes(root)) {
                    Some(tx("색인이 준비돼 있어 색인에 있는 파일로 빠르게 후보를 모읍니다. 색인에서 뺀 폴더도 제외됩니다"))
                } else {
                    Some(tx("색인이 준비되지 않아 직접 훑습니다. 진행 숫자가 보이고 취소할 수 있습니다"))
                }
            } else {
                None
            };
            let action = kind.action_id();
            body.push(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if available { t.accent } else { t.border })
                    .bg(t.header_bg)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().font_weight(FontWeight::BOLD).child(tx(kind.label())))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx(desc)))
                            .child(div().text_size(px(12.5)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(roots_text))
                            .when_some(index_note, |d, note| {
                                d.child(div().text_size(px(12.5)).text_color(t.accent).child(note))
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(kind == scan_scope::ScopeKind::Picked, |d| {
                                d.child(ui_panel::small_button(t, "scan_scope_pick").child(tx("폴더 고르기")).on_click(cx.listener(move |this, _, _, cx| {
                                    if !busy {
                                        this.action("scan_scope_pick", cx);
                                    }
                                    cx.notify();
                                })))
                            })
                            .child(
                                ui_panel::small_button(t, action)
                                    .when(!available || busy, |d| d.text_color(t.disabled).cursor_default())
                                    .child(tx(if busy { "작업 중" } else { "검사 시작" }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if available && !busy {
                                            this.action(action, cx);
                                        } else if busy {
                                            this.tools_notice = Some(tx("도구 작업이 이미 돌고 있습니다. 끝나거나 취소한 뒤에 다시 하세요").into());
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }
        Some(
            div()
                .id("scan-scope-body")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.tools_scroll)
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(body)
                .into_any_element(),
        )
    }

    fn scan_progress_text(&self, progress: &scan_cache::ScanProgress) -> String {
        let snap = progress.snapshot();
        let label = match snap.stage {
            scan_cache::STAGE_PREFIX => tx("같은 크기 파일 앞부분 비교 중…"),
            scan_cache::STAGE_FULL => tx("같은 크기 파일 내용 비교 중…"),
            scan_cache::STAGE_SIMILAR => tx("비슷한 그림 후보 확인 중…"),
            scan_cache::STAGE_VERIFY => tx("보내기 전에 같은 파일인지 다시 확인 중…"),
            _ => tx("파일 확인 중…"),
        };
        // 단계 계획을 먼저 알린다. 1단계가 끝나면 2단계 개수가 크게 늘어나는
        // 것이 예고된 일이라 남은 시간이 갑자기 폭증한 것처럼 보이지 않는다.
        let plan = if snap.plan_full_max > 0
            && matches!(snap.stage, scan_cache::STAGE_PREFIX | scan_cache::STAGE_FULL)
        {
            format!(
                "{} · ",
                tf!(
                    "검사 계획: 1단계 앞부분 {}개 → 2단계 내용 비교 최대 {}개",
                    snap.plan_prefix,
                    snap.plan_full_max
                )
            )
        } else {
            String::new()
        };
        if snap.total == 0 {
            return format!("{plan}{}", tf!("{} · {}개 확인", label, snap.done));
        }
        // 진행률·남은 시간은 읽은 용량 기준, 속도는 최근 구간 실제 읽기만.
        let speed = match (snap.rate_bytes, snap.eta_secs) {
            (Some(rate), Some(seconds)) => tf!(
                "초당 {} · 남은 시간 약 {}초",
                fmt_size(rate as u64),
                seconds
            ),
            _ => tx("남은 시간 계산 중").into(),
        };
        format!(
            "{plan}{}",
            tf!(
                "{} · {} / {}개 · {}% ({} / {}) · {} · 이 단계 캐시 {}개 · 일꾼 {}개",
                label,
                snap.done,
                snap.total,
                snap.percent,
                fmt_size(snap.bytes_done),
                fmt_size(snap.bytes_total),
                speed,
                snap.cached,
                snap.workers
            )
        )
    }

    fn duplicate_body(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.duplicate_scanning {
            let stage = self
                .duplicate_progress
                .as_ref()
                .map(|p| self.scan_progress_text(p))
                .unwrap_or_default();
            let scope_text = self.scan_scope_current.as_ref().map(|scope| self.scope_summary(scope)).unwrap_or_default();
            return Some(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("중복 파일 찾는 중… (크기 → 해시)")))
                    .child(div().text_color(t.muted).child(stage))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(scope_text))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("큰 폴더에서도 화면은 멈추지 않습니다. 취소할 수 있습니다")))
                    .child(ui_panel::small_button(t, "dup_cancel").child(tx("작업 취소")).on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_tools();
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        let state = self.duplicate_state.as_ref()?;
        let root = self.scope_summary(&state.scope);
        let scope_kind = state.scope.kind;
        let scanned = state.scanned;
        let group_count = state.groups.len();
        let reclaimable = state.reclaimable();
        let selected_count = state.selected_count();
        let selected_size = state.selected_size();
        let shown = state.shown_groups.min(group_count);
        let groups: Vec<duplicates::DupGroup> = state.groups.iter().take(shown).cloned().collect();
        let selected: std::collections::HashSet<PathBuf> = state.selected.clone();

        let action_button = |id: &'static str, label: &'static str, enabled: bool, cx: &mut Context<Self>| {
            ui_panel::small_button(t, id)
                .when(!enabled, |d| d.text_color(t.disabled).cursor_default())
                .child(tx(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.action(id, cx);
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        let mut body: Vec<AnyElement> = Vec::new();
        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(t.border)
                .bg(t.header_bg)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tf!("중복 {}묶음", group_count)))
                        .child(div().text_color(t.muted).child(tf!("파일 {}개 검사 · 아낄 수 있는 공간 {}", scanned, fmt_size(reclaimable))))
                        .child(div().flex_1())
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.accent).child(tf!("선택 {}개 · {}", selected_count, fmt_size(selected_size)))),
                )
                .child(div().text_size(px(12.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(root.clone()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(action_button("scan_scope_back", "범위 바꿔 다시 검사", true, cx))
                        .child(action_button("dup_apply", "추천대로 선택", group_count > 0, cx))
                        .child(action_button("dup_clear", "선택 해제", selected_count > 0, cx))
                        .child(action_button("dup_basket", "선택 파일 바구니에 담기", selected_count > 0, cx))
                        .child(
                            ui_panel::small_button(t, "dup_trash")
                                .when(selected_count == 0, |d| d.text_color(t.disabled).cursor_default())
                                .when(selected_count > 0, |d| d.bg(t.danger).text_color(rgb(0xffffff)))
                                .child(tx("선택 파일 휴지통으로"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if selected_count > 0 {
                                        this.action("dup_trash", cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("영구 삭제는 하지 않습니다. 휴지통에서 되돌릴 수 있습니다"))),
                )
                .into_any_element(),
        );
        if groups.is_empty() {
            body.push(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tx("중복이 없습니다")))
                    .child(div().text_color(t.muted).child(tf!("파일 {}개를 검사했지만 내용이 같은 파일 묶음이 없었습니다", scanned)))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(root.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_center()
                            .gap_2()
                            .when(scope_kind != scan_scope::ScopeKind::Drive && scope_kind != scan_scope::ScopeKind::AllFixed, |d| {
                                d.child(action_button("scan_scope:drive", "현재 드라이브 전체 검사", true, cx))
                            })
                            .when(scope_kind != scan_scope::ScopeKind::AllFixed, |d| {
                                d.child(action_button("scan_scope:all", "모든 고정 드라이브 검사", true, cx))
                            })
                            .child(action_button("scan_scope_back", "범위 바꿔 다시 검사", true, cx)),
                    )
                    .into_any_element(),
            );
        }
        for (group_index, group) in groups.iter().enumerate() {
            let mut cards: Vec<AnyElement> = Vec::new();
            for (file_index, file) in group.files.iter().enumerate() {
                let is_keep = file_index == group.keep;
                let checked = selected.contains(&file.path);
                let name = file.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let parent = file.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                let toggle = format!("dup_toggle:{group_index}:{file_index}");
                let reveal = format!("dup_reveal:{group_index}:{file_index}");
                let visual: AnyElement = if thumbs::is_image(&file.path) {
                    match self.thumb_path(&file.path.clone(), file.modified, file.size, thumbs::THUMB_SIZE, cx) {
                        Some(path) => img(path).w(px(132.)).h(px(88.)).rounded(px(7.)).into_any_element(),
                        None => div().w(px(132.)).h(px(88.)).flex().items_center().justify_center().child(ui_panel::icon(winicons::Kind::of_path(&file.path, false), 42.)).into_any_element(),
                    }
                } else if media_preview::kind_of(&file.path) == Some(media_preview::MediaKind::Video) {
                    match self.video_thumb(&file.path.clone(), file.modified, file.size, cx) {
                        Some((path, duration)) => div()
                            .relative()
                            .w(px(132.))
                            .h(px(88.))
                            .overflow_hidden()
                            .rounded(px(7.))
                            .child(img(path).w(px(132.)).h(px(88.)))
                            .child(
                                div()
                                    .absolute()
                                    .right(px(4.))
                                    .bottom(px(4.))
                                    .px_1()
                                    .rounded(px(3.))
                                    .bg(rgba(0x000000bb))
                                    .text_color(rgb(0xffffff))
                                    .text_size(px(11.))
                                    .child(media_preview::format_time(duration)),
                            )
                            .into_any_element(),
                        None => div().w(px(132.)).h(px(88.)).flex().items_center().justify_center().child(ui_panel::icon(winicons::Kind::of_path(&file.path, false), 42.)).into_any_element(),
                    }
                } else {
                    div().w(px(132.)).h(px(88.)).flex().items_center().justify_center().child(ui_panel::icon(winicons::Kind::of_path(&file.path, false), 42.)).into_any_element()
                };
                cards.push(
                    div()
                        .w(px(148.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .p_2()
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if checked { t.danger } else if is_keep { t.accent } else { t.border })
                        .bg(if checked { t.hover_bg } else { t.panel_bg })
                        .child(visual)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id(("dup-check", group_index * 1000 + file_index))
                                        .w(px(20.))
                                        .h(px(20.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(5.))
                                        .border_1()
                                        .border_color(if checked { t.danger } else { t.border })
                                        .bg(if checked { t.danger } else { t.button_bg })
                                        .text_color(rgb(0xffffff))
                                        .cursor_pointer()
                                        .child(if checked { "✓" } else { "" })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.action(&toggle, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(name)),
                        )
                        .child(
                            // 배지 줄 높이를 고정해 위치 열기 버튼이 카드마다 같은 높이에 온다.
                            div()
                                .h(px(22.))
                                .flex_none()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .when(is_keep, |d| {
                                    d.child(div().px_1().rounded(px(4.)).bg(t.accent).text_color(rgb(0xffffff)).text_size(px(11.5)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(tx("남기기 추천")))
                                })
                                .when(checked, |d| {
                                    d.child(div().px_1().rounded(px(4.)).bg(t.danger).text_color(rgb(0xffffff)).text_size(px(11.5)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(tx("정리 선택됨")))
                                }),
                        )
                        .child(div().h(px(18.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.)).text_color(t.muted).child(tf!("{} · {}", fmt_size(file.size), fmt_date(file.modified))))
                        .child(div().text_size(px(11.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(parent))
                        .child(
                            ui_panel::small_button(t, ("dup-reveal", group_index * 1000 + file_index))
                                .child(tx("위치 열기"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.action(&reveal, cx);
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                );
            }
            let group_apply = format!("dup_group_apply:{group_index}");
            let group_clear = format!("dup_group_clear:{group_index}");
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().font_weight(FontWeight::BOLD).child(tf!("{} · {}개", fmt_size(group.size), group.files.len())))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx(group.keep_reason)))
                            .child(div().flex_1())
                            .child(ui_panel::small_button(t, ("dup-group-apply", group_index)).child(tx("이 묶음 추천대로")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&group_apply, cx);
                                cx.notify();
                            })))
                            .child(ui_panel::small_button(t, ("dup-group-clear", group_index)).child(tx("이 묶음 선택 해제")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&group_clear, cx);
                                cx.notify();
                            })))
                            .child(ui_panel::small_button(t, ("dup-group-trash", group_index)).child(tx("이 묶음만 휴지통으로")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&format!("dup_group_trash:{group_index}"), cx);
                                cx.notify();
                            }))),
                    )
                    .child(div().flex().flex_row().flex_wrap().gap_2().children(cards))
                    .into_any_element(),
            );
        }
        if shown < group_count {
            body.push(
                div()
                    .flex()
                    .justify_center()
                    .py_2()
                    .child(ui_panel::small_button(t, "dup_more").child(tf!("중복 묶음 더 보기 ({} / {})", shown, group_count)).on_click(cx.listener(|this, _, _, cx| {
                        this.action("dup_more", cx);
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        Some(
            div()
                .id("duplicatebody")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.tools_scroll)
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(body)
                .into_any_element(),
        )
    }

    fn photo_card(
        &mut self,
        t: &Theme,
        file: &duplicates::DupFile,
        checked: bool,
        is_keep: bool,
        badges: Vec<String>,
        toggle: String,
        reveal: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = file.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let parent = file.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
        let visual: AnyElement = match self.thumb_path(&file.path.clone(), file.modified, file.size, thumbs::THUMB_SIZE, cx) {
            Some(path) => img(path).w(px(132.)).h(px(88.)).rounded(px(7.)).into_any_element(),
            None => div()
                .w(px(132.))
                .h(px(88.))
                .flex()
                .items_center()
                .justify_center()
                .child(ui_panel::icon(winicons::Kind::of_path(&file.path, false), 42.))
                .into_any_element(),
        };
        let mut card = div()
            .w(px(148.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(5.))
            .p_2()
            .rounded(px(9.))
            .border_1()
            .border_color(if checked { t.danger } else if is_keep { t.accent } else { t.border })
            .bg(if checked { t.hover_bg } else { t.panel_bg })
            .child(visual)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id(format!("photo-check-{toggle}"))
                            .w(px(20.))
                            .h(px(20.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(if checked { t.danger } else { t.border })
                            .bg(if checked { t.danger } else { t.button_bg })
                            .text_color(rgb(0xffffff))
                            .cursor_pointer()
                            .child(if checked { "✓" } else { "" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&toggle, cx);
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().font_weight(FontWeight::SEMIBOLD).child(name)),
            );
        // 배지 줄 높이를 고정해 위치 열기 버튼이 카드마다 같은 높이에 온다.
        // 후보 종류가 여럿이어도 한 줄로 합쳐 말줄임한다.
        let mut badge_row = div().h(px(22.)).flex_none().flex().flex_row().items_center().gap_1().overflow_hidden();
        if is_keep {
            badge_row = badge_row.child(div().px_1().rounded(px(4.)).bg(t.accent).text_color(rgb(0xffffff)).text_size(px(11.5)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(tx("남기기 추천")));
        }
        if checked {
            badge_row = badge_row.child(div().px_1().rounded(px(4.)).bg(t.danger).text_color(rgb(0xffffff)).text_size(px(11.5)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(tx("정리 선택됨")));
        }
        if !badges.is_empty() {
            badge_row = badge_row.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px_1()
                    .rounded(px(4.))
                    .bg(t.header_bg)
                    .border_1()
                    .border_color(t.border)
                    .text_size(px(11.5))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(badges.join(" · ")),
            );
        }
        card = card.child(badge_row);
        card.child(div().h(px(18.)).flex_none().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.)).text_color(t.muted).child(tf!("{} · {}", fmt_size(file.size), fmt_date(file.modified))))
            .child(div().text_size(px(11.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(parent))
            .child(
                ui_panel::small_button(t, format!("photo-reveal-{reveal}"))
                    .child(tx("위치 열기"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.action(&reveal, cx);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn photo_body(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.photo_scanning {
            let scope_text = self.scan_scope_current.as_ref().map(|scope| self.scope_summary(scope)).unwrap_or_default();
            let stage = self
                .photo_progress
                .as_ref()
                .map(|p| self.scan_progress_text(&p.scan))
                .unwrap_or_default();
            return Some(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("그림 정리 검사 중…")))
                    .child(div().text_color(t.muted).child(stage))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(scope_text))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("하위 폴더까지 검사합니다. 취소할 수 있습니다")))
                    .child(ui_panel::small_button(t, "photo_cancel").child(tx("작업 취소")).on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_tools();
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        let state = self.photo_state.as_ref()?;
        let root = self.scope_summary(&state.scope);
        let scope_kind = state.scope.kind;
        let scanned = state.scanned;
        let exact_count = state.exact.groups.len();
        let similar_count = state.similar.len();
        let candidate_total = state.candidate_total;
        let (selected_count, selected_size) = state.selected_summary();
        let reclaimable = state.exact.reclaimable();
        let similar_limited = state.similar_limited;
        let similar_checked = state.similar_checked;
        let similar_running = state.similar_running;
        let similar_pending = state.similar_pending.len();
        let similar_progress = self
            .photo_progress
            .as_ref()
            .map(|p| self.scan_progress_text(&p.scan))
            .unwrap_or_default();
        let shown_exact = state.shown_exact.min(exact_count);
        let shown_similar = state.shown_similar.min(similar_count);
        let shown_candidates = state.shown_candidates.min(state.candidates.len());
        let exact_groups: Vec<duplicates::DupGroup> = state.exact.groups.iter().take(shown_exact).cloned().collect();
        let exact_selected = state.exact.selected.clone();
        let similar_groups: Vec<photo_cleanup::SimilarGroup> = state.similar.iter().take(shown_similar).cloned().collect();
        let similar_selected = state.similar_selected.clone();
        let candidates: Vec<photo_cleanup::PhotoCandidate> = state.candidates.iter().take(shown_candidates).cloned().collect();
        let candidate_selected = state.candidate_selected.clone();

        let action_button = |id: &'static str, label: &'static str, enabled: bool, cx: &mut Context<Self>| {
            ui_panel::small_button(t, id)
                .when(!enabled, |d| d.text_color(t.disabled).cursor_default())
                .child(tx(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        this.action(id, cx);
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        let mut body: Vec<AnyElement> = Vec::new();
        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(t.border)
                .bg(t.header_bg)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(tx("그림 정리")))
                        .child(div().text_color(t.muted).child(tf!(
                            "그림 {}개 검사 · 같은 그림 {}묶음 · 비슷한 그림 {}묶음 · 정리 후보 {}개",
                            scanned,
                            exact_count,
                            similar_count,
                            candidate_total
                        )))
                        .child(div().flex_1())
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(t.accent).child(tf!("선택 {}개 · {}", selected_count, fmt_size(selected_size)))),
                )
                .child(div().text_size(px(12.5)).text_color(t.muted).overflow_hidden().whitespace_nowrap().text_ellipsis().child(root.clone()))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("완전히 같은 그림에서 아낄 수 있는 공간 {}", fmt_size(reclaimable))))
                .when(similar_running, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().text_size(px(12.5)).text_color(t.accent).child(similar_progress.clone()))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("같은 그림과 정리 후보는 먼저 볼 수 있습니다")))
                            .child(ui_panel::small_button(t, "photo_similar_cancel").child(tx("비슷한 그림 검사 취소")).on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_tools();
                                cx.notify();
                            }))),
                    )
                })
                .when(!similar_running && similar_pending > 0, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("비슷한 그림 검사가 남아 있습니다 · {}개", similar_pending)))
                            .child(action_button("photo_similar_start", "비슷한 그림 검사 시작", true, cx)),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(action_button("scan_scope_back", "범위 바꿔 다시 검사", true, cx))
                        .child(action_button("photo_apply", "같은 그림 추천대로 선택", exact_count > 0, cx))
                        .child(action_button("photo_clear", "선택 해제", selected_count > 0, cx))
                        .child(action_button("photo_basket", "선택 파일 바구니에 담기", selected_count > 0, cx))
                        .child(
                            ui_panel::small_button(t, "photo_trash")
                                .when(selected_count == 0, |d| d.text_color(t.disabled).cursor_default())
                                .when(selected_count > 0, |d| d.bg(t.danger).text_color(rgb(0xffffff)))
                                .child(tx("선택 파일 휴지통으로"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if selected_count > 0 {
                                        this.action("photo_trash", cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("영구 삭제는 하지 않습니다. 휴지통에서 되돌릴 수 있습니다"))),
                )
                .into_any_element(),
        );

        if exact_count == 0 && similar_count == 0 && candidate_total == 0 && !similar_running && similar_pending == 0 {
            body.push(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.header_bg)
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tx("정리할 그림이 없습니다")))
                    .child(div().text_color(t.muted).child(tf!("그림 {}개를 검사했지만 같은 그림·비슷한 그림·정리 후보가 없었습니다", scanned)))
                    .child(div().text_size(px(12.5)).text_color(t.muted).child(root.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_center()
                            .gap_2()
                            .when(scope_kind != scan_scope::ScopeKind::Drive && scope_kind != scan_scope::ScopeKind::AllFixed, |d| {
                                d.child(action_button("scan_scope:drive", "현재 드라이브 전체 검사", true, cx))
                            })
                            .when(scope_kind != scan_scope::ScopeKind::AllFixed, |d| {
                                d.child(action_button("scan_scope:all", "모든 고정 드라이브 검사", true, cx))
                            })
                            .child(action_button("scan_scope_back", "범위 바꿔 다시 검사", true, cx)),
                    )
                    .into_any_element(),
            );
        }

        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tx("완전히 같은 그림")))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("내용이 같은 그림입니다. 검사 직후에는 아무것도 고르지 않으니 추천대로 선택을 눌러야 고릅니다")))
                .into_any_element(),
        );
        if exact_groups.is_empty() {
            body.push(div().p_3().rounded(px(10.)).border_1().border_color(t.border).text_color(t.muted).child(tx("완전히 같은 그림이 없습니다")).into_any_element());
        }
        for (group_index, group) in exact_groups.iter().enumerate() {
            let mut cards = Vec::new();
            for (file_index, file) in group.files.iter().enumerate() {
                cards.push(self.photo_card(
                    t,
                    file,
                    exact_selected.contains(&file.path),
                    file_index == group.keep,
                    vec![],
                    format!("photo_exact_toggle:{group_index}:{file_index}"),
                    format!("photo_reveal:exact:{group_index}:{file_index}"),
                    cx,
                ));
            }
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(div().font_weight(FontWeight::BOLD).child(tf!("{} · {}개", fmt_size(group.size), group.files.len())))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx(group.keep_reason)))
                            .child(div().flex_1())
                            .child(ui_panel::small_button(t, ("photo-group-trash", group_index)).child(tx("이 묶음만 휴지통으로")).on_click(cx.listener(move |this, _, _, cx| {
                                this.action(&format!("photo_group_trash:{group_index}"), cx);
                                cx.notify();
                            }))),
                    )
                    .child(div().flex().flex_row().flex_wrap().gap_2().children(cards))
                    .into_any_element(),
            );
        }
        if shown_exact < exact_count {
            body.push(div().flex().justify_center().py_2().child(ui_panel::small_button(t, "photo_more_exact").child(tf!("같은 그림 더 보기 ({} / {})", shown_exact, exact_count)).on_click(cx.listener(|this, _, _, cx| {
                this.action("photo_more_exact", cx);
                cx.notify();
            }))).into_any_element());
        }

        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tx("비슷한 그림 후보")))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("크기가 다르거나 조금 편집된 그림일 수 있어 자동으로 선택하지 않습니다. 눈으로 확인한 뒤 직접 고르세요")))
                .when(similar_limited, |d| {
                    d.child(div().text_size(px(12.5)).text_color(t.muted).child(tf!("비슷한 그림 검사는 먼저 {}개까지만 확인했습니다", similar_checked)))
                })
                .into_any_element(),
        );
        if similar_groups.is_empty() {
            let text = if similar_running {
                similar_progress.clone()
            } else if similar_pending > 0 {
                tf!("비슷한 그림 검사가 남아 있습니다 · {}개", similar_pending)
            } else {
                tx("비슷한 그림 후보가 없습니다").to_string()
            };
            body.push(div().p_3().rounded(px(10.)).border_1().border_color(t.border).text_color(t.muted).child(text).into_any_element());
        }
        for (group_index, group) in similar_groups.iter().enumerate() {
            let mut cards = Vec::new();
            for (file_index, file) in group.files.iter().enumerate() {
                cards.push(self.photo_card(
                    t,
                    file,
                    similar_selected.contains(&file.path),
                    file_index == group.keep,
                    vec![tx("비슷한 그림 후보").to_string()],
                    format!("photo_similar_toggle:{group_index}:{file_index}"),
                    format!("photo_reveal:similar:{group_index}:{file_index}"),
                    cx,
                ));
            }
            body.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(div().font_weight(FontWeight::BOLD).child(tf!("비슷한 그림 {}개", group.files.len())))
                            .child(div().text_size(px(12.5)).text_color(t.muted).child(tx(group.keep_reason))),
                    )
                    .child(div().flex().flex_row().flex_wrap().gap_2().children(cards))
                    .into_any_element(),
            );
        }
        if shown_similar < similar_count {
            body.push(div().flex().justify_center().py_2().child(ui_panel::small_button(t, "photo_more_similar").child(tf!("비슷한 그림 더 보기 ({} / {})", shown_similar, similar_count)).on_click(cx.listener(|this, _, _, cx| {
                this.action("photo_more_similar", cx);
                cx.notify();
            }))).into_any_element());
        }

        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child(tx("정리 후보")))
                .child(div().text_size(px(12.5)).text_color(t.muted).child(tx("큰 그림, 오래된 그림, 복사본 이름, 임시·다운로드 폴더 그림입니다. 자동으로 선택하지 않습니다")))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(action_button("photo_candidate_kind:large", "큰 그림 모두 선택", candidate_total > 0, cx))
                        .child(action_button("photo_candidate_kind:old", "오래된 그림 모두 선택", candidate_total > 0, cx))
                        .child(action_button("photo_candidate_kind:copy", "복사본 이름 모두 선택", candidate_total > 0, cx))
                        .child(action_button("photo_candidate_kind:temp", "임시·다운로드 모두 선택", candidate_total > 0, cx)),
                )
                .into_any_element(),
        );
        if candidates.is_empty() {
            body.push(div().p_3().rounded(px(10.)).border_1().border_color(t.border).text_color(t.muted).child(tx("정리 후보가 없습니다")).into_any_element());
        } else {
            let mut cards = Vec::new();
            for (index, candidate) in candidates.iter().enumerate() {
                cards.push(self.photo_card(
                    t,
                    &candidate.file,
                    candidate_selected.contains(&candidate.file.path),
                    false,
                    candidate.kinds.iter().map(|kind| tx(kind.label()).to_string()).collect(),
                    format!("photo_candidate_toggle:{index}"),
                    format!("photo_reveal:candidate:{index}"),
                    cx,
                ));
            }
            body.push(div().flex().flex_row().flex_wrap().gap_2().children(cards).into_any_element());
        }
        if shown_candidates < candidate_total {
            body.push(div().flex().justify_center().py_2().child(ui_panel::small_button(t, "photo_more_candidates").child(tf!("정리 후보 더 보기 ({} / {})", shown_candidates, candidate_total)).on_click(cx.listener(|this, _, _, cx| {
                this.action("photo_more_candidates", cx);
                cx.notify();
            }))).into_any_element());
        }

        Some(
            div()
                .id("photobody")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.tools_scroll)
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(body)
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------ 도구 창

    pub(crate) fn tools_overlay(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.tools_open {
            return None;
        }
        let t = self.theme.clone();
        let size = window.viewport_size();
        let width = (f32::from(size.width) - 40.).clamp(520., 980.);
        let height = (f32::from(size.height) - 90.).clamp(340., 700.);
        let scope_body = self.scope_body(&t, cx);
        let showing_scope = scope_body.is_some();
        let photo_body = if showing_scope { None } else { self.photo_body(&t, cx) };
        let showing_photo = photo_body.is_some();
        let duplicate_body = if showing_scope || showing_photo { None } else { self.duplicate_body(&t, cx) };
        let showing_duplicates = showing_scope || duplicate_body.is_some() || showing_photo;
        // 설정창과 같은 카드 모양: 이름·설명 왼쪽, 조작 오른쪽.
        let card = |title: &'static str, desc: &'static str, control: AnyElement| {
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded(px(10.))
                .border_1()
                .border_color(t.border)
                .bg(t.header_bg)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tx(title)))
                        .child(div().text_size(px(12.5)).text_color(t.muted).child(tx(desc))),
                )
                .child(control)
        };
        let export = div()
            .flex()
            .flex_row()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(t.button_bg)
            .child(ui_panel::small_button(&t, "tools_csv").child("CSV").on_click(cx.listener(|this, _, _, cx| {
                this.export_list("csv");
                cx.notify();
            })))
            .child(ui_panel::small_button(&t, "tools_txt").child("TXT").on_click(cx.listener(|this, _, _, cx| {
                this.export_list("txt");
                cx.notify();
            })))
            .child(ui_panel::small_button(&t, "tools_html").child("HTML").on_click(cx.listener(|this, _, _, cx| {
                this.export_list("html");
                cx.notify();
            })))
            .into_any_element();
        // 쭉 늘어놓지 않고 묶음별로 나눈다: 탐색 / 파일 도구 / 작업공간·규칙.
        // 카드는 한 줄에 두 개씩 같은 폭으로 맞춘다.
        let section = |title: &'static str, cards: Vec<AnyElement>| {
            let mut rows: Vec<AnyElement> = Vec::new();
            let mut iter = cards.into_iter();
            loop {
                let Some(first) = iter.next() else { break };
                let mut row = div().flex().flex_row().gap_2().child(div().flex_1().min_w(px(0.)).child(first));
                if let Some(second) = iter.next() {
                    row = row.child(div().flex_1().min_w(px(0.)).child(second));
                } else {
                    row = row.child(div().flex_1());
                }
                rows.push(row.into_any_element());
            }
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::BOLD).text_color(t.accent).child(tx(title)))
                        .child(div().flex_1().h(px(1.)).bg(t.border)),
                )
                .children(rows)
                .into_any_element()
        };
        let actions = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section(
                "탐색",
                vec![
                    card("동기 탐색", "한 패널이 옮기면 다른 패널도 같은 상대 위치로 따라갑니다", crate::ui_settings::switch(&t, "sync_nav", self.settings.sync_nav, cx)).into_any_element(),
                    card("폴더 크기 표시", "크기 칸에 폴더 크기를 계산해 보여 줍니다", crate::ui_settings::switch(&t, "folder_size", self.settings.folder_size, cx)).into_any_element(),
                ],
            ))
            .child(section(
                "파일 도구",
                vec![
                    card("목록 내보내기", "지금 목록을 파일로 저장합니다", export).into_any_element(),
                    card(
                        "중복 파일 찾기",
                        "검사 범위를 골라 같은 내용의 파일과 아낄 수 있는 공간을 보여 줍니다",
                        ui_panel::small_button(&t, "tools_dup").child(tx("찾기")).on_click(cx.listener(|this, _, _, cx| {
                            this.find_duplicates();
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                    card(
                        "그림 정리",
                        "검사 범위를 골라 그림의 중복·비슷한 그림·정리 후보를 찾습니다",
                        ui_panel::small_button(&t, "tools_photo").child(tx("검사 시작")).on_click(cx.listener(|this, _, _, cx| {
                            this.open_photo_cleanup();
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                    card(
                        "디스크 사용량 지도",
                        "큰 폴더·큰 파일을 지도와 목록으로 봅니다. 삭제는 하지 않습니다",
                        ui_panel::small_button(&t, "tools_space").child(tx("열기")).on_click(cx.listener(|this, _, _, cx| {
                            this.action("space_map", cx);
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                    card(
                        "큰 파일 목록",
                        "현재 폴더·드라이브 아래 큰 파일을 모아 봅니다",
                        ui_panel::small_button(&t, "tools_large").child(tx("열기")).on_click(cx.listener(|this, _, _, cx| {
                            this.action("space_large", cx);
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                    card(
                        "폴더 비교 (반대 패널과)",
                        "반대 패널과 비교해 다른 항목을 골라 둡니다",
                        ui_panel::small_button(&t, "tools_cmp").child(tx("비교")).on_click(cx.listener(|this, _, _, cx| {
                            this.compare_folders();
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                ],
            ))
            .child(section(
                "작업공간·규칙",
                vec![
                    card(
                        "작업공간 저장…",
                        "지금 패널·탭 구성을 이름 붙여 저장합니다",
                        ui_panel::small_button(&t, "tools_wssave").child(tx("저장")).on_click(cx.listener(|this, _, _, cx| {
                            let n = this.settings.workspaces.len() + 1;
                            this.start_input(InputMode::WorkspaceName, tf!("작업공간 {n}"; n));
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                    card(
                        "확장자 색상 규칙 추가…",
                        "확장자마다 이름 색을 정합니다",
                        ui_panel::small_button(&t, "tools_extadd").child(tx("추가")).on_click(cx.listener(|this, _, _, cx| {
                            this.start_input(InputMode::ExtColor, "jpg,png=#e5c07b");
                            cx.notify();
                        })).into_any_element(),
                    )
                    .into_any_element(),
                ],
            ));

        let mut side: Vec<AnyElement> = Vec::new();
        side.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("저장한 작업공간")).into_any_element());
        if self.settings.workspaces.is_empty() {
            side.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("저장한 작업공간이 없습니다")).into_any_element());
        }
        for (i, text) in self.settings.workspaces.iter().enumerate() {
            let name = tools::workspace_decode(text).map(|w| w.name).unwrap_or_default();
            side.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(name))
                    .child(ui_panel::small_button(&t, ("wsrestore", i)).child(tx("복원")).on_click(cx.listener(move |this, _, _, cx| {
                        this.restore_workspace(i);
                        cx.notify();
                    })))
                    .child(ui_panel::small_button(&t, ("wsdel", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_workspace(i);
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        side.push(div().h(px(1.)).my_1().bg(t.border).into_any_element());
        side.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("확장자 색상 규칙")).into_any_element());
        if self.settings.ext_colors.is_empty() {
            side.push(div().text_size(px(12.5)).text_color(t.muted).child(tx("규칙이 없습니다")).into_any_element());
        }
        for (i, rule) in self.settings.ext_colors.iter().enumerate() {
            let color = rule
                .split_once("=#")
                .and_then(|(_, hex)| u32::from_str_radix(hex, 16).ok())
                .map(rgb)
                .unwrap_or(t.muted);
            side.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(12.)).h(px(12.)).rounded(px(3.)).bg(color))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(rule.clone()))
                    .child(ui_panel::small_button(&t, ("extdel", i)).child("×").on_click(cx.listener(move |this, _, _, cx| {
                        if i < this.settings.ext_colors.len() {
                            this.settings.ext_colors.remove(i);
                            this.save_settings();
                        }
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }

        let lines: Vec<AnyElement> = if self.tools_lines.is_empty() {
            vec![div().text_color(t.muted).child(tx("결과가 여기에 보입니다")).into_any_element()]
        } else {
            // 결과가 수만 줄이어도 보이는 만큼만 만든다.
            let mut shown: Vec<AnyElement> = self
                .tools_lines
                .iter()
                .take(TOOLS_LINES_MAX)
                .map(|line| div().whitespace_nowrap().child(line.clone()).into_any_element())
                .collect();
            if self.tools_lines.len() > TOOLS_LINES_MAX {
                shown.push(
                    div()
                        .text_color(t.muted)
                        .child(tf!("… 외 {}줄 (표시 상한)", self.tools_lines.len() - TOOLS_LINES_MAX))
                        .into_any_element(),
                );
            }
            shown
        };

        let panel = div()
            .id("toolspanel")
            .occlude()
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, _, cx| cx.stop_propagation())
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p_3()
            .rounded(px(12.))
            .bg(t.menu_bg)
            .border_1()
            .border_color(t.border)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().text_size(px(20.)).font_weight(FontWeight::BOLD).child(if self.tools_title.is_empty() {
                        tx("도구").to_string()
                    } else {
                        self.tools_title.clone()
                    }))
                    .when(self.tools_rx.is_some(), |d| {
                        d.child(ui_panel::small_button(&t, "tools_cancel").child(tx("작업 취소")).on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_tools();
                            cx.notify();
                        })))
                    })
                    .child(ui_panel::small_button(&t, "tools_close").child(tx("닫기")).on_click(cx.listener(|this, _, _, cx| {
                        this.tools_open = false;
                        this.scan_choice = None;
                        this.tools_notice = None;
                        cx.notify();
                    }))),
            )
            .when(!showing_scope, |d| {
                if let Some(notice) = &self.tools_notice {
                    d.child(
                        div()
                            .flex_none()
                            .h(px(36.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .px_2()
                            .py_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.danger)
                            .bg(t.header_bg)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(notice.clone()),
                    )
                } else {
                    d
                }
            })
            .when(!showing_duplicates, |d| d.child(actions))
            .when_some(scope_body, |d, body| d.child(body))
            .when_some(photo_body, |d, body| d.child(body))
            .when_some(duplicate_body, |d, body| d.child(body))
            .when(!showing_duplicates, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .flex()
                        .flex_row()
                        .gap_3()
                    .child(
                        div()
                            .id("toolsside")
                            .w(px(260.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .children(side),
                    )
                    .child(
                        div()
                            .id("toolslines")
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .overflow_y_scroll()
                            .overflow_x_scroll()
                            .track_scroll(&self.tools_scroll)
                            .flex()
                            .flex_col()
                            .p_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(12.5))
                            .children(lines),
                    ),
                )
            });
        Some(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .justify_center()
                .pt(px(46.))
                .bg(rgba(0x00000070))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.tools_open = false;
                    this.scan_choice = None;
                    this.tools_notice = None;
                    cx.notify();
                }))
                .child(panel)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod cleanup_confirm_tests {
    use super::CleanupConfirm;
    use crate::tools::DupFile;
    use std::path::PathBuf;

    fn confirm(n: usize) -> CleanupConfirm {
        CleanupConfirm {
            title: "t".into(),
            scope: "s".into(),
            files: (0..n).map(|i| DupFile { path: PathBuf::from(format!("f{i}")), size: 10, modified: 0 }).collect(),
            verify_pairs: Vec::new(),
            notice: None,
            verified: false,
        }
    }

    #[test]
    fn count_input_starts_at_one_hundred() {
        assert!(!confirm(99).needs_count_input());
        assert!(confirm(100).needs_count_input());
        assert_eq!(confirm(3).size(), 30);
    }
}
