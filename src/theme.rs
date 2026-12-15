//! 테마: 색상·메뉴 구성을 코드에 고정하지 않고 구조체 + 설정 파일(theme.txt)로 분리.
//! theme.txt 형식: `키 = RRGGBB` 한 줄씩, `#` 주석. 없는 키는 기본값 유지.
use gpui::{rgb, Rgba};

#[derive(Clone)]
pub struct Theme {
    pub name: String,
    pub bg: Rgba,
    pub panel_bg: Rgba,
    pub header_bg: Rgba,
    pub header_active_bg: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub selected_bg: Rgba,
    /// 붉은 선택 바탕 위의 글자.
    pub selected_text: Rgba,
    pub hover_bg: Rgba,
    pub border: Rgba,
    pub menu_bg: Rgba,
    pub input_bg: Rgba,
    pub button_bg: Rgba,
    pub folder: Rgba,
    pub danger: Rgba,
}

impl Theme {
    // 색은 egui판(0.17)의 `apply_style`과 같은 값이다.
    pub fn dark() -> Self {
        Theme {
            name: "dark".into(),
            bg: rgb(0x18191d),
            panel_bg: rgb(0x18191d),
            header_bg: rgb(0x1f2025),
            header_active_bg: rgb(0x2d2e35),
            text: rgb(0xd6d8de),
            muted: rgb(0x8b8e98),
            accent: rgb(0xbe4650),
            selected_bg: rgb(0x962630),
            selected_text: rgb(0xffebeb),
            hover_bg: rgb(0x393a43),
            border: rgb(0x3a3c44),
            menu_bg: rgb(0x1f2025),
            input_bg: rgb(0x121316),
            button_bg: rgb(0x2d2e35),
            folder: rgb(0xf0be5a),
            danger: rgb(0xff7878),
        }
    }

    pub fn light() -> Self {
        Theme {
            name: "light".into(),
            bg: rgb(0xf3f4f6),
            panel_bg: rgb(0xf3f4f6),
            header_bg: rgb(0xf3f4f6),
            header_active_bg: rgb(0xe7e9ed),
            text: rgb(0x26282e),
            muted: rgb(0x767983),
            accent: rgb(0xc83c46),
            selected_bg: rgb(0xc83c46),
            selected_text: rgb(0xffffff),
            hover_bg: rgb(0xdddfe5),
            border: rgb(0xd3d6dc),
            menu_bg: rgb(0xfbfbfc),
            input_bg: rgb(0xffffff),
            button_bg: rgb(0xe7e9ed),
            folder: rgb(0xaa6e0a),
            danger: rgb(0xb41e28),
        }
    }

    /// 실행 파일 옆 theme.txt가 있으면 읽어 덮어씀. `preset = light|dark` 지원.
    pub fn load() -> Self {
        let mut theme = Theme::dark();
        let Ok(text) = std::fs::read_to_string("theme.txt") else {
            return theme;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            if key == "preset" {
                theme = if value == "light" { Theme::light() } else { Theme::dark() };
                continue;
            }
            let Ok(hex) = u32::from_str_radix(value.trim_start_matches('#'), 16) else {
                continue;
            };
            let color = rgb(hex);
            match key {
                "bg" => theme.bg = color,
                "panel_bg" => theme.panel_bg = color,
                "header_bg" => theme.header_bg = color,
                "header_active_bg" => theme.header_active_bg = color,
                "text" => theme.text = color,
                "muted" => theme.muted = color,
                "accent" => theme.accent = color,
                "selected_bg" => theme.selected_bg = color,
                "selected_text" => theme.selected_text = color,
                "button_bg" => theme.button_bg = color,
                "folder" => theme.folder = color,
                "hover_bg" => theme.hover_bg = color,
                "border" => theme.border = color,
                "menu_bg" => theme.menu_bg = color,
                "input_bg" => theme.input_bg = color,
                "danger" => theme.danger = color,
                _ => {}
            }
        }
        theme
    }
}

/// 메뉴 구성도 데이터로 분리 — 나중에 설정 파일/테마에서 바꿀 수 있게.
pub struct MenuDef {
    pub title: &'static str,
    pub items: &'static [(&'static str, &'static str)], // (라벨, 액션 id)
}

pub const MENUS: &[MenuDef] = &[
    MenuDef {
        title: "파일",
        items: &[
            ("열기 (Enter)", "open"),
            ("새 폴더 (Ctrl+N)", "new_folder"),
            ("새 탭 (Ctrl+T)", "new_tab"),
            ("탭 닫기 (Ctrl+W)", "close_tab"),
            ("이름 변경 (F2)", "rename"),
            ("일괄 이름 변경 (Ctrl+F2)", "batch_rename"),
            ("되돌리기 (Ctrl+Z)", "undo"),
            ("zip으로 압축", "zip_create"),
            ("여기에 압축 풀기", "zip_extract"),
            ("이름 폴더에 압축 풀기", "zip_extract_folder"),
            ("폴더를 골라 압축 풀기…", "zip_extract_pick"),
            ("zip에 파일 넣기…", "zip_add"),
            ("즐겨찾기에 추가", "fav_add"),
            ("탐색기에서 위치 열기", "reveal"),
            ("삭제 (Delete)", "delete"),
            ("종료", "quit"),
        ],
    },
    MenuDef {
        title: "편집",
        items: &[
            ("복사 (Ctrl+C)", "copy"),
            ("잘라내기 (Ctrl+X)", "cut"),
            ("붙여넣기 (Ctrl+V)", "paste"),
            ("모두 선택 (Ctrl+A)", "select_all"),
            ("반대 패널로 복사 (F5)", "copy_other"),
            ("반대 패널로 이동 (F6)", "move_other"),
            ("경로 복사", "copy_path"),
            ("Windows 메뉴", "shell_menu"),
            ("속성", "properties"),
            ("연결 프로그램", "open_with"),
            ("탐색기로 끌어내기", "drag_out"),
        ],
    },
    MenuDef {
        title: "보기",
        items: &[
            ("새로 고침 (Ctrl+R)", "refresh"),
            ("미리보기 켜기/끄기 (Ctrl+P)", "toggle_preview"),
            ("미리보기 위치 바꾸기", "preview_side"),
            ("비교 미리보기", "compare_preview"),
            ("숨김 파일 표시", "toggle_hidden"),
            ("패널 수 1", "panels_1"),
            ("패널 수 2", "panels_2"),
            ("패널 수 3", "panels_3"),
            ("패널 수 4", "panels_4"),
            ("정렬: 이름", "sort_name"),
            ("정렬: 크기", "sort_size"),
            ("정렬: 수정일", "sort_date"),
            ("정렬: 종류", "sort_ext"),
            ("보기: 목록/격자", "toggle_view"),
            ("패널 전환 (Tab)", "switch_panel"),
        ],
    },
    MenuDef {
        title: "설정",
        items: &[
            ("설정 열기", "settings"),
            ("테마: 어둡게", "theme_dark"),
            ("테마: 밝게", "theme_light"),
            ("NTFS 빠른 색인 다시 만들기", "ntfs_index"),
        ],
    },
    MenuDef {
        title: "도움말",
        items: &[("단축키 안내", "help"), ("정보", "about")],
    },
];

pub const CONTEXT_ITEMS: &[(&str, &str)] = &[
    ("열기 (Enter)", "open"),
    ("편집 (F4)", "edit"),
    ("복사 (Ctrl+C)", "copy"),
    ("잘라내기 (Ctrl+X)", "cut"),
    ("붙여넣기 (Ctrl+V)", "paste"),
    ("반대 패널로 복사 (F5)", "copy_other"),
    ("반대 패널로 이동 (F6)", "move_other"),
    ("zip으로 압축", "zip_create"),
    ("여기에 압축 풀기", "zip_extract"),
    ("이름 폴더에 압축 풀기", "zip_extract_folder"),
    ("폴더를 골라 압축 풀기…", "zip_extract_pick"),
    ("zip에 파일 넣기…", "zip_add"),
    ("즐겨찾기에 추가", "fav_add"),
    ("탐색기에서 위치 열기", "reveal"),
    ("경로 복사", "copy_path"),
    ("이름 변경 (F2)", "rename"),
    ("새 폴더 (Ctrl+N)", "new_folder"),
    ("삭제 (Delete)", "delete"),
    ("일괄 이름 변경", "batch_rename"),
    ("되돌리기", "undo"),
    ("Windows 메뉴", "shell_menu"),
    ("속성", "properties"),
    ("연결 프로그램", "open_with"),
    ("탐색기로 끌어내기", "drag_out"),
];
