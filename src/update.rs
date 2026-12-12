//! 새 버전이 나왔는지 확인한다. 사용자가 누를 때만 GitHub에 묻는다.

/// 배포 페이지. 여기로 요청하면 최신 릴리스의 주소(태그 포함)로 넘겨 준다.
pub const LATEST_URL: &str = "https://github.com/redstarj/rs-alldir/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// 새 버전이 있다.
    Newer(String),
    /// 지금이 최신이다.
    Latest,
    /// 확인하지 못했다 (네트워크 등).
    Failed,
}

/// 응답 머리말의 `location`에서 버전을 꺼낸다. 숫자와 점이 아니면 믿지 않는다.
pub fn version_from_headers(headers: &str) -> Option<String> {
    let location = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then(|| value.trim())
    })?;
    let (_, tag) = location.split_once("/releases/tag/")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let numbers = version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    numbers.then(|| version.to_string())
}

/// `latest`가 `current`보다 새 버전인지 (`1.10.0` > `1.9.0`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let numbers = |v: &str| {
        let mut parts: Vec<u64> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        parts.resize(parts.len().max(4), 0);
        parts
    };
    numbers(latest) > numbers(current)
}

/// GitHub에 최신 버전을 묻는다. 네트워크를 기다리므로 화면 스레드에서 부르지 않는다.
/// Windows에 들어 있는 `curl`을 써서 주소 하나의 머리말만 받고, 내려받지는 않는다.
pub fn check(current: &str) -> Status {
    let mut command = match std::env::var_os("SystemRoot") {
        // 검색 경로에 있는 다른 curl이 실행되지 않게 전체 경로를 쓴다.
        Some(root) => std::process::Command::new(std::path::Path::new(&root).join("System32").join("curl.exe")),
        None => std::process::Command::new("curl"),
    };
    command.args(["--silent", "--head", "--max-time", "10", LATEST_URL]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let latest = command.output().ok().filter(|o| o.status.success()).and_then(|o| version_from_headers(&String::from_utf8_lossy(&o.stdout)));
    match latest {
        Some(v) if is_newer(&v, current) => Status::Newer(v),
        Some(_) => Status::Latest,
        None => Status::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_where_github_redirects_to() {
        let headers = "HTTP/1.1 302 Found\r\nServer: GitHub.com\r\nLocation: https://github.com/redstarj/rs-alldir/releases/tag/v0.12.3\r\n\r\n";
        assert_eq!(version_from_headers(headers).as_deref(), Some("0.12.3"));
        assert_eq!(version_from_headers("location: https://github.com/o/r/releases/tag/1.0.0\r\n").as_deref(), Some("1.0.0"));
        for bad in ["", "HTTP/1.1 404 Not Found\r\n", "Location: https://github.com/login\r\n", "Location: https://x/releases/tag/v<script>\r\n"] {
            assert_eq!(version_from_headers(bad), None, "{bad}");
        }
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.8.0", "0.7.1"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.7.1", "0.8.0"));
        assert!(!is_newer("0.8", "0.8.0"));
    }

    #[test]
    #[ignore = "네트워크를 쓴다: 직접 실행"]
    fn github_answers_with_a_version() {
        assert_eq!(check("0.0.1"), Status::Newer(env!("CARGO_PKG_VERSION").to_string()));
        assert_eq!(check("999.0.0"), Status::Latest);
    }
}
