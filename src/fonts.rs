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

/// 글꼴 파일을 egui에 넘길 데이터로 만든다. 읽어 들이지 않고 파일을 주소 공간에 연결해서,
/// 실제로 쓰는 부분만 메모리에 올라오고 Windows의 다른 프로그램과도 나눠 쓴다.
/// egui는 소유한 데이터를 해석할 때 한 벌 더 복사하므로 빌려 준다.
fn font_data(path: &Path) -> Option<egui::FontData> {
    let data = map_file(path)?;
    looks_like_font(data).then(|| egui::FontData::from_static(data))
}

/// 파일을 읽기 전용으로 연결한다. 글꼴은 끝까지 쓰므로 연결을 풀지 않는다.
#[cfg(windows)]
fn map_file(path: &Path) -> Option<&'static [u8]> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileMappingW(file: isize, security: *const u8, protect: u32, size_high: u32, size_low: u32, name: *const u16) -> isize;
        fn MapViewOfFile(mapping: isize, access: u32, offset_high: u32, offset_low: u32, bytes: usize) -> *const u8;
        fn CloseHandle(handle: isize) -> i32;
    }
    const PAGE_READONLY: u32 = 2;
    const FILE_MAP_READ: u32 = 4;
    const FILE_SHARE_READ: u32 = 1;

    // 읽기만 함께 허용한다: 연결해 둔 동안 내용이 바뀌면 안 된다.
    let file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
    if len == 0 {
        return None;
    }
    // SAFETY: 열린 파일을 그 크기만큼 읽기 전용으로 연결한다. 연결을 풀지 않으므로 'static이고,
    // 연결이 남아 있는 동안 Windows는 파일을 줄이거나 지우지 못하게 한다.
    unsafe {
        let mapping = CreateFileMappingW(file.as_raw_handle() as isize, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
        if mapping == 0 {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(mapping);
        (!view.is_null()).then(|| std::slice::from_raw_parts(view, len))
    }
}

#[cfg(not(windows))]
fn map_file(path: &Path) -> Option<&'static [u8]> {
    let data = std::fs::read(path).ok()?;
    Some(Box::leak(data.into_boxed_slice()))
}

/// 실행 파일 옆의 글꼴 폴더.
pub fn app_dirs() -> Vec<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("fonts"))).into_iter().collect()
}

/// 맑은 고딕에 없는 가나·간체자를 위한 Windows 글꼴. 일본어·중국어를 쓸 때는 한글 글꼴 앞에,
/// 그 밖에는 뒤에 둔다 (설정의 언어 이름과 파일 이름이 네모로 나오지 않게).
/// 파일은 연결만 하므로 쓰지 않는 글자는 메모리에 올라오지 않는다.
fn add_language_fonts(fonts: &mut egui::FontDefinitions, language: &str) {
    let Some(windows) = std::env::var_os("WINDIR") else { return };
    let dir = PathBuf::from(windows).join("Fonts");
    let preferred = language.get(..2);
    // 뒤의 값은 영문·숫자와 줄이 맞도록 내리는 정도 (글자 크기에 대한 비율). 메이리오는 위로 뜬다.
    for (code, names, lower) in [("ja", ["meiryo.ttc", "YuGothM.ttc"], 0.16), ("zh", ["msyh.ttc", "simsun.ttc"], 0.0)] {
        let Some(mut data) = names.iter().find_map(|name| font_data(&dir.join(name))) else { continue };
        data.tweak.y_offset_factor = lower;
        fonts.font_data.insert(code.to_owned(), std::sync::Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let list = fonts.families.entry(family).or_default();
            let at = if preferred == Some(code) { list.iter().position(|n| n == "korean").unwrap_or(list.len()) } else { list.len() };
            list.insert(at, code.to_owned());
        }
    }
}

/// 한글 글꼴을 egui에 등록하고, 사용한 파일 경로를 돌려준다.
pub fn install(ctx: &egui::Context, dirs: &[PathBuf], language: &str) -> Option<PathBuf> {
    let korean = dirs
        .iter()
        .flat_map(|d| fonts_in(d))
        .chain(system_fonts())
        .find_map(|p| font_data(&p).map(|data| (p, data)));
    let mut fonts = egui::FontDefinitions::default();
    let path = korean.map(|(path, data)| {
        fonts.font_data.insert("korean".to_owned(), std::sync::Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("korean".to_owned());
        }
        path
    });
    add_language_fonts(&mut fonts, language);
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
    let Some(data) = ["SegoeIcons.ttf", "segmdl2.ttf"].iter().find_map(|name| font_data(&dir.join(name))) else {
        return;
    };
    fonts.font_data.insert(crate::winicons::FAMILY.to_owned(), std::sync::Arc::new(data));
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
        let used = install(&ctx, &[], "");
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

        assert_eq!(install(&ctx, &[dir], ""), Some(mine));
        assert!(has_hangul(&ctx));
    }

    #[test]
    fn a_font_file_is_borrowed_from_the_file_not_copied_into_memory() {
        let dir = std::env::temp_dir().join(format!("rsalldir_fontmap_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.ttf");
        fs::write(&file, [0, 1, 0, 0, 9]).unwrap();
        let data = font_data(&file).unwrap();
        assert!(matches!(data.font, std::borrow::Cow::Borrowed([0, 1, 0, 0, 9])));
        // 연결한 파일은 쓰는 동안 바꿔 쓸 수 없다 (읽어 둔 복사본이 아니라는 뜻).
        #[cfg(windows)]
        assert!(fs::write(&file, [1]).is_err());
    }

    #[test]
    fn a_missing_empty_or_broken_font_file_is_skipped() {
        let dir = std::env::temp_dir().join(format!("rsalldir_fontbad_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("empty.ttf"), []).unwrap();
        fs::write(dir.join("text.ttf"), "not a font").unwrap();
        for name in ["none.ttf", "empty.ttf", "text.ttf"] {
            assert!(font_data(&dir.join(name)).is_none(), "{name}");
        }
    }
}
