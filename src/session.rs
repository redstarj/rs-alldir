//! 마지막으로 열어 둔 패널과 탭을 적고 읽는다. 패널 하나가 한 줄: `보던 탭 번호|경로|경로…`.
//! `|`는 Windows 경로에 쓸 수 없는 글자라 구분자로 안전하다.

use std::path::PathBuf;

pub const FILE_NAME: &str = "session.txt";

pub fn encode(panels: &[(usize, Vec<PathBuf>)]) -> String {
    panels
        .iter()
        .map(|(current, tabs)| {
            let paths: Vec<String> = tabs.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            format!("{current}|{}\n", paths.join("|"))
        })
        .collect()
}

pub fn decode(text: &str) -> Vec<(usize, Vec<PathBuf>)> {
    text.lines()
        .map(|line| {
            let mut parts = line.split('|');
            let current = parts.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            let tabs: Vec<PathBuf> = parts.filter(|p| !p.is_empty()).map(PathBuf::from).collect();
            (current.min(tabs.len().saturating_sub(1)), tabs)
        })
        .collect()
}

/// 지금도 열 수 있는 폴더인지. 끊긴 네트워크 위치는 묻다가 멈출 수 있어 열지 않는다.
pub fn openable(path: &std::path::Path) -> bool {
    if crate::mypc::is(path) {
        return true;
    }
    let text = path.to_string_lossy();
    !text.starts_with(r"\\") && crate::mypc::is_local(path) && path.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_and_tabs_survive_a_round_trip() {
        let panels = vec![(1, vec![PathBuf::from(r"C:\a b"), PathBuf::from("::mypc::")]), (0, vec![PathBuf::from(r"D:\")])];
        assert_eq!(decode(&encode(&panels)), panels);
    }

    #[test]
    fn broken_lines_do_not_point_past_the_tabs() {
        assert_eq!(decode("9|C:\\\n\nx|"), vec![(0, vec![PathBuf::from("C:\\")]), (0, vec![]), (0, vec![])]);
    }
}
