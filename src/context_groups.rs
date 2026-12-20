//! 우클릭 메뉴 커스텀 하위메뉴 그룹.
//!
//! 커스텀 구성 목록(`Settings::context_custom`) 안에 토큰으로 적는다.
//! - `group:<이름>` — 그룹 시작. 뒤에 오는 항목이 하위 메뉴로 접힌다.
//! - `endgroup` — 그룹 끝.
//!
//! 그룹 안에 그룹은 넣지 않는다. 설정 화면의 이동은 이 규칙을 깨는
//! 자리를 만들지 않고, 손으로 고친 설정이 규칙을 어기면 읽는 쪽에서
//! 너그럽게 풀어 준다(겹친 그룹은 하나로, 짝 없는 끝 표시는 무시).

/// 그룹 시작 토큰의 앞부분.
pub const GROUP_PREFIX: &str = "group:";
/// 그룹 끝 토큰.
pub const GROUP_END: &str = "endgroup";
/// 실제 메뉴에서 그룹 부모 항목의 id 앞부분. 뒤에 목록에서의 자리가 붙는다.
pub const GROUP_ID_PREFIX: &str = "ctx_custom_group:";

/// 그룹 시작 토큰이면 이름을 돌려준다.
pub fn group_name(token: &str) -> Option<&str> {
    token.strip_prefix(GROUP_PREFIX)
}

pub fn is_group_start(token: &str) -> bool {
    group_name(token).is_some()
}

pub fn is_group_end(token: &str) -> bool {
    token == GROUP_END
}

pub fn is_group_token(token: &str) -> bool {
    is_group_start(token) || is_group_end(token)
}

/// 그룹 이름을 한 줄 값으로 다듬는다. 비면 None.
pub fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name: String = name.chars().take(40).collect();
    (!name.is_empty()).then_some(name)
}

/// 목록에 그룹이 하나라도 있는지.
pub fn has_group(list: &[String]) -> bool {
    list.iter().any(|t| is_group_start(t))
}

/// 그룹 규칙(겹침 없음, 시작·끝 짝 맞음)을 지키는지.
pub fn is_valid(list: &[String]) -> bool {
    let mut inside = false;
    for token in list {
        if is_group_start(token) {
            if inside {
                return false;
            }
            inside = true;
        } else if is_group_end(token) {
            if !inside {
                return false;
            }
            inside = false;
        }
    }
    !inside
}

/// `at` 자리 항목이 그룹 안에 있는지. 그룹 시작·끝 토큰 자체는 거짓이다.
pub fn inside_group(list: &[String], at: usize) -> bool {
    let mut inside = false;
    for (i, token) in list.iter().enumerate() {
        if i == at {
            return inside && !is_group_token(token);
        }
        if is_group_start(token) {
            inside = true;
        } else if is_group_end(token) {
            inside = false;
        }
    }
    false
}

/// 그룹 시작 자리 목록.
pub fn group_starts(list: &[String]) -> Vec<usize> {
    list.iter().enumerate().filter(|(_, t)| is_group_start(t)).map(|(i, _)| i).collect()
}

/// `start`에서 시작한 그룹의 끝 토큰 자리. 끝이 없으면 목록 끝 다음 자리.
fn group_end_at(list: &[String], start: usize) -> usize {
    let mut i = start + 1;
    while i < list.len() {
        if is_group_end(&list[i]) {
            return i;
        }
        i += 1;
    }
    list.len()
}

/// 그룹 시작 자리 `start`의 자식 토큰들(항목 id와 구분선).
/// 겹친 그룹 시작·짝 없는 끝 표시는 건너뛴다.
pub fn children(list: &[String], start: usize) -> Vec<String> {
    let mut out = Vec::new();
    for token in list.iter().skip(start + 1) {
        if is_group_end(token) {
            break;
        }
        if !is_group_start(token) {
            out.push(token.clone());
        }
    }
    out
}

/// 새 그룹을 목록 끝에 만든다. 이름이 비면 만들지 않는다.
pub fn add_group(list: &mut Vec<String>, name: &str) -> bool {
    let Some(name) = clean_name(name) else { return false };
    list.push(format!("{GROUP_PREFIX}{name}"));
    list.push(GROUP_END.into());
    true
}

/// `at` 자리의 그룹 이름을 바꾼다.
pub fn rename_group(list: &mut [String], at: usize, name: &str) -> bool {
    let Some(name) = clean_name(name) else { return false };
    let Some(slot) = list.get_mut(at).filter(|t| is_group_start(t)) else { return false };
    *slot = format!("{GROUP_PREFIX}{name}");
    true
}

/// 그룹 껍데기만 벗긴다. 안에 있던 항목은 그 자리에 그대로 남는다.
/// `at`은 그룹 시작이나 끝 자리다.
pub fn unwrap_group(list: &mut Vec<String>, at: usize) {
    let Some(token) = list.get(at) else { return };
    let (start, end) = if is_group_start(token) {
        (at, group_end_at(list, at))
    } else if is_group_end(token) {
        // 짝이 되는 시작을 거꾸로 찾는다.
        let mut start = at;
        let mut found = false;
        while start > 0 {
            start -= 1;
            if is_group_start(&list[start]) {
                found = true;
                break;
            }
        }
        if !found {
            list.remove(at);
            return;
        }
        (start, at)
    } else {
        return;
    };
    if end < list.len() {
        list.remove(end);
    }
    list.remove(start);
}

/// 항목을 그룹 안으로 넣는다. `start`는 그룹 시작 자리.
/// 이미 들어 있는 항목은 옮겨 오고, 없는 항목은 새로 넣는다.
pub fn put_into_group(list: &mut Vec<String>, start: usize, id: &str) -> bool {
    if is_group_token(id) || id == "-" || !list.get(start).is_some_and(|t| is_group_start(t)) {
        return false;
    }
    let mut start = start;
    if let Some(pos) = list.iter().position(|t| t == id) {
        if inside_group(list, pos) && pos > start && pos < group_end_at(list, start) {
            return true; // 이미 이 그룹 안에 있다.
        }
        list.remove(pos);
        if pos < start {
            start -= 1;
        }
    }
    if !list.get(start).is_some_and(|t| is_group_start(t)) {
        return false;
    }
    let end = group_end_at(list, start);
    if end >= list.len() {
        list.push(id.to_string());
        list.push(GROUP_END.into());
    } else {
        list.insert(end, id.to_string());
    }
    true
}

/// 그룹 안 항목을 그룹 바로 뒤(밖)로 꺼낸다.
pub fn take_out_of_group(list: &mut Vec<String>, at: usize) -> bool {
    if !inside_group(list, at) {
        return false;
    }
    // 짝이 되는 그룹 시작을 거꾸로 찾는다.
    let mut start = at;
    while start > 0 && !is_group_start(&list[start]) {
        start -= 1;
    }
    if !is_group_start(&list[start]) {
        return false;
    }
    let item = list.remove(at);
    let end = group_end_at(list, start);
    if end >= list.len() {
        list.push(GROUP_END.into());
        list.push(item);
    } else {
        list.insert(end + 1, item);
    }
    true
}

/// 항목을 한 칸 옮긴다. 그룹 시작·끝 토큰을 옮기면 그룹 전체가 움직이고,
/// 일반 항목은 그룹 경계를 넘어 들어가거나 나올 수 있다.
/// 그룹 규칙을 깨는 이동은 하지 않는다.
pub fn move_item(list: &mut Vec<String>, at: usize, up: bool) -> bool {
    if at >= list.len() {
        return false;
    }
    if is_group_token(&list[at]) {
        return move_group(list, at, up);
    }
    let to = if up {
        if at == 0 {
            return false;
        }
        at - 1
    } else {
        if at + 1 >= list.len() {
            return false;
        }
        at + 1
    };
    let mut next = list.clone();
    next.swap(at, to);
    if !is_valid(&next) {
        return false;
    }
    *list = next;
    true
}

/// 그룹 전체(시작~끝)를 한 칸 옮긴다. 이웃이 다른 그룹이면 그룹끼리 자리를 바꾼다.
fn move_group(list: &mut Vec<String>, at: usize, up: bool) -> bool {
    // 그룹 구간 [start, end] (끝 토큰 포함). 끝이 없으면 목록 끝까지.
    let (start, end) = if is_group_start(&list[at]) {
        (at, group_end_at(list, at).min(list.len() - 1))
    } else {
        let mut start = at;
        while start > 0 && !is_group_start(&list[start]) {
            start -= 1;
        }
        if !is_group_start(&list[start]) {
            return false;
        }
        (start, at)
    };
    if up {
        if start == 0 {
            return false;
        }
        // 바로 위가 다른 그룹의 끝이면 그 그룹 전체와 바꾼다.
        let prev_start = if is_group_end(&list[start - 1]) {
            let mut s = start - 1;
            while s > 0 && !is_group_start(&list[s]) {
                s -= 1;
            }
            if is_group_start(&list[s]) { s } else { start - 1 }
        } else {
            start - 1
        };
        let block: Vec<String> = list.drain(start..=end).collect();
        for (i, token) in block.into_iter().enumerate() {
            list.insert(prev_start + i, token);
        }
    } else {
        if end + 1 >= list.len() {
            return false;
        }
        // 바로 아래가 다른 그룹의 시작이면 그 그룹 전체와 바꾼다.
        let next_end = if is_group_start(&list[end + 1]) {
            group_end_at(list, end + 1).min(list.len() - 1)
        } else {
            end + 1
        };
        let block: Vec<String> = list.drain(start..=end).collect();
        let insert_at = next_end + 1 - block.len();
        for (i, token) in block.into_iter().enumerate() {
            list.insert(insert_at + i, token);
        }
    }
    is_valid(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn group_tokens_round_trip_through_names() {
        let mut l = list(&["open"]);
        assert!(add_group(&mut l, "  내   도구\n모음 "));
        assert_eq!(l, list(&["open", "group:내 도구 모음", "endgroup"]));
        assert!(rename_group(&mut l, 1, "자주 쓰는 것"));
        assert_eq!(group_name(&l[1]), Some("자주 쓰는 것"));
        assert!(!add_group(&mut l, "   "));
        assert!(!rename_group(&mut l, 0, "x"));
        assert!(is_valid(&l));
    }

    #[test]
    fn children_and_inside_follow_the_tokens() {
        let l = list(&["open", "group:도구", "copy", "-", "paste", "endgroup", "delete"]);
        assert_eq!(children(&l, 1), list(&["copy", "-", "paste"]));
        assert!(inside_group(&l, 2));
        assert!(!inside_group(&l, 1));
        assert!(!inside_group(&l, 5));
        assert!(!inside_group(&l, 6));
        assert_eq!(group_starts(&l), vec![1]);
        assert!(has_group(&l));
        assert!(!has_group(&list(&["open", "-"])));
    }

    #[test]
    fn unwrapping_keeps_the_items() {
        let mut l = list(&["open", "group:도구", "copy", "paste", "endgroup", "delete"]);
        unwrap_group(&mut l, 1);
        assert_eq!(l, list(&["open", "copy", "paste", "delete"]));
        let mut l = list(&["group:도구", "copy", "endgroup"]);
        unwrap_group(&mut l, 2);
        assert_eq!(l, list(&["copy"]));
        // 짝 없는 끝 표시는 그것만 지운다.
        let mut l = list(&["open", "endgroup"]);
        unwrap_group(&mut l, 1);
        assert_eq!(l, list(&["open"]));
    }

    #[test]
    fn moving_an_item_crosses_the_group_boundary() {
        // 아래로 옮기면 그룹 안으로 들어간다.
        let mut l = list(&["copy", "group:도구", "paste", "endgroup"]);
        assert!(move_item(&mut l, 0, false));
        assert_eq!(l, list(&["group:도구", "copy", "paste", "endgroup"]));
        // 위로 옮기면 그룹 밖으로 나온다.
        assert!(move_item(&mut l, 1, true));
        assert_eq!(l, list(&["copy", "group:도구", "paste", "endgroup"]));
        // 끝 토큰을 넘어 아래로 옮기면 밖으로 나온다.
        let mut l = list(&["group:도구", "copy", "endgroup", "delete"]);
        assert!(move_item(&mut l, 1, false));
        assert_eq!(l, list(&["group:도구", "endgroup", "copy", "delete"]));
        assert!(is_valid(&l));
    }

    #[test]
    fn moving_a_group_moves_the_whole_block() {
        let mut l = list(&["open", "group:도구", "copy", "endgroup", "delete"]);
        assert!(move_item(&mut l, 1, true));
        assert_eq!(l, list(&["group:도구", "copy", "endgroup", "open", "delete"]));
        assert!(move_item(&mut l, 0, false));
        assert_eq!(l, list(&["open", "group:도구", "copy", "endgroup", "delete"]));
        // 그룹끼리는 통째로 자리를 바꾼다.
        let mut l = list(&["group:가", "copy", "endgroup", "group:나", "paste", "endgroup"]);
        assert!(move_item(&mut l, 3, true));
        assert_eq!(l, list(&["group:나", "paste", "endgroup", "group:가", "copy", "endgroup"]));
        assert!(move_item(&mut l, 0, false));
        assert_eq!(l, list(&["group:가", "copy", "endgroup", "group:나", "paste", "endgroup"]));
        // 맨 위·맨 아래에서는 더 못 간다.
        assert!(!move_item(&mut l, 0, true));
        let last = l.len() - 1;
        assert!(!move_item(&mut l, last, false));
    }

    #[test]
    fn putting_in_and_taking_out() {
        let mut l = list(&["open", "group:도구", "copy", "endgroup", "delete"]);
        // 밖에 있던 항목을 넣으면 끝 토큰 바로 앞에 붙는다.
        assert!(put_into_group(&mut l, 1, "delete"));
        assert_eq!(l, list(&["open", "group:도구", "copy", "delete", "endgroup"]));
        // 이미 안에 있으면 그대로다.
        assert!(put_into_group(&mut l, 1, "copy"));
        assert_eq!(l, list(&["open", "group:도구", "copy", "delete", "endgroup"]));
        // 없던 항목도 넣을 수 있다.
        assert!(put_into_group(&mut l, 1, "paste"));
        assert_eq!(children(&l, 1), list(&["copy", "delete", "paste"]));
        // 구분선과 그룹 토큰은 넣지 않는다.
        assert!(!put_into_group(&mut l, 1, "-"));
        assert!(!put_into_group(&mut l, 0, "rename"));
        // 밖으로 꺼내면 그룹 바로 뒤에 놓인다.
        assert!(take_out_of_group(&mut l, 2));
        assert_eq!(l, list(&["open", "group:도구", "delete", "paste", "endgroup", "copy"]));
        assert!(!take_out_of_group(&mut l, 0));
        assert!(is_valid(&l));
    }

    #[test]
    fn broken_grouping_is_detected() {
        assert!(!is_valid(&list(&["group:가", "group:나", "endgroup", "endgroup"])));
        assert!(!is_valid(&list(&["endgroup"])));
        assert!(!is_valid(&list(&["group:가", "copy"])));
        assert!(is_valid(&list(&["open", "-"])));
    }
}
