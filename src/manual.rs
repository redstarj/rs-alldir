//! 사용설명서: 원본은 저장소 `docs/manual/manual.ko.md` / `manual.en.md`이고,
//! 빌드에 그대로 포함해 앱 자동업데이트와 함께 같은 버전으로 갱신된다.
//! 자동 갱신 규칙은 `docs/manual/README.md` 참고. 핵심은 테스트가 강제한다:
//! 설명서 버전 = Cargo 버전, 메뉴 액션은 모두 설명서에 있어야 한다.

use crate::lang::Lang;

pub const MANUAL_KO: &str = include_str!("../docs/manual/manual.ko.md");
pub const MANUAL_EN: &str = include_str!("../docs/manual/manual.en.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    /// 이 장이 설명하는 메뉴 액션 id들 (`<!-- actions: ... -->` 줄).
    pub actions: Vec<String>,
    /// 본문 줄들 (그림 참조 줄 포함, actions 줄은 뺀다).
    pub lines: Vec<String>,
}

pub fn version_of(manual: &str) -> Option<&str> {
    manual.lines().find_map(|line| {
        line.trim()
            .strip_prefix("<!-- manual-version:")
            .and_then(|rest| rest.strip_suffix("-->"))
            .map(str::trim)
    })
}

pub fn parse(manual: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in manual.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            sections.push(Section { title: title.trim().to_string(), actions: Vec::new(), lines: Vec::new() });
            continue;
        }
        let Some(section) = sections.last_mut() else { continue };
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("<!-- actions:").and_then(|r| r.strip_suffix("-->")) {
            section.actions = rest.split_whitespace().map(str::to_string).collect();
            continue;
        }
        section.lines.push(line.to_string());
    }
    for section in &mut sections {
        while section.lines.first().is_some_and(|l| l.trim().is_empty()) {
            section.lines.remove(0);
        }
        while section.lines.last().is_some_and(|l| l.trim().is_empty()) {
            section.lines.pop();
        }
    }
    sections
}

/// 지금 언어의 설명서 장 목록. 일본어·중국어 본문은 아직 없어 영어로 보여 준다.
pub fn sections(lang: Lang) -> Vec<Section> {
    parse(match lang {
        Lang::Ko => MANUAL_KO,
        _ => MANUAL_EN,
    })
}

pub fn version() -> &'static str {
    version_of(MANUAL_KO).unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// 제목이나 본문에 검색어가 든 장의 자리들. 빈 검색어는 전부.
pub fn search(sections: &[Section], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    sections
        .iter()
        .enumerate()
        .filter(|(_, section)| {
            query.is_empty()
                || section.title.to_lowercase().contains(&query)
                || section.actions.iter().any(|a| a.contains(&query))
                || section.lines.iter().any(|l| l.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect()
}

/// 설명서 그림 바이트. 앱 안에 함께 넣어 업데이트와 같은 그림을 보여 준다.
pub fn image_bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "media-preview-mockup.png" => include_bytes!("../docs/manual/images/media-preview-mockup.png"),
        "basket-palette-mockup.png" => include_bytes!("../docs/manual/images/basket-palette-mockup.png"),
        "space-map-mockup.png" => include_bytes!("../docs/manual/images/space-map-mockup.png"),
        "job-queue-mockup.png" => include_bytes!("../docs/manual/images/job-queue-mockup.png"),
        "classify-mockup.png" => include_bytes!("../docs/manual/images/classify-mockup.png"),
        "duplicates-mockup.png" => include_bytes!("../docs/manual/images/duplicates-mockup.png"),
        "photo-cleanup-mockup.png" => include_bytes!("../docs/manual/images/photo-cleanup-mockup.png"),
        "scan-scope-mockup.png" => include_bytes!("../docs/manual/images/scan-scope-mockup.png"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn menu_action_ids() -> HashSet<String> {
        let mut ids = HashSet::new();
        let mut push = |id: &str| {
            if !id.is_empty() && !id.starts_with("submenu_") && !id.starts_with("go_fav") && !id.starts_with("go_recent") {
                ids.insert(id.to_string());
            }
        };
        for menu in crate::theme::MENUS {
            for &(_, id) in menu.items {
                push(id);
                if let Some(sub) = crate::theme::submenu(id) {
                    for &(_, child) in sub {
                        push(child);
                    }
                }
            }
        }
        for &(_, id) in crate::theme::CONTEXT_ITEMS.iter().chain(crate::theme::EXTRA_ITEMS.iter()) {
            push(id);
        }
        ids
    }

    fn documented_ids(manual: &str) -> HashSet<String> {
        parse(manual).into_iter().flat_map(|s| s.actions).collect()
    }

    #[test]
    fn manual_version_matches_cargo() {
        assert_eq!(version_of(MANUAL_KO), Some(env!("CARGO_PKG_VERSION")), "manual.ko.md 버전 표기를 Cargo 버전과 맞추세요");
        assert_eq!(version_of(MANUAL_EN), Some(env!("CARGO_PKG_VERSION")), "manual.en.md 버전 표기를 Cargo 버전과 맞추세요");
    }

    #[test]
    fn every_menu_action_is_documented() {
        let documented = documented_ids(MANUAL_KO);
        let missing: Vec<String> = menu_action_ids().difference(&documented).cloned().collect();
        assert!(missing.is_empty(), "설명서에 없는 메뉴 액션: {missing:?} — docs/manual/manual.ko.md와 manual.en.md에 장을 추가하세요");
    }

    #[test]
    fn documented_actions_exist() {
        let known = menu_action_ids();
        let unknown: Vec<String> = documented_ids(MANUAL_KO).difference(&known).cloned().collect();
        assert!(unknown.is_empty(), "메뉴에 없는 액션이 설명서에 있습니다: {unknown:?}");
    }

    #[test]
    fn korean_and_english_manuals_match() {
        let ko = parse(MANUAL_KO);
        let en = parse(MANUAL_EN);
        assert_eq!(ko.len(), en.len(), "한국어/영어 설명서 장 수가 다릅니다");
        for (k, e) in ko.iter().zip(&en) {
            assert_eq!(k.actions, e.actions, "장 '{}'의 actions가 영어판과 다릅니다", k.title);
            assert!(!k.lines.is_empty(), "장 '{}' 본문이 비었습니다", k.title);
            assert!(!e.lines.is_empty(), "영어 장 '{}' 본문이 비었습니다", e.title);
        }
    }

    #[test]
    fn manual_images_exist() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/manual");
        for manual in [MANUAL_KO, MANUAL_EN] {
            for line in manual.lines() {
                if let Some(start) = line.find("](images/") {
                    let rest = &line[start + 2..];
                    let Some(end) = rest.find(')') else { panic!("그림 참조가 닫히지 않았습니다: {line}") };
                    let path = root.join(&rest[..end]);
                    assert!(path.exists(), "설명서 그림이 없습니다: {}", path.display());
                }
            }
        }
    }

    #[test]
    fn manual_images_are_embedded() {
        for manual in [MANUAL_KO, MANUAL_EN] {
            for line in manual.lines() {
                if let Some(start) = line.find("](images/") {
                    let rest = &line[start + 2..];
                    let name = &rest["images/".len()..rest.find(')').unwrap()];
                    assert!(image_bytes(name).is_some(), "앱에 포함되지 않은 설명서 그림: {name}");
                }
            }
        }
    }

    #[test]
    fn changelog_has_current_version() {
        let version = env!("CARGO_PKG_VERSION");
        for name in ["CHANGELOG.md", "CHANGELOG.en.md"] {
            let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap();
            assert!(text.contains(&format!("## {version} ")), "{name}에 {version} 항목이 없습니다");
        }
    }

    #[test]
    fn search_finds_sections_by_title_body_and_action() {
        let sections = sections(Lang::Ko);
        assert_eq!(search(&sections, "").len(), sections.len());
        assert!(search(&sections, "그림 정리").iter().any(|&i| sections[i].title.contains("그림 정리")));
        assert!(search(&sections, "photo_cleanup").iter().any(|&i| sections[i].actions.contains(&"photo_cleanup".to_string())));
        assert!(search(&sections, "없는검색어xyz").is_empty());
    }
}
