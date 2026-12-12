//! 보기 방식 저장: 목록 크기와, 폴더마다 사용자가 직접 고른 썸네일 보기 여부.
//! 형식은 사람이 읽을 수 있는 텍스트다. 첫 줄 `scale<탭>1.5`, 이어서 `T<탭>경로`(썸네일) / `F<탭>경로`(자세히).
//! 패널별 정렬은 `sort1<탭>size<탭>desc` 처럼 적는다.

use crate::panel::SortKey;
use std::collections::HashMap;
use std::path::PathBuf;

pub const MIN_SCALE: f32 = 0.8;
pub const MAX_SCALE: f32 = 2.4;

/// 패널 네 개의 정렬 (기준, 오름차순 여부).
pub type Sorts = [(SortKey, bool); 4];
pub const DEFAULT_SORTS: Sorts = [(SortKey::Name, true); 4];

const KEYS: [(SortKey, &str); 4] =
    [(SortKey::Name, "name"), (SortKey::Size, "size"), (SortKey::Date, "date"), (SortKey::Kind, "kind")];

pub fn serialize(scale: f32, memory: &HashMap<PathBuf, bool>, sorts: &Sorts) -> String {
    let mut rows: Vec<(&PathBuf, &bool)> = memory.iter().collect();
    rows.sort();
    let mut out = format!("scale\t{scale:.2}\n");
    for (i, (key, asc)) in sorts.iter().enumerate() {
        let name = KEYS.iter().find(|(k, _)| k == key).map_or("name", |(_, n)| n);
        out.push_str(&format!("sort{}\t{name}\t{}\n", i + 1, if *asc { "asc" } else { "desc" }));
    }
    for (p, on) in rows {
        let path = p.to_string_lossy();
        // 줄바꿈이 든 이름은 형식을 깨므로 저장하지 않는다.
        if path.contains('\n') || path.contains('\r') {
            continue;
        }
        out.push_str(&format!("{}\t{path}\n", if *on { 'T' } else { 'F' }));
    }
    out
}

/// 망가진 줄은 건너뛴다. 배율은 허용 범위로 맞춘다.
pub fn parse(text: &str) -> (f32, HashMap<PathBuf, bool>, Sorts) {
    let mut scale = 1.0;
    let mut sorts = DEFAULT_SORTS;
    let mut memory = HashMap::new();
    for line in text.lines() {
        let Some((tag, rest)) = line.split_once('\t') else { continue };
        match tag {
            "scale" => {
                if let Ok(v) = rest.trim().parse::<f32>() {
                    if v.is_finite() {
                        scale = v.clamp(MIN_SCALE, MAX_SCALE);
                    }
                }
            }
            "T" | "F" if !rest.is_empty() => {
                memory.insert(PathBuf::from(rest), tag == "T");
            }
            "sort1" | "sort2" | "sort3" | "sort4" => {
                let idx = usize::from(tag.as_bytes()[4] - b'1');
                if let Some((name, dir)) = rest.split_once('\t') {
                    if let Some((key, _)) = KEYS.iter().find(|(_, n)| *n == name) {
                        sorts[idx] = (*key, dir != "desc");
                    }
                }
            }
            _ => {}
        }
    }
    (scale, memory, sorts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut m = HashMap::new();
        m.insert(PathBuf::from(r"C:\사진\여행 2024"), true);
        m.insert(PathBuf::from(r"C:\문서"), false);
        let sorts = [(SortKey::Date, false), (SortKey::Name, true), (SortKey::Kind, true), (SortKey::Size, false)];
        let (s, back, got) = parse(&serialize(1.5, &m, &sorts));
        assert_eq!(got, sorts);
        assert!((s - 1.5).abs() < 0.01);
        assert_eq!(back, m);
    }

    #[test]
    fn garbage_is_ignored_and_scale_is_clamped() {
        let (s, m, sorts) = parse("sort9\tsize\tasc\nsort1\tbogus\tasc\nsort2\nscale\t99\nzzz\nT\t\nX\tC:\\a\nT\tC:\\ok\nscale\tnan\n");
        assert_eq!(s, MAX_SCALE);
        assert_eq!(m.len(), 1);
        assert_eq!(sorts, DEFAULT_SORTS);
        assert_eq!(m.get(&PathBuf::from(r"C:\ok")), Some(&true));
        let (s, m, _) = parse("");
        assert_eq!(s, 1.0);
        assert!(m.is_empty());
    }
}
