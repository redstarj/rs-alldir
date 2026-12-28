//! 화면 언어: 한국어 / English / 日本語 / 简体中文.
//!
//! 0.17은 영어 문구를 열쇠로 언어 파일(`assets/lang/ja.txt`·`zh.txt`)을 읽었지만,
//! GPUI판은 키(`menu.open` 꼴) → 네 언어 문자열 표를 코드에 직접 둔다.
//! 일본어·중국어 문구는 0.17 언어 파일에 있는 것을 그대로 가져왔고, 없는 것만 새로 옮겼다.
//!
//! 쓰는 법:
//! ```ignore
//! lang::set_current(Lang::parse(&settings.language));
//! label(lang::t("menu.open"));
//! label(tf!("{}개", count));
//! ```
//! 표에 없는 키는 키 자체를 돌려준다(화면에서 바로 눈에 띄게).

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{Mutex, OnceLock, RwLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Ko,
    En,
    Ja,
    Zh,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::Ko, Lang::En, Lang::Ja, Lang::Zh];

    /// 설정에 저장하는 코드. 모르는 값은 한국어.
    pub fn parse(code: &str) -> Lang {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "english" => Lang::En,
            "ja" | "ja-jp" | "japanese" => Lang::Ja,
            "zh" | "zh-cn" | "zh-hans" | "chinese" => Lang::Zh,
            _ => Lang::Ko,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ko => "ko",
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Zh => "zh",
        }
    }

    /// 설정 화면에 보여 줄 그 언어의 이름.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Ko => "한국어",
            Lang::En => "English",
            Lang::Ja => "日本語",
            Lang::Zh => "简体中文",
        }
    }

    /// Windows 표시 언어를 따른다. 그 밖의 OS에서는 한국어.
    pub fn system() -> Lang {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: 인자 없이 언어 식별자만 돌려주는 함수다.
            let id = unsafe { GetUserDefaultUILanguage() };
            return match (id & 0x3ff, id) {
                (0x12, _) => Lang::Ko,
                (0x11, _) => Lang::Ja,
                // 간체를 쓰는 중국어(중국·싱가포르)만. 번체 지역은 영어(0.17과 같음).
                (_, 0x0804 | 0x1004) => Lang::Zh,
                _ => Lang::En,
            };
        }
        #[cfg(not(windows))]
        Lang::Ko
    }

    fn column(self) -> usize {
        match self {
            Lang::Ko => 1,
            Lang::En => 2,
            Lang::Ja => 3,
            Lang::Zh => 4,
        }
    }

    /// 키에 해당하는 문구. 그 언어 칸이 비어 있으면 영어, 키 자체가 없으면 키를 돌려준다.
    pub fn t(self, key: &str) -> &'static str {
        let Some(row) = TABLE.iter().find(|row| row.0 == key) else {
            return leak_key(key);
        };
        let text = [row.1, row.2, row.3, row.4][self.column() - 1];
        if text.is_empty() {
            row.2
        } else {
            text
        }
    }

    /// 문구 안의 `{}`를 순서대로 채운다. `{{`·`}}`는 중괄호 하나가 된다.
    /// 화면 쪽은 `tf!` 매크로를 쓰므로 이것은 시험에서만 쓴다.
    #[cfg(test)]
    pub fn tf(self, key: &str, args: &[&dyn Display]) -> String {
        fill(self.t(key), args)
    }
}

#[cfg(test)]
fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..at + 1];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
        } else if brace == "{" && rest.starts_with('}') {
            rest = &rest[1..];
            if let Some(value) = args.next() {
                out.push_str(&value.to_string());
            }
        } else {
            out.push_str(brace);
        }
    }
    out.push_str(rest);
    out
}

/// 표에 없는 키를 `&'static str`로 돌려주기 위해 한 번만 새겨 둔다(키 종류만큼만).
fn leak_key(key: &str) -> &'static str {
    static LEAKED: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    let mut leaked = LEAKED.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = leaked.iter().find(|k| **k == key) {
        return found;
    }
    let owned: &'static str = Box::leak(key.to_string().into_boxed_str());
    leaked.push(owned);
    owned
}

static CURRENT: RwLock<Lang> = RwLock::new(Lang::Ko);

pub fn current() -> Lang {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

pub fn set_current(lang: Lang) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = lang;
}

fn rows() -> &'static HashMap<&'static str, (&'static str, &'static str, &'static str)> {
    static ROWS: OnceLock<HashMap<&str, (&str, &str, &str)>> = OnceLock::new();
    ROWS.get_or_init(|| crate::strings::TABLE.iter().map(|&(ko, en, ja, zh)| (ko, (en, ja, zh))).collect())
}

/// 한국어 문구를 지금 언어로. 표([`crate::strings`])에 없으면 그대로 돌려준다.
pub fn tx(ko: &'static str) -> &'static str {
    let lang = current();
    if lang == Lang::Ko {
        return ko;
    }
    rows().get(ko).map_or(ko, |&(en, ja, zh)| match lang {
        Lang::En => en,
        Lang::Ja => ja,
        _ => zh,
    })
}

/// [`tx`]의 소유 문자열 판. 사용자가 지은 그룹 이름처럼 수명이 정해지지 않은 글에 쓴다.
/// 표에 없으면 그대로 돌려준다.
pub fn tx_owned(ko: &str) -> String {
    let lang = current();
    if lang == Lang::Ko {
        return ko.to_string();
    }
    rows()
        .get(ko)
        .map(|&(en, ja, zh)| match lang {
            Lang::En => en,
            Lang::Ja => ja,
            _ => zh,
        })
        .unwrap_or(ko)
        .to_string()
}

/// `{}`는 순서대로, `{이름}`은 이름으로 채운다.
pub fn fill_named(template: &str, args: &[&dyn Display], named: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..at + 1];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        let (Some(end), "{") = (rest.find('}'), brace) else {
            out.push_str(brace);
            continue;
        };
        let (key, spec) = rest[..end].split_once(':').unwrap_or((&rest[..end], ""));
        let value = if key.is_empty() { args.next().copied() } else { named.iter().find(|n| n.0 == key).map(|n| n.1) };
        match (value, spec.strip_prefix('.').and_then(|p| p.parse::<usize>().ok())) {
            (Some(v), Some(precision)) => out.push_str(&format!("{v:.precision$}")),
            (Some(v), None) => out.push_str(&v.to_string()),
            (None, _) => {}
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[macro_export]
#[doc(hidden)]
macro_rules! tf_value {
    ($name:ident) => {
        $name
    };
    ($name:ident = $value:expr) => {
        $value
    };
}

/// 번역하는 `format!`. 글 안에 이름으로 넣는 값은 `;` 뒤에 적는다:
/// `tf!("{}개 {verb}", n; verb)`.
macro_rules! tf {
    ($ko:literal $(, $arg:expr)* $(; $($name:ident $(= $value:expr)?),+)? $(,)?) => {
        $crate::lang::fill_named(
            $crate::lang::tx($ko),
            &[$(&$arg as &dyn ::std::fmt::Display),*],
            &[$($((stringify!($name), &$crate::tf_value!($name $(= $value)?) as &dyn ::std::fmt::Display)),+)?],
        )
    };
}

/// 지금 언어로 문구를 가져온다.
pub fn t(key: &str) -> &'static str {
    current().t(key)
}

/// 표에 있는 모든 키(시험에서 빠진 번역·중복 키 찾기용).
#[cfg(test)]
pub fn keys() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|row| row.0)
}

/// (키, 한국어, English, 日本語, 简体中文)
type Row = (&'static str, &'static str, &'static str, &'static str, &'static str);

const TABLE: &[Row] = &[
    // 메뉴
    ("menu.file", "파일", "File", "ファイル", "文件"),
    ("menu.edit", "편집", "Edit", "編集", "编辑"),
    ("menu.view", "보기", "View", "表示", "查看"),
    ("menu.help", "도움말", "Help", "ヘルプ", "帮助"),
    ("menu.go", "이동", "Go", "移動", "转到"),
    ("menu.tabs", "탭", "Tabs", "タブ", "标签页"),
    ("menu.tools", "도구", "Tools", "ツール", "工具"),
    ("menu.open", "열기", "Open", "開く", "打开"),
    ("menu.open_location", "파일 위치 열기", "Open file location", "ファイルの場所を開く", "打开文件位置"),
    ("menu.copy", "복사", "Copy", "コピー", "复制"),
    ("menu.cut", "잘라내기", "Cut", "切り取り", "剪切"),
    ("menu.paste", "붙여넣기", "Paste", "貼り付け", "粘贴"),
    ("menu.rename", "이름 변경", "Rename", "名前の変更", "重命名"),
    ("menu.batch_rename", "일괄 이름 변경", "Batch rename", "一括名前変更", "批量重命名"),
    ("menu.delete", "삭제", "Delete", "削除", "删除"),
    ("menu.delete_trash", "휴지통으로 이동", "Move to Recycle Bin", "ごみ箱に移動", "移到回收站"),
    ("menu.delete_permanent", "영구 삭제", "Delete permanently", "完全に削除", "永久删除"),
    ("menu.new_folder", "새 폴더", "New folder", "新しいフォルダー", "新建文件夹"),
    ("menu.refresh", "새로 고침", "Refresh", "更新", "刷新"),
    ("menu.select_all", "모두 선택", "Select all", "すべて選択", "全选"),
    ("menu.undo", "되돌리기", "Undo", "元に戻す", "撤销"),
    ("menu.properties", "속성", "Properties", "プロパティ", "属性"),
    ("menu.copy_path", "경로 복사", "Copy path", "パスをコピー", "复制路径"),
    ("menu.add_favorite", "즐겨찾기 추가", "Add to favorites", "お気に入りに追加", "添加到收藏夹"),
    ("menu.compress", "압축", "Compress", "圧縮", "压缩"),
    ("menu.extract", "압축 풀기", "Extract", "展開", "解压"),
    ("menu.extract_here", "여기에 압축 풀기", "Extract here", "ここに展開", "解压到此处"),
    ("menu.extract_other", "반대 패널로 압축 풀기", "Extract to other panel", "相手側パネルに展開", "解压到另一个面板"),
    ("menu.copy_other", "반대 패널로 복사", "Copy to other panel", "相手側パネルにコピー", "复制到另一个面板"),
    ("menu.move_other", "반대 패널로 이동", "Move to other panel", "相手側パネルに移動", "移动到另一个面板"),
    ("menu.move", "이동", "Move", "移動", "移动"),
    ("menu.search", "검색", "Search", "検索", "搜索"),
    ("menu.settings", "설정", "Settings", "設定", "设置"),
    ("menu.preview", "미리보기", "Preview", "プレビュー", "预览"),
    ("menu.back", "이전", "Back", "戻る", "后退"),
    ("menu.forward", "다음", "Forward", "進む", "前进"),
    ("menu.up", "상위 폴더", "Up", "上のフォルダー", "上一级"),
    ("menu.new_tab", "새 탭", "New tab", "新しいタブ", "新建标签页"),
    ("menu.close_tab", "탭 닫기", "Close tab", "タブを閉じる", "关闭标签页"),
    // 열 이름·보기
    ("col.name", "이름", "Name", "名前", "名称"),
    ("col.size", "크기", "Size", "サイズ", "大小"),
    ("col.date", "날짜", "Date", "日付", "日期"),
    ("col.type", "종류", "Type", "種類", "类型"),
    ("view.list", "목록", "List", "一覧", "列表"),
    ("view.grid", "격자", "Grid", "グリッド", "网格"),
    ("view.sort", "정렬", "Sort", "並べ替え", "排序"),
    ("view.favorites", "즐겨찾기", "Favorites", "お気に入り", "收藏夹"),
    ("view.path", "경로", "Path", "パス", "路径"),
    // 설정
    ("settings.general", "일반", "General", "一般", "常规"),
    ("settings.appearance", "모양", "Appearance", "外観", "外观"),
    ("settings.language", "언어", "Language", "言語", "语言"),
    ("settings.theme", "테마", "Theme", "テーマ", "主题"),
    ("settings.theme_dark", "어둡게", "Dark", "ダーク", "深色"),
    ("settings.theme_light", "밝게", "Light", "ライト", "浅色"),
    ("settings.panel_count", "패널 수", "Panel count", "パネル数", "面板数"),
    ("settings.show_hidden", "숨김 파일 보기", "Show hidden files", "隠しファイルを表示", "显示隐藏文件"),
    ("settings.preview", "미리보기", "Preview", "プレビュー", "预览"),
    ("settings.shortcuts", "단축키", "Shortcuts", "ショートカット", "快捷键"),
    ("settings.conflict", "이름이 겹칠 때", "When names conflict", "名前が重なったとき", "名称冲突时"),
    ("settings.conflict_keep", "둘 다 유지 (1)", "Keep both", "両方残す", "保留两者"),
    ("settings.conflict_replace", "덮어쓰기", "Replace", "置き換える", "替换"),
    ("settings.conflict_skip", "건너뛰기", "Skip", "スキップ", "跳过"),
    ("settings.trash", "삭제 시 휴지통으로", "Move to Recycle Bin when deleting", "削除時にごみ箱へ", "删除时移到回收站"),
    ("settings.autostart", "Windows 시작 시 실행", "Start with Windows", "Windows の起動時に実行", "开机启动"),
    ("settings.update_check", "새 버전 자동 확인", "Check for updates automatically", "更新を自動で確認", "自动检查更新"),
    ("settings.check_now", "지금 업데이트 확인", "Check for updates", "更新を確認", "检查更新"),
    ("settings.index", "검색 색인", "Search index", "検索の索引", "搜索索引"),
    ("settings.index_limit", "색인 최대 개수", "Index limit", "索引の上限", "索引上限"),
    ("settings.ntfs_index", "NTFS 빠른 색인 (관리자 확인)", "NTFS fast index (admin prompt)", "NTFS 高速索引(管理者確認)", "NTFS 快速索引(管理员确认)"),
    // 단축키 이름 (keymap 액션 id와 맞춤)
    ("key.quick_search", "빠른 검색", "Quick search", "クイック検索", "快速搜索"),
    ("key.find_window", "검색 창", "Search window", "検索ウィンドウ", "搜索窗口"),
    ("key.settings", "설정", "Settings", "設定", "设置"),
    ("key.new_tab", "새 탭", "New tab", "新しいタブ", "新建标签页"),
    ("key.close_tab", "탭 닫기", "Close tab", "タブを閉じる", "关闭标签页"),
    ("key.next_tab", "다음 탭", "Next tab", "次のタブ", "下一个标签页"),
    ("key.select_all", "모두 선택", "Select all", "すべて選択", "全选"),
    ("key.rename", "이름 변경", "Rename", "名前の変更", "重命名"),
    ("key.batch_rename", "일괄 이름 변경", "Batch rename", "一括名前変更", "批量重命名"),
    ("key.delete", "삭제", "Delete", "削除", "删除"),
    ("key.delete_permanent", "영구 삭제", "Delete permanently", "完全に削除", "永久删除"),
    ("key.undo", "되돌리기", "Undo", "元に戻す", "撤销"),
    ("key.redo", "다시 실행", "Redo", "やり直し", "重做"),
    ("key.copy", "복사", "Copy", "コピー", "复制"),
    ("key.cut", "잘라내기", "Cut", "切り取り", "剪切"),
    ("key.paste", "붙여넣기", "Paste", "貼り付け", "粘贴"),
    ("key.refresh", "새로 고침", "Refresh", "更新", "刷新"),
    ("key.new_folder", "새 폴더", "New folder", "新しいフォルダー", "新建文件夹"),
    ("key.preview", "미리보기", "Preview", "プレビュー", "预览"),
    ("key.path_input", "경로 입력", "Path input", "パス入力", "路径输入"),
    ("key.copy_other", "반대 패널로 복사", "Copy to other panel", "相手側パネルにコピー", "复制到另一个面板"),
    ("key.move_other", "반대 패널로 이동", "Move to other panel", "相手側パネルに移動", "移动到另一个面板"),
    ("key.edit", "편집", "Edit", "編集", "编辑"),
    ("key.new_folder_alt", "새 폴더 (두 번째 키)", "New folder (second key)", "新しいフォルダー(2つ目のキー)", "新建文件夹(第二个键)"),
    ("key.prev_tab", "이전 탭", "Previous tab", "前のタブ", "上一个标签页"),
    ("key.reopen_tab", "닫은 탭 다시 열기", "Reopen closed tab", "閉じたタブを再び開く", "重新打开已关闭的标签页"),
    ("key.back", "뒤로", "Back", "戻る", "后退"),
    ("key.forward", "앞으로", "Forward", "進む", "前进"),
    ("key.up", "위로", "Up", "上へ", "向上"),
    ("key.properties", "속성", "Properties", "プロパティ", "属性"),
    ("key.filter", "목록 필터", "Filter list", "一覧フィルター", "列表筛选"),
    ("key.select_pattern", "패턴으로 고르기", "Select by pattern", "パターンで選択", "按模式选择"),
    ("key.invert_selection", "선택 반전", "Invert selection", "選択の切り替え", "反向选择"),
    ("key.select_none", "선택 해제", "Select none", "選択解除", "取消选择"),
    ("key.panels_1", "패널 1개", "1 panel", "パネル1つ", "1 个面板"),
    ("key.panels_2", "패널 2개", "2 panels", "パネル2つ", "2 个面板"),
    ("key.panels_3", "패널 3개", "3 panels", "パネル3つ", "3 个面板"),
    ("key.panels_4", "패널 4개", "4 panels", "パネル4つ", "4 个面板"),
    ("key.zoom_in", "미리보기 확대", "Zoom preview in", "プレビュー拡大", "放大预览"),
    ("key.zoom_out", "미리보기 축소", "Zoom preview out", "プレビュー縮小", "缩小预览"),
    ("key.zoom_reset", "미리보기 원래 크기", "Preview actual size", "プレビュー実寸", "预览原始大小"),
    ("key.command_palette", "명령 팔레트", "Command palette", "コマンドパレット", "命令面板"),
    ("key.basket_add", "담기 바구니에 담기", "Add to basket", "バスケットに追加", "加入收集篮"),
    ("key.basket_open", "담기 바구니 열기", "Open basket", "バスケットを開く", "打开收集篮"),
    // 일괄 이름 변경
    ("batch.find", "찾기", "Find", "検索", "查找"),
    ("batch.replace", "바꾸기", "Replace", "置き換える", "替换"),
    ("batch.prefix", "접두사", "Prefix", "接頭辞", "前缀"),
    ("batch.suffix", "접미사", "Suffix", "接尾辞", "后缀"),
    ("batch.numbering", "번호 붙이기", "Numbering", "番号を付ける", "添加编号"),
    ("batch.start_number", "시작 번호", "Start number", "開始番号", "起始编号"),
    ("batch.digits", "자릿수", "Digits", "桁数", "位数"),
    ("batch.original", "원래 이름", "Original name", "元の名前", "原名称"),
    ("batch.new_name", "새 이름", "New name", "新しい名前", "新名称"),
    ("batch.apply", "적용", "Apply", "適用", "应用"),
    // 상태·안내
    ("status.items", "{}개", "{} items", "{} 件", "{} 项"),
    ("status.selected", "선택 {}개", "Selected: {}", "選択: {}", "已选:{}"),
    ("status.copied", "{}개 복사 완료", "Copied {} item(s)", "{} 件をコピーしました", "已复制 {} 项"),
    ("status.moved", "{}개 이동 완료", "Moved {} item(s)", "{} 件を移動しました", "已移动 {} 项"),
    ("status.deleted", "{}개 삭제했습니다", "Deleted {} item(s)", "{} 件を削除しました", "已删除 {} 项"),
    ("status.renamed", "{}개 이름 변경 완료", "Renamed {} item(s)", "{} 件の名前を変更しました", "已重命名 {} 项"),
    ("status.undone", "되돌렸습니다: {}개", "Undone: {} item(s)", "元に戻しました: {} 件", "已撤销:{} 项"),
    ("status.nothing_to_undo", "되돌릴 작업이 없습니다.", "Nothing to undo.", "元に戻す操作はありません。", "没有可撤销的操作。"),
    ("status.undo_trash", "휴지통으로 보낸 것은 여기서 되돌릴 수 없습니다. 휴지통에서 복원하세요.", "Items in the Recycle Bin cannot be undone here. Restore them from the Recycle Bin.", "ごみ箱の項目はここでは戻せません。ごみ箱から復元してください。", "回收站中的项目无法在此撤销,请从回收站还原。"),
    ("status.indexing", "색인 만드는 중입니다", "Building the index", "索引を作成中です", "正在建立索引"),
    ("status.index_done", "색인 완료: {}개", "Index ready: {} items", "索引完了: {} 件", "索引完成:{} 项"),
    ("status.update_available", "새 버전이 있습니다.", "A new version is available.", "新しいバージョンがあります。", "有新版本可用。"),
    ("status.up_to_date", "최신 버전입니다", "You are up to date.", "最新バージョンです", "已是最新版本"),
    ("status.no_preview", "미리보기 없음", "No preview", "プレビューなし", "无预览"),
    ("error.name_exists", "같은 이름이 이미 있습니다.", "That name already exists.", "その名前は既に存在します。", "该名称已存在。"),
    ("error.name_empty", "이름이 비어 있습니다.", "The name is empty.", "名前が空です。", "名称为空。"),
    ("error.name_clash", "새 이름이 서로 겹칩니다.", "Two files would get the same name.", "新しい名前が重なります。", "新名称相互冲突。"),
    ("common.ok", "확인", "OK", "OK", "确定"),
    ("common.cancel", "취소", "Cancel", "キャンセル", "取消"),
    ("common.close", "닫기", "Close", "閉じる", "关闭"),
    ("common.on", "켬", "On", "オン", "开"),
    ("common.off", "끔", "Off", "オフ", "关"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn every_screen_string_has_all_languages_with_the_same_placeholders() {
        let holes = |t: &str| {
            let mut found: Vec<&str> = t.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect();
            found.sort_unstable();
            found.dedup();
            found.join(",")
        };
        for &(ko, en, ja, zh) in crate::strings::TABLE {
            for other in [en, ja, zh] {
                assert!(!other.is_empty(), "{ko}");
                assert_eq!(holes(ko), holes(other), "{ko} -> {other}");
            }
        }
    }

    #[test]
    fn no_korean_text_is_missing_from_the_table() {
        let known: std::collections::HashSet<String> =
            crate::strings::TABLE.iter().map(|row| row.0.replace(['\n', '\'', '"', '\\'], "")).collect();
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // 언어 표 자체, 시험 자료만 한국어를 담는 파일, 상태 분류 낱말표.
            if ["lang.rs", "strings.rs", "ntfs.rs", "status_line.rs"].contains(&name.as_str()) {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let source = source.split("#[cfg(test)]\nmod ").next().unwrap();
            for line in source.lines() {
                let code = line.trim();
                if code.starts_with("//") || code.starts_with("#[") || code.contains(".expect(") || code.contains("rsalldir_shell") || code.contains("첫 파일") {
                    continue;
                }
                // 문자열 안만 본다 (줄 끝 주석은 뺀다).
                let mut inside = false;
                let mut escaped = false;
                let mut text = String::new();
                for c in code.chars() {
                    if inside && !escaped && c == '"' {
                        inside = false;
                        if text.chars().any(|c| ('가'..='힣').contains(&c)) && !["{번호}", "{이름}"].contains(&text.as_str()) {
                            let plain = text.replace("\\n", "").replace(['\'', '"', '\\'], "");
                            if !known.iter().any(|k| *k == plain || k.replace('n', "") == plain.replace('n', "")) {
                                missing.push(format!("{name}: {text}"));
                            }
                        }
                        text.clear();
                    } else if inside {
                        escaped = !escaped && c == '\\';
                        text.push(c);
                    } else if c == '"' {
                        inside = true;
                    } else if c == '/' && text.is_empty() && code.contains("//") {
                        break;
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    use super::*;

    #[test]
    fn four_languages_and_fallbacks() {
        assert_eq!(Lang::Ko.t("menu.open"), "열기");
        assert_eq!(Lang::En.t("menu.open"), "Open");
        assert_eq!(Lang::Ja.t("menu.open"), "開く");
        assert_eq!(Lang::Zh.t("menu.open"), "打开");
        assert_eq!(Lang::Ja.t("없는.키"), "없는.키");
        assert_eq!(Lang::parse("ja-JP"), Lang::Ja);
        assert_eq!(Lang::parse("모름"), Lang::Ko);
        assert_eq!(Lang::Zh.code(), "zh");
    }

    #[test]
    fn every_row_is_translated() {
        for row in TABLE {
            assert!(!row.1.is_empty() && !row.2.is_empty() && !row.3.is_empty() && !row.4.is_empty(), "{}", row.0);
        }
        let mut seen = std::collections::HashSet::new();
        assert!(keys().all(|k| seen.insert(k)), "키 중복");
    }

    #[test]
    fn fill_replaces_in_order() {
        assert_eq!(Lang::En.tf("status.selected", &[&3]), "Selected: 3");
        assert_eq!(fill("{} / {{x}} / {}", &[&1, &"z"]), "1 / {x} / z");
        assert_eq!(fill("{}", &[]), "");
    }
}
