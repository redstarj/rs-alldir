//! "편집"이 띄울 외부 프로그램. 설정이 비어 있으면 내장 편집기를 쓴다.

use std::ffi::OsString;
use std::path::Path;

/// 설정의 편집 프로그램(`program`)으로 `file`을 여는 명령: (실행 파일, 인수). 비어 있으면 None.
pub fn command(program: &str, file: &Path) -> Option<(OsString, Vec<OsString>)> {
    if program.is_empty() {
        return None;
    }
    let file = OsString::from(file);
    let script = Path::new(program).extension().is_some_and(|e| e.eq_ignore_ascii_case("py") || e.eq_ignore_ascii_case("pyw"));
    if script {
        return Some(("pythonw".into(), vec![program.into(), file]));
    }
    Some((program.into(), vec![file]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_unless_chosen_and_python_scripts_run_through_python() {
        let file = Path::new(r"C:\a b\x.txt");
        assert_eq!(command("", file), None);
        assert_eq!(command("notepad.exe", file), Some(("notepad.exe".into(), vec![file.into()])));
        assert_eq!(command(r"C:\tools\edit.exe", file), Some((r"C:\tools\edit.exe".into(), vec![file.into()])));
        assert_eq!(command(r"C:\my editor\main.PY", file), Some(("pythonw".into(), vec![r"C:\my editor\main.PY".into(), file.into()])));
    }
}
