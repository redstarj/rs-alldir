//! 명령 팔레트 검색: 기존 메뉴 동작 목록을 그대로 재사용하고,
//! 한국어·영어 이름과 한글 초성으로 찾을 수 있게 한다.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub category: String,
    pub keywords: String,
}

const CHOSEONG: &[char] = &[
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

pub fn choseong(text: &str) -> String {
    text.chars()
        .map(|ch| {
            let code = ch as u32;
            if (0xAC00..=0xD7A3).contains(&code) {
                CHOSEONG[((code - 0xAC00) / 588) as usize]
            } else {
                ch.to_ascii_lowercase()
            }
        })
        .collect()
}

fn score(command: &Command, query: &str) -> Option<i32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let label = command.label.to_lowercase();
    let haystack = format!("{} {} {}", label, command.category.to_lowercase(), command.keywords.to_lowercase());
    if label == query {
        return Some(100);
    }
    if label.starts_with(&query) {
        return Some(80);
    }
    if haystack.contains(&query) {
        return Some(60);
    }
    // 초성만 친 경우: "ㅈㅂ" → "중복", "ㅁㄹㅂㄱ" → "미리보기".
    let query_cho = choseong(&query).replace(' ', "");
    if !query_cho.is_empty() && query_cho.chars().all(|ch| CHOSEONG.contains(&ch)) {
        let label_cho = choseong(&label).replace(' ', "");
        if label_cho.starts_with(&query_cho) {
            return Some(70);
        }
        if label_cho.contains(&query_cho) {
            return Some(50);
        }
    }
    // 띄어 쓴 낱말은 모두 들어 있어야 한다.
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.len() > 1 && words.iter().all(|word| haystack.contains(word)) {
        return Some(40);
    }
    None
}

/// 최근 실행 명령을 앞에 두고, 검색어가 있으면 점수순으로 거른다.
/// 같은 id는 한 번만 남긴다.
pub fn filter(commands: Vec<Command>, query: &str, recent: &[String]) -> Vec<Command> {
    let mut seen = std::collections::HashSet::new();
    let mut scored: Vec<(i32, usize, Command)> = Vec::new();
    for (index, command) in commands.into_iter().enumerate() {
        if !seen.insert(command.id.clone()) {
            continue;
        }
        let Some(mut points) = score(&command, query) else { continue };
        if let Some(pos) = recent.iter().position(|id| id == &command.id) {
            points += 30 - (pos.min(29) as i32);
        }
        scored.push((points, index, command));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, command)| command).collect()
}

pub fn remember(recent: &mut Vec<String>, id: &str) {
    recent.retain(|old| old != id);
    recent.insert(0, id.to_string());
    recent.truncate(12);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(id: &str, label: &str, keywords: &str) -> Command {
        Command { id: id.into(), label: label.into(), category: "도구".into(), keywords: keywords.into() }
    }

    #[test]
    fn korean_english_and_choseong_search() {
        let commands = vec![
            cmd("find_duplicates", "중복 파일 찾기", "find duplicates"),
            cmd("toggle_preview", "미리보기 켜기/끄기", "toggle preview"),
            cmd("basket_add", "담기 바구니에 담기", "add to basket shelf"),
        ];
        assert_eq!(filter(commands.clone(), "중복", &[])[0].id, "find_duplicates");
        assert_eq!(filter(commands.clone(), "duplicates", &[])[0].id, "find_duplicates");
        assert_eq!(filter(commands.clone(), "ㅈㅂ", &[])[0].id, "find_duplicates");
        assert_eq!(filter(commands.clone(), "ㅁㄹㅂㄱ", &[])[0].id, "toggle_preview");
        assert_eq!(filter(commands, "basket", &[])[0].id, "basket_add");
    }

    #[test]
    fn recent_commands_come_first_without_duplicates() {
        let commands = vec![cmd("a", "가", ""), cmd("b", "나", ""), cmd("b", "나", "")];
        let found = filter(commands, "", &["b".into()]);
        assert_eq!(found.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        let mut recent = vec!["a".into(), "b".into()];
        remember(&mut recent, "b");
        assert_eq!(recent, ["b", "a"]);
    }
}
