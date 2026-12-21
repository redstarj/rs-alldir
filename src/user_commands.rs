//! 사용자 명령: 우클릭 메뉴에서 선택한 파일을 스크립트·프로그램에 넘긴다.
//!
//! 명령 글의 자리표시자:
//! - `{files}` 고른 파일 전체 경로(따옴표로 감싸 공백으로 이음)
//! - `{file}` 처음 고른 파일(없으면 지금 폴더)
//! - `{dir}` 지금 폴더
//! - `{name}` 처음 고른 파일 이름(없으면 지금 폴더 이름)
//! 자리표시자가 없으면 고른 파일 경로를 명령 뒤에 붙인다.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserCommand {
    pub name: String,
    pub command: String,
}

impl UserCommand {
    pub fn new(name: &str, command: &str) -> Option<Self> {
        let name = clean(name);
        let command = clean(command);
        (!name.is_empty() && !command.is_empty()).then_some(Self { name, command })
    }

    /// 설정 파일 한 줄 값. 이름과 명령은 탭으로 나눈다.
    pub fn encode(&self) -> String {
        format!("{}\t{}", clean(&self.name), clean(&self.command))
    }

    pub fn decode(value: &str) -> Option<Self> {
        let (name, command) = value.split_once('\t')?;
        Self::new(name, command)
    }
}

fn clean(value: &str) -> String {
    value.replace(['\r', '\n', '\t'], " ").trim().to_string()
}

/// 셸에 넘길 경로 하나를 감싼다. Windows(cmd)는 큰따옴표, 그 외는 작은따옴표.
pub fn quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        format!("\"{}\"", text.replace('"', "\\\""))
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// 자리표시자를 실제 경로로 바꾼 실행 명령을 만든다.
pub fn expand(template: &str, selected: &[PathBuf], dir: &Path) -> String {
    let first = selected.first().map(PathBuf::as_path).unwrap_or(dir);
    let files = if selected.is_empty() {
        quote(dir)
    } else {
        selected.iter().map(|p| quote(p)).collect::<Vec<_>>().join(" ")
    };
    let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| first.to_string_lossy().into_owned());
    let mut out = template
        .replace("{files}", &files)
        .replace("{file}", &quote(first))
        .replace("{dir}", &quote(dir))
        .replace("{name}", &name);
    if !template.contains("{files}") && !template.contains("{file}") && !template.contains("{dir}") && !template.contains("{name}") {
        out.push(' ');
        out.push_str(&files);
    }
    out
}

/// 명령을 셸로 실행한다. 성공하면 실행한 명령 글을 돌려준다.
pub fn run(command: &UserCommand, selected: &[PathBuf], dir: &Path) -> Result<String, String> {
    let line = expand(&command.command, selected, dir);
    let mut process = if cfg!(windows) {
        let mut p = std::process::Command::new("cmd");
        p.args(["/C", &line]);
        p
    } else {
        let mut p = std::process::Command::new("sh");
        p.args(["-c", &line]);
        p
    };
    if dir.is_dir() {
        process.current_dir(dir);
    }
    process.spawn().map(|_| line).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_expand_with_quoted_paths() {
        let dir = Path::new("/tmp/my dir");
        let selected = vec![PathBuf::from("/tmp/my dir/a b.png"), PathBuf::from("/tmp/my dir/c.png")];
        let out = expand("tool {files} --out {dir} --first {file} --name {name}", &selected, dir);
        if cfg!(windows) {
            assert_eq!(out, "tool \"/tmp/my dir/a b.png\" \"/tmp/my dir/c.png\" --out \"/tmp/my dir\" --first \"/tmp/my dir/a b.png\" --name a b.png");
        } else {
            assert_eq!(out, "tool '/tmp/my dir/a b.png' '/tmp/my dir/c.png' --out '/tmp/my dir' --first '/tmp/my dir/a b.png' --name a b.png");
        }
    }

    #[test]
    fn no_placeholder_appends_selected_files() {
        let dir = Path::new("/tmp/x");
        let selected = vec![PathBuf::from("/tmp/x/a.txt")];
        assert!(expand("notepad", &selected, dir).starts_with("notepad "));
        assert!(expand("tool {dir}", &[], dir).contains("x"));
    }

    #[test]
    fn settings_line_round_trips() {
        let command = UserCommand::new("사진 줄이기", "magick {files} -resize 50%").unwrap();
        assert_eq!(UserCommand::decode(&command.encode()), Some(command));
        assert!(UserCommand::new("", "x").is_none());
        assert!(UserCommand::decode("이름만").is_none());
    }
}
