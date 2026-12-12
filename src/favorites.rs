//! 즐겨찾기 폴더 저장: 한 줄에 경로 하나.

use std::path::PathBuf;

pub fn serialize(list: &[PathBuf]) -> String {
    list.iter()
        .map(|p| p.to_string_lossy())
        .filter(|p| !p.contains('\n') && !p.contains('\r'))
        .map(|p| format!("{p}\n"))
        .collect()
}

pub fn parse(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let p = PathBuf::from(line);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_in_order_and_skips_blank_and_repeated_lines() {
        let list = vec![PathBuf::from(r"D:\사진"), PathBuf::from(r"C:\일 감")];
        assert_eq!(parse(&serialize(&list)), list);
        assert_eq!(parse("C:\\a\r\n\nC:\\a\nC:\\b\n"), vec![PathBuf::from(r"C:\a"), PathBuf::from(r"C:\b")]);
    }
}
