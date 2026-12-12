//! 한글 글꼴 등록. egui 기본 글꼴에는 한글이 없다.
//!
//! 우선순위: 실행 파일 옆 `fonts/` 폴더의 글꼴(파일 이름순) → Windows의 맑은 고딕.
//! 영문 모양은 egui 기본 글꼴 그대로 두고, 한글 글꼴은 뒤에 대체 글꼴로 붙인다.

use std::path::{Path, PathBuf};

use eframe::egui;

/// ttf/otf/ttc 파일 머리말인지 확인한다 (깨진 파일을 넘기면 egui가 패닉한다).
fn looks_like_font(data: &[u8]) -> bool {
    matches!(data.get(..4), Some([0, 1, 0, 0] | b"OTTO" | b"ttcf" | b"true"))
}

fn fonts_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|x| e.eq_ignore_ascii_case(x)))
        })
        .collect();
    out.sort();
    out
}

fn system_fonts() -> Vec<PathBuf> {
    match std::env::var_os("WINDIR") {
        Some(w) => vec![PathBuf::from(w).join("Fonts").join("malgun.ttf")],
        None => Vec::new(),
    }
}

/// 한글 글꼴을 egui에 등록하고, 사용한 파일 경로를 돌려준다.
pub fn install(ctx: &egui::Context, dirs: &[PathBuf]) -> Option<PathBuf> {
    let korean = dirs
        .iter()
        .flat_map(|d| fonts_in(d))
        .chain(system_fonts())
        .find_map(|p| {
            let data = std::fs::read(&p).ok()?;
            looks_like_font(&data).then_some((p, data))
        });
    let mut fonts = egui::FontDefinitions::default();
    let path = korean.map(|(path, data)| {
        fonts.font_data.insert("korean".to_owned(), std::sync::Arc::new(egui::FontData::from_owned(data)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("korean".to_owned());
        }
        path
    });
    add_icon_font(&mut fonts);
    ctx.set_fonts(fonts);
    path
}

/// Windows 11(Segoe Fluent Icons) 또는 10(Segoe MDL2 Assets)의 아이콘 글꼴을 따로 둔 모음에 넣는다.
fn add_icon_font(fonts: &mut egui::FontDefinitions) {
    let Some(windir) = std::env::var_os("WINDIR") else {
        return;
    };
    let dir = PathBuf::from(windir).join("Fonts");
    let Some(data) = ["SegoeIcons.ttf", "segmdl2.ttf"]
        .iter()
        .find_map(|name| std::fs::read(dir.join(name)).ok().filter(|d| looks_like_font(d)))
    else {
        return;
    };
    fonts.font_data.insert(crate::winicons::FAMILY.to_owned(), std::sync::Arc::new(egui::FontData::from_owned(data)));
    let mut list = vec![crate::winicons::FAMILY.to_owned()];
    list.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(egui::FontFamily::Name(crate::winicons::FAMILY.into()), list);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn has_hangul(ctx: &egui::Context) -> bool {
        let _ = ctx.run(Default::default(), |_| {});
        ctx.fonts(|f| {
            let id = egui::FontId::proportional(14.0);
            f.has_glyph(&id, '가') && f.has_glyph(&id, '힣')
        })
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("qh_font_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(windows)]
    #[test]
    fn falls_back_to_the_system_korean_font() {
        let ctx = egui::Context::default();
        let used = install(&ctx, &[]);
        assert!(used.is_some());
        assert!(has_hangul(&ctx));
    }

    #[cfg(windows)]
    #[test]
    fn a_font_in_the_fonts_folder_wins_and_broken_files_are_skipped() {
        let dir = temp_dir("user");
        fs::write(dir.join("a_broken.ttf"), "not a font").unwrap();
        let mine = dir.join("b_mine.ttf");
        fs::copy(r"C:\Windows\Fonts\malgunbd.ttf", &mine).unwrap();
        let ctx = egui::Context::default();

        assert_eq!(install(&ctx, &[dir]), Some(mine));
        assert!(has_hangul(&ctx));
    }
}
