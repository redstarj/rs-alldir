//! "편집"이 띄울 프로그램.

use std::ffi::OsString;
use std::path::Path;

/// 설정의 편집 프로그램(`program`, 비어 있으면 메모장)으로 `file`을 여는 명령: (실행 파일, 인수).
pub fn command(program: &str, file: &Path) -> (OsString, Vec<OsString>) {
    let file = OsString::from(file);
    if program.is_empty() {
        return ("notepad.exe".into(), vec![file]);
    }
    let script = Path::new(program).extension().is_some_and(|e| e.eq_ignore_ascii_case("py") || e.eq_ignore_ascii_case("pyw"));
    if script {
        return ("pythonw".into(), vec![program.into(), file]);
    }
    (program.into(), vec![file])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notepad_unless_chosen_and_python_scripts_run_through_python() {
        let file = Path::new(r"C:\a b\x.txt");
        assert_eq!(command("", file), ("notepad.exe".into(), vec![file.into()]));
        assert_eq!(command(r"C:\tools\edit.exe", file), (r"C:\tools\edit.exe".into(), vec![file.into()]));
        assert_eq!(command(r"C:\my editor\main.PY", file), ("pythonw".into(), vec![r"C:\my editor\main.PY".into(), file.into()]));
    }
}
