//! 중복 찾기·그림 정리의 검사 범위.
//!
//! 클릭했는데 아무것도 안 보이는 일이 없게, 검사를 시작하기 전에 범위를
//! 고르는 화면과 결과에 남길 범위 기록을 한곳에 둔다.

use crate::duplicates::DupFile;
use crate::index_store::Index;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanTool {
    Duplicates,
    Photo,
}

impl ScanTool {
    pub fn title(self) -> &'static str {
        match self {
            Self::Duplicates => "중복 파일 찾기",
            Self::Photo => "그림 정리",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Current,
    Selected,
    Picked,
    Drive,
    AllFixed,
}

impl ScopeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Current => "현재 폴더 (지금 보고 있는 폴더)",
            Self::Selected => "목록에서 고른 폴더",
            Self::Picked => "폴더 직접 고르기",
            Self::Drive => "현재 드라이브 전체",
            Self::AllFixed => "모든 고정 드라이브",
        }
    }

    pub fn action_id(self) -> &'static str {
        match self {
            Self::Current => "scan_scope:current",
            Self::Selected => "scan_scope:selected",
            Self::Picked => "scan_scope:picked",
            Self::Drive => "scan_scope:drive",
            Self::AllFixed => "scan_scope:all",
        }
    }

    pub fn from_action(id: &str) -> Option<Self> {
        match id {
            "scan_scope:current" => Some(Self::Current),
            "scan_scope:selected" => Some(Self::Selected),
            "scan_scope:picked" => Some(Self::Picked),
            "scan_scope:drive" => Some(Self::Drive),
            "scan_scope:all" => Some(Self::AllFixed),
            _ => None,
        }
    }

    pub fn excludes_system(self) -> bool {
        matches!(self, Self::Drive | Self::AllFixed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanScope {
    pub kind: ScopeKind,
    pub roots: Vec<PathBuf>,
    /// 색인에 있는 파일로 후보를 모았는지. 전체 스캔과 제외 범위가 달라 화면에 적는다.
    pub from_index: bool,
    /// 크기 하한(bytes). 0이면 전체. 작은 파일 중복은 회수 용량이 미미한데
    /// 개수는 대부분이라, 하한을 올리면 검사가 크게 빨라진다.
    pub min_size: u64,
}

impl ScanScope {
    pub fn new(kind: ScopeKind, roots: Vec<PathBuf>) -> Self {
        Self { kind, roots, from_index: false, min_size: 0 }
    }

    pub fn roots_text(&self) -> String {
        self.roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(" · ")
    }

    pub fn first_root(&self) -> PathBuf {
        self.roots.first().cloned().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct ScopeChoice {
    pub tool: ScanTool,
    pub current: Option<PathBuf>,
    pub selected: Option<PathBuf>,
    pub picked: Option<PathBuf>,
    pub drive: Option<PathBuf>,
    pub all_fixed: Vec<PathBuf>,
    pub min_size: u64,
}

impl ScopeChoice {
    pub fn roots_for(&self, kind: ScopeKind) -> Vec<PathBuf> {
        match kind {
            ScopeKind::Current => self.current.clone().into_iter().collect(),
            ScopeKind::Selected => self.selected.clone().into_iter().collect(),
            ScopeKind::Picked => self.picked.clone().into_iter().collect(),
            ScopeKind::Drive => self.drive.clone().into_iter().collect(),
            ScopeKind::AllFixed => self.all_fixed.clone(),
        }
    }
}

/// 드라이브 전체 검사에서 빼는 시스템 폴더인지.
/// 사용자가 고른 현재·선택 폴더 안에서는 이 규칙을 쓰지 않는다.
pub fn is_system_path(path: &Path) -> bool {
    // Windows 경로를 다른 운영체제 시험에서도 같은 규칙으로 읽는다.
    let text = path.to_string_lossy().replace('\\', "/");
    let names: Vec<String> = text
        .split('/')
        .filter(|part| !part.is_empty() && !part.ends_with(':'))
        .map(|part| part.to_lowercase())
        .collect();
    if names.iter().any(|name| name == "appdata") {
        return true;
    }
    // 드라이브 뿌리 바로 아래 이름만 시스템 폴더로 본다. 사용자가 만든
    // 하위 폴더 이름이 Windows여도 전체 검사에서 사라지지 않게 한다.
    let Some(first) = names.first() else { return false };
    // C:\Users\...처럼 계정 폴더가 첫 이름이면 그 아래 AppData만 위에서 걸린다.
    matches!(
        first.as_str(),
        "windows"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "recovery"
            | "$recycle.bin"
            | "system volume information"
    )
}

fn under_roots(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

/// 색인에서 검사 후보를 모은다.
///
/// 중복 검사는 같은 크기 후보만 경로를 만들고, 그림 정리는 그림 파일만
/// 경로를 만든다. 색인 전체 경로를 만들지 않아 큰 색인에서도 가볍다.
/// 돌려주는 값은 (후보 파일, 검사한 파일 수).
pub fn collect_from_index(
    index: &Index,
    scope: &ScanScope,
    tool: ScanTool,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Option<(Vec<DupFile>, usize)> {
    let mut scanned = 0usize;
    let mut by_size: HashMap<u64, Vec<(u32, u64)>> = HashMap::new();
    let mut images: Vec<DupFile> = Vec::new();

    for (seen, item) in index.items().enumerate() {
        if seen % 4096 == 0 && cancel.load(Ordering::Relaxed) {
            return None;
        }
        if item.is_known_dir() || item.size() == 0 || item.size() < scope.min_size {
            continue;
        }
        // 드라이브 글자로 먼저 거르면 다른 드라이브 경로를 만들지 않는다.
        if !scope.roots.is_empty()
            && scope.roots.iter().all(|root| {
                root.to_string_lossy().chars().next().is_some_and(|letter| {
                    item.drive_letter().is_some_and(|drive| !drive.eq_ignore_ascii_case(&letter))
                })
            })
        {
            continue;
        }
        let name = Path::new(item.raw_name());
        if tool == ScanTool::Photo && !crate::thumbs::is_image(name) {
            continue;
        }
        let path = item.path();
        if !under_roots(&path, &scope.roots) || is_system_path(&path) {
            continue;
        }
        scanned += 1;
        progress.store(scanned, Ordering::Relaxed);
        match tool {
            ScanTool::Duplicates => {
                by_size.entry(item.size()).or_default().push((item.id(), item.secs()));
            }
            ScanTool::Photo => {
                images.push(DupFile { path, size: item.size(), modified: item.secs() });
            }
        }
    }

    if tool == ScanTool::Photo {
        images.sort_by(|a, b| a.path.cmp(&b.path));
        return Some((images, scanned));
    }

    let mut files = Vec::new();
    for (size, ids) in by_size {
        if ids.len() < 2 {
            continue;
        }
        for (id, modified) in ids {
            files.push(DupFile { path: index.path_of(id), size, modified });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Some((files, scanned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_folders_are_excluded_only_at_drive_top_or_appdata() {
        assert!(is_system_path(Path::new(r"C:\Windows\System32\a.dll")));
        assert!(is_system_path(Path::new(r"C:\Program Files\App\a.exe")));
        assert!(is_system_path(Path::new(r"C:\Users\kim\AppData\Local\a.png")));
        assert!(!is_system_path(Path::new(r"C:\Users\kim\Pictures\Windows\a.png")));
        assert!(!is_system_path(Path::new(r"D:\Photos\a.png")));
    }

    #[test]
    fn scope_choice_returns_only_the_chosen_roots() {
        let choice = ScopeChoice {
            tool: ScanTool::Photo,
            current: Some(PathBuf::from(r"C:\Users\kim\Documents")),
            selected: None,
            picked: Some(PathBuf::from(r"D:\Photos")),
            drive: Some(PathBuf::from(r"C:\")),
            all_fixed: vec![PathBuf::from(r"C:\"), PathBuf::from(r"D:\")],
            min_size: 0,
        };
        assert_eq!(choice.roots_for(ScopeKind::Selected).len(), 0);
        assert_eq!(choice.roots_for(ScopeKind::Picked), vec![PathBuf::from(r"D:\Photos")]);
        assert_eq!(choice.roots_for(ScopeKind::AllFixed).len(), 2);
        assert!(ScopeKind::Drive.excludes_system());
        assert!(!ScopeKind::Current.excludes_system());
    }
}
