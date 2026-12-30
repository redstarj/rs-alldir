//! 테마: 색상·메뉴 구성을 코드에 고정하지 않고 구조체 + 설정 파일(theme.txt)로 분리.
//! theme.txt 형식: `키 = RRGGBB` 한 줄씩, `#` 주석. 없는 키는 기본값 유지.
use gpui::{rgb, Rgba};

#[derive(Clone, PartialEq)]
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
    /// 상태 줄 완료 문구. 오류(danger)와 색·아이콘 모두 다르게 둔다.
    pub success: Rgba,
    /// 비활성 단추 글자. 테두리색과 따로 둬서 배경 위에서도 읽힌다.
    pub disabled: Rgba,
}

/// `RRGGBB`(앞의 #은 있어도 된다)를 색으로.
pub fn parse_hex(text: &str) -> Option<Rgba> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten().map(rgb)
}

/// Windows 앱 색상 설정이 밝은 쪽인지. 읽지 못하면 어두운 쪽으로 본다.
pub fn system_prefers_light() -> bool {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: 출력 자리는 u32 하나이고 크기를 함께 넘긴다.
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut value as *mut u32 as *mut _),
                Some(&mut size),
            )
        };
        result.is_ok() && value != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl Theme {
    /// 강조 색을 고른 값으로 바꾼다. 어두운 테마의 강조 글자는 조금 밝게 쓴다.
    pub fn with_accent(mut self, color: Rgba) -> Self {
        self.selected_bg = color;
        self.accent = if self.name == "dark" {
            // 어두운 바탕에서 강조 글자가 4.5:1 아래로 떨어지지 않게 충분히 밝힌다.
            Rgba { r: color.r + (1.0 - color.r) * 0.45, g: color.g + (1.0 - color.g) * 0.45, b: color.b + (1.0 - color.b) * 0.45, a: 1.0 }
        } else {
            color
        };
        self
    }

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
            accent: rgb(0xe07a82),
            selected_bg: rgb(0x962630),
            selected_text: rgb(0xffebeb),
            hover_bg: rgb(0x393a43),
            border: rgb(0x4b4e59),
            menu_bg: rgb(0x26272e),
            input_bg: rgb(0x121316),
            button_bg: rgb(0x2d2e35),
            folder: rgb(0xf0be5a),
            danger: rgb(0xff7878),
            success: rgb(0x7ee2a0),
            disabled: rgb(0x9a9daa),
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
            muted: rgb(0x646874),
            accent: rgb(0xc83c46),
            selected_bg: rgb(0xc83c46),
            selected_text: rgb(0xffffff),
            hover_bg: rgb(0xdddfe5),
            border: rgb(0xb9bec9),
            menu_bg: rgb(0xffffff),
            input_bg: rgb(0xffffff),
            button_bg: rgb(0xe7e9ed),
            folder: rgb(0xaa6e0a),
            danger: rgb(0xb41e28),
            success: rgb(0x146c2e),
            disabled: rgb(0x6f737e),
        }
    }

    /// 실행 파일 옆 theme.txt가 있으면 읽어 덮어씀. `preset = light|dark` 지원.
    pub fn load() -> Self {
        let mut theme = Theme::dark();
        let beside_exe = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("theme.txt")));
        let Some(path) = beside_exe else { return theme };
        let Ok(text) = std::fs::read_to_string(path) else {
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
                "success" => theme.success = color,
                "disabled" => theme.disabled = color,
                _ => {}
            }
        }
        theme
    }
}

/// 메뉴 구성도 데이터로 분리 — 나중에 설정 파일/테마에서 바꿀 수 있게.
/// 라벨이 빈 항목은 구분선이다.
pub struct MenuDef {
    pub title: &'static str,
    pub items: &'static [(&'static str, &'static str)], // (라벨, 액션 id)
}

pub const MENUS: &[MenuDef] = &[
    MenuDef {
        title: "파일",
        items: &[
            ("열기 (Enter)", "open"),
            ("새로 만들기", "submenu_new"),
            ("이름 변경", "submenu_rename"),
            ("삭제 (Delete)", "delete"),
            ("", ""),
            ("압축 파일", "submenu_archive"),
            ("", ""),
            ("속성", "properties"),
            ("연결 프로그램", "open_with"),
            ("탐색기에서 위치 열기", "reveal"),
            ("Windows 메뉴 더 보기", "shell_menu"),
            ("", ""),
            ("종료", "quit"),
        ],
    },
    MenuDef {
        title: "편집",
        items: &[
            ("되돌리기 (Ctrl+Z)", "undo"),
            ("다시 실행 (Ctrl+Y)", "redo"),
            ("작업 기록·대기열", "jobs_open"),
            ("", ""),
            ("복사 (Ctrl+C)", "copy"),
            ("잘라내기 (Ctrl+X)", "cut"),
            ("붙여넣기 (Ctrl+V)", "paste"),
            ("", ""),
            ("경로 복사", "copy_path"),
            ("반대 패널로", "submenu_other_panel"),
            ("", ""),
            ("선택", "submenu_select"),
        ],
    },
    MenuDef {
        title: "보기",
        items: &[
            ("새로 고침 (F5)", "refresh"),
            ("목록 필터…", "filter"),
            ("필터 풀기", "filter_clear"),
            ("", ""),
            ("미리보기", "submenu_preview"),
            ("숨김 파일 표시", "toggle_hidden"),
            ("파일 확장명 표시", "toggle_ext"),
            ("테마", "submenu_theme"),
            ("보기 방식", "submenu_view_mode"),
            ("하위 폴더 한 목록 보기", "flat_toggle"),
            ("정렬", "submenu_sort"),
            ("", ""),
            ("패널", "submenu_panels"),
            ("", ""),
            ("동기 탐색", "toggle_sync"),
            ("폴더 크기 표시", "toggle_folder_size"),
        ],
    },
    MenuDef {
        title: "이동",
        items: &[
            ("뒤로", "go_back"),
            ("앞으로", "go_forward"),
            ("위로", "go_up"),
            ("", ""),
            ("주소 입력", "path_input"),
            ("", ""),
            ("즐겨찾기", "submenu_go_fav"),
            ("최근 폴더", "submenu_go_recent"),
            ("즐겨찾기에 추가", "fav_add"),
        ],
    },
    MenuDef {
        title: "탭",
        items: &[
            ("새 탭", "new_tab"),
            ("탭 닫기", "close_tab"),
            ("닫은 탭 다시 열기", "reopen_tab"),
            ("", ""),
            ("다음 탭", "next_tab"),
            ("이전 탭", "prev_tab"),
        ],
    },
    MenuDef {
        title: "도구",
        items: &[
            ("검색", "submenu_search"),
            ("명령 팔레트 (Ctrl+K)", "command_palette"),
            ("담기 바구니에 담기 (Ctrl+B)", "basket_add"),
            ("담기 바구니 열기 (Ctrl+Shift+B)", "basket_open"),
    ("라벨·태그…", "tag_edit"),
            ("라벨·태그…", "tag_edit"),
            ("", ""),
            ("중복 파일 찾기", "find_duplicates"),
            ("그림 정리", "photo_cleanup"),
            ("디스크 사용량 지도", "space_map"),
            ("큰 파일 목록", "space_large"),
            ("폴더 비교 (반대 패널과)", "compare_folders"),
            ("목록 내보내기", "submenu_export"),
            ("", ""),
            ("터미널 열기", "terminal"),
            ("NTFS 빠른 색인 다시 만들기", "ntfs_index"),
            ("", ""),
            ("작업 기록·대기열", "jobs_open"),
            ("도구 창 열기", "tools"),
        ],
    },
    MenuDef {
        title: "설정",
        items: &[
            ("설정 열기", "settings"),
            ("", ""),
            ("색인 켜기/끄기", "toggle_index"),
            ("병렬처리 (고사양 PC 추천)", "toggle_parallel"),
            ("검사 캐시", "toggle_scan_cache"),
            ("테마", "submenu_theme"),
        ],
    },
    MenuDef {
        title: "도움말",
        items: &[
            ("사용설명서", "help_manual"),
            ("단축키 안내", "help"),
            ("업데이트 확인", "help_update"),
            ("변경 기록", "help_changelog"),
            ("", ""),
            ("버전 정보", "help_about"),
        ],
    },
];

/// 이동 메뉴의 즐겨찾기·최근 폴더 하위 메뉴 칸. 라벨은 그릴 때 실제 경로로 바꾸고,
/// 목록보다 많은 칸은 감춘다(`App::menu_hidden`). 비었으면 "…없음" 칸 하나만 보인다.
pub const GO_FAV_ITEMS: &[(&str, &str)] = &[
    ("", "go_fav:0"), ("", "go_fav:1"), ("", "go_fav:2"), ("", "go_fav:3"), ("", "go_fav:4"),
    ("", "go_fav:5"), ("", "go_fav:6"), ("", "go_fav:7"), ("", "go_fav:8"), ("", "go_fav:9"),
    ("", "go_fav:10"), ("", "go_fav:11"), ("", "go_fav:12"), ("", "go_fav:13"), ("", "go_fav:14"),
    ("아직 즐겨찾기가 없습니다", "go_fav_none"),
];
pub const GO_RECENT_ITEMS: &[(&str, &str)] = &[
    ("", "go_recent:0"), ("", "go_recent:1"), ("", "go_recent:2"), ("", "go_recent:3"), ("", "go_recent:4"),
    ("", "go_recent:5"), ("", "go_recent:6"), ("", "go_recent:7"), ("", "go_recent:8"), ("", "go_recent:9"),
    ("", "go_recent:10"), ("", "go_recent:11"), ("", "go_recent:12"), ("", "go_recent:13"), ("", "go_recent:14"),
    ("최근 폴더가 없습니다", "go_recent_none"),
];

/// 압축 하위 메뉴 항목 (파일 메뉴와 우클릭 메뉴가 함께 쓴다).
pub const ARCHIVE_ITEMS: &[(&str, &str)] = &[
    ("Zip 파일로 압축", "zip_create"),
    ("7z 파일로 압축", "archive_create_7z"),
    ("TAR 파일로 압축", "archive_create_tar"),
    ("추가 옵션…", "zip_create_named"),
    ("", ""),
    ("여기에 압축 풀기", "zip_extract"),
    ("이름 폴더에 압축 풀기", "zip_extract_folder"),
    ("폴더를 골라 압축 풀기…", "zip_extract_pick"),
    ("선택한 파일을 기존 zip에 넣기…", "zip_add"),
];

/// 메뉴 하위 메뉴. id가 `submenu_`로 시작하는 항목을 가리키면 옆에 열린다.
pub fn submenu(id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match id {
        "submenu_archive" => Some(ARCHIVE_ITEMS),
        "submenu_new" => Some(&[
            ("새 폴더 (Ctrl+N)", "new_folder"),
            ("새 텍스트 파일", "new_text"),
        ]),
        "submenu_select" => Some(&[
            ("모두 선택 (Ctrl+A)", "select_all"),
            ("선택 반전", "invert_selection"),
            ("패턴으로 고르기…", "select_pattern"),
            ("선택 해제", "select_none"),
        ]),
        "submenu_go_fav" => Some(GO_FAV_ITEMS),
        "submenu_go_recent" => Some(GO_RECENT_ITEMS),
        "submenu_export" => Some(&[
            ("목록 내보내기 CSV", "export_csv"),
            ("목록 내보내기 TXT", "export_txt"),
            ("목록 내보내기 HTML", "export_html"),
        ]),
        "submenu_rename" => Some(&[
            ("이름 변경 (F2)", "rename"),
            ("일괄 이름 변경 (Ctrl+F2)", "batch_rename"),
        ]),
        "submenu_search" => Some(&[
            ("이 폴더에서 찾기 (Ctrl+F)", "find_here"),
            ("전체 검색 창 (Ctrl+Shift+F)", "search_window"),
            ("검색 창 크게 열기", "search_big"),
        ]),
        "submenu_other_panel" => Some(&[
            ("반대 패널로 복사 (Ctrl+F5)", "copy_other"),
            ("반대 패널로 이동 (Ctrl+F6)", "move_other"),
        ]),
        "submenu_preview" => Some(&[
            ("미리보기 켜기/끄기 (Ctrl+P)", "toggle_preview"),
            ("미리보기 위치 바꾸기", "preview_side"),
            ("비교 미리보기", "compare_preview"),
        ]),
        "submenu_view_mode" => Some(&[
            ("큰 아이콘", "view_grid_l"),
            ("보통 아이콘", "view_grid"),
            ("작은 아이콘", "view_grid_s"),
            ("자세히", "view_list"),
            ("간단히", "view_simple"),
        ]),
        "submenu_sort" => Some(&[
            ("정렬: 이름", "sort_name"),
            ("정렬: 크기", "sort_size"),
            ("정렬: 수정일", "sort_date"),
            ("정렬: 종류", "sort_ext"),
            ("정렬: 만든 날짜", "sort_created"),
            ("정렬: 링크 대상", "sort_link"),
            ("정렬: 파일 속성", "sort_attrs"),
            ("정렬: 태그", "sort_tags"),
        ]),
        "submenu_panels" => Some(&[
            ("패널 수 1", "panels_1"),
            ("패널 수 2", "panels_2"),
            ("패널 수 3", "panels_3"),
            ("패널 수 4", "panels_4"),
            ("", ""),
            ("패널 전환 (Tab)", "switch_panel"),
        ]),
        "submenu_theme" => Some(&[
            ("테마: 어둡게", "theme_dark"),
            ("테마: 밝게", "theme_light"),
        ]),
        _ => None,
    }
}

/// 바로 가기 메뉴의 기본 항목과 순서. 묶음이 바뀌는 곳마다 구분선이 들어간다.
/// 실제 화면에서는 [`context_parent`]가 가리키는 묶음이 하위 메뉴로 접힌다.
pub const CONTEXT_ITEMS: &[(&str, &str)] = &[
    ("열기 (Enter)", "open"),
    ("편집 (F4)", "edit"),
    ("복사 (Ctrl+C)", "copy"),
    ("잘라내기 (Ctrl+X)", "cut"),
    ("붙여넣기 (Ctrl+V)", "paste"),
    ("반대 패널로 복사 (Ctrl+F5)", "copy_other"),
    ("반대 패널로 이동 (Ctrl+F6)", "move_other"),
    ("Zip 파일로 압축", "zip_create"),
    ("7z 파일로 압축", "archive_create_7z"),
    ("TAR 파일로 압축", "archive_create_tar"),
    ("추가 옵션…", "zip_create_named"),
    ("여기에 압축 풀기", "zip_extract"),
    ("이름 폴더에 압축 풀기", "zip_extract_folder"),
    ("폴더를 골라 압축 풀기…", "zip_extract_pick"),
    ("선택한 파일을 기존 zip에 넣기…", "zip_add"),
    ("담기 바구니에 담기 (Ctrl+B)", "basket_add"),
    ("담기 바구니 열기 (Ctrl+Shift+B)", "basket_open"),
    ("즐겨찾기에 추가", "fav_add"),
    ("탐색기에서 위치 열기", "reveal"),
    ("경로 복사", "copy_path"),
    ("새 폴더 (Ctrl+N)", "new_folder"),
    ("이름 변경 (F2)", "rename"),
    ("일괄 이름 변경", "batch_rename"),
    ("되돌리기", "undo"),
    ("삭제 (Delete)", "delete"),
    ("터미널 열기", "terminal"),
    ("연결 프로그램", "open_with"),
    ("속성", "properties"),
    ("Windows 메뉴 더 보기", "shell_menu"),
];

/// 추천 간소 구성: 자주 쓰는 것만, 자체 기능과 Windows 기능을 함께. "-"는 구분선.
pub const SIMPLE_LAYOUT: &[&str] = &[
    "open", "edit", "-", "copy", "cut", "paste", "-", "rename", "delete", "-", "zip_create", "archive_create_7z", "archive_create_tar", "zip_create_named", "zip_extract", "-", "copy_path", "fav_add", "-",
    "shell_verb_link", "shell_verb_print", "shell_verb_runas", "terminal", "properties", "shell_menu",
];

/// 커스텀 메뉴에서만 넣을 수 있는 항목: Windows 셸 기능과 자주 쓰는 명령.
pub const EXTRA_ITEMS: &[(&str, &str)] = &[
    ("바로 가기 만들기", "shell_verb_link"),
    ("인쇄", "shell_verb_print"),
    ("관리자 권한으로 실행", "shell_verb_runas"),
    ("빠른 실행에 고정", "shell_verb_pintohome"),
    ("시작 화면에 고정", "shell_verb_pintostartscreen"),
    ("탑재 (ISO·디스크 이미지)", "shell_verb_mount"),
    ("새 텍스트 파일", "new_text"),
    ("새로 고침", "refresh"),
    ("모두 선택 (Ctrl+A)", "select_all"),
    ("라벨·태그…", "tag_edit"),
    ("하위 폴더 한 목록 보기", "flat_toggle"),
];

/// 우클릭 메뉴에서 하위 메뉴로 접히는 묶음: (부모 라벨, 부모 id).
/// 자주 쓰는 열기·복사·삭제·속성은 접지 않고 맨 위에 그대로 둔다.
pub fn context_parent(id: &str) -> Option<(&'static str, &'static str)> {
    match id {
        "copy_other" | "move_other" => Some(("반대 패널로", "ctx_other_panel")),
        "zip_create" | "archive_create_7z" | "archive_create_tar" | "zip_create_named" | "zip_extract" | "zip_extract_folder" | "zip_extract_pick" | "zip_add" => {
            Some(("압축", "ctx_archive"))
        }
        "fav_add" | "reveal" | "copy_path" => Some(("위치·즐겨찾기", "ctx_location")),
        // 새 폴더는 아래의 "새로 만들기" 하위 메뉴에 들어 있다. 이름 변경은 자주 써서 접지 않는다.
        "new_folder" => Some(("새로 만들기", "ctx_new")),
        "shell_verb_link" | "shell_verb_print" | "shell_verb_runas" | "shell_verb_pintohome" | "shell_verb_pintostartscreen" | "shell_verb_mount" => {
            Some(("Windows 기능", "ctx_windows"))
        }
        _ => None,
    }
}

/// 우클릭 하위 메뉴의 항목. 상황에 맞지 않는 항목은 화면 쪽에서 거른다.
/// 빈 곳 메뉴의 새로 만들기(ctx_new)는 양식 목록이 PC마다 달라 화면 쪽에서 만든다.
pub fn context_submenu(id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match id {
        "ctx_archive" => Some(ARCHIVE_ITEMS),
        "ctx_other_panel" => Some(&[
            ("반대 패널로 복사 (Ctrl+F5)", "copy_other"),
            ("반대 패널로 이동 (Ctrl+F6)", "move_other"),
        ]),
        "ctx_location" => Some(&[
            ("즐겨찾기에 추가", "fav_add"),
            ("탐색기에서 위치 열기", "reveal"),
            ("경로 복사", "copy_path"),
        ]),
        "ctx_windows" => Some(&[
            ("바로 가기 만들기", "shell_verb_link"),
            ("인쇄", "shell_verb_print"),
            ("관리자 권한으로 실행", "shell_verb_runas"),
            ("빠른 실행에 고정", "shell_verb_pintohome"),
            ("시작 화면에 고정", "shell_verb_pintostartscreen"),
            ("탑재 (ISO·디스크 이미지)", "shell_verb_mount"),
        ]),
        "ctx_sort" => Some(&[
            ("정렬: 이름", "sort_name"),
            ("정렬: 크기", "sort_size"),
            ("정렬: 수정일", "sort_date"),
            ("정렬: 종류", "sort_ext"),
            ("정렬: 만든 날짜", "sort_created"),
            ("정렬: 링크 대상", "sort_link"),
            ("정렬: 파일 속성", "sort_attrs"),
            ("정렬: 태그", "sort_tags"),
        ]),
        "ctx_tools" => Some(&[
            ("목록 내보내기 CSV", "export_csv"),
            ("중복 파일 찾기", "find_duplicates"),
            ("그림 정리", "photo_cleanup"),
            ("디스크 사용량 지도", "space_map"),
            ("큰 파일 목록", "space_large"),
            ("폴더 비교 (반대 패널과)", "compare_folders"),
            ("라벨·태그…", "tag_edit"),
            ("하위 폴더 한 목록 보기", "flat_toggle"),
            ("도구 열기", "tools"),
        ]),
        _ => None,
    }
}

/// 바로 가기 메뉴 항목이 속한 묶음. 이웃한 두 항목의 묶음이 다르면 사이에 구분선을 긋는다.
pub fn context_group(id: &str) -> u8 {
    match id {
        "open" | "edit" => 0,
        "copy" | "cut" | "paste" | "copy_other" | "move_other" => 1,
        "zip_create" | "archive_create_7z" | "archive_create_tar" | "zip_create_named" | "zip_extract" | "zip_extract_folder" | "zip_extract_pick" | "zip_add" => 2,
        "fav_add" | "reveal" | "copy_path" => 3,
        "new_folder" | "rename" | "batch_rename" | "undo" | "delete" => 4,
        _ => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Rgba) -> f32 {
        let f = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn contrast_meets_readability_floor() {
        for theme in [Theme::dark(), Theme::light()] {
            for bg in [theme.bg, theme.panel_bg, theme.header_bg, theme.menu_bg] {
                assert!(contrast(theme.text, bg) >= 4.5, "{} text", theme.name);
                assert!(contrast(theme.muted, bg) >= 4.5, "{} muted", theme.name);
                assert!(contrast(theme.accent, bg) >= 4.5, "{} accent", theme.name);
                assert!(contrast(theme.disabled, bg) >= 3.0, "{} disabled", theme.name);
                assert!(contrast(theme.danger, bg) >= 4.5, "{} danger", theme.name);
                assert!(contrast(theme.success, bg) >= 4.5, "{} success", theme.name);
            }
            assert!(contrast(theme.selected_text, theme.selected_bg) >= 4.5, "{} selected", theme.name);
        }
    }
}
