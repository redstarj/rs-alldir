//! 내장 편집기 창. 글을 읽고 쓰는 일은 [`crate::textfile`]이, 글 입력은 gpui-component가 한다.

use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Editor, EditorState, InputEvent};
use gpui_component::{Root, Theme as ComponentTheme, ThemeMode};

use crate::lang::tx;
use crate::textfile::{Refusal, TextFile};
use crate::theme::Theme;

/// 문법 색을 입힐 언어.
fn language(path: &Path) -> &'static str {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("py" | "pyw") => "python",
        Some("rs") => "rust",
        Some("md" | "markdown") => "markdown",
        _ => "text",
    }
}

fn why(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::TooLarge => tx("파일이 5MB보다 커서 내장 편집기로 열 수 없습니다"),
        Refusal::Binary => tx("글자 파일이 아니라서 열 수 없습니다"),
        Refusal::Unsupported => tx("읽을 수 없는 글자 방식입니다"),
        Refusal::Unmappable => tx("지금 글자 방식(CP949)으로 저장할 수 없는 글자가 있습니다"),
        Refusal::Io => tx("파일을 읽거나 쓰지 못했습니다"),
    }
}

struct ComponentsReady;

impl Global for ComponentsReady {}

/// 부품(gpui-component)의 단축키 등록은 부품을 처음 쓰는 창을 열 때 한 번만 한다.
pub fn init_components(cx: &mut App) {
    if !cx.has_global::<ComponentsReady>() {
        gpui_component::init(cx);
        cx.set_global(ComponentsReady);
    }
}

/// 열려 있는 편집 창들.
#[derive(Default)]
struct Editors(Vec<(PathBuf, AnyWindowHandle, WeakEntity<EditorView>)>);

impl Global for Editors {}

/// `path`를 편집 창으로 연다. 이미 열려 있으면 그 창을 앞으로 가져온다.
pub fn open(path: &Path, theme: Theme, cx: &mut App) -> Result<(), &'static str> {
    init_components(cx);
    if !cx.has_global::<Editors>() {
        cx.set_global(Editors::default());
    }
    cx.global_mut::<Editors>().0.retain(|(_, _, view)| view.upgrade().is_some());
    let already = cx.global::<Editors>().0.iter().find(|(p, _, _)| p == path).map(|(_, handle, _)| *handle);
    if let Some(handle) = already {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        });
        return Ok(());
    }
    let file = TextFile::open(path).map_err(why)?;
    let path = path.to_path_buf();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(900.), px(680.)), cx))),
        titlebar: Some(TitlebarOptions { title: Some(format!("{name} - R.S AllDir {}", tx("편집기")).into()), ..Default::default() }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let dark = theme.bg.r + theme.bg.g + theme.bg.b < 1.5;
        ComponentTheme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        let view = cx.new(|cx| EditorView::new(path.clone(), file, theme, window, cx));
        cx.global_mut::<Editors>().0.push((path, window.window_handle(), view.downgrade()));
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.upgrade().is_none_or(|view| view.update(cx, |view, cx| view.may_close(cx)))
        });
        window.activate_window();
        cx.new(|cx| Root::new(view, window, cx))
    })
    .detach_and_log_err(cx);
    Ok(())
}

/// 저장하지 않은 창이 있는지. 업데이트 뒤 다시 켜기를 미룰 때 쓴다.
pub fn has_unsaved(cx: &App) -> bool {
    cx.try_global::<Editors>()
        .is_some_and(|e| e.0.iter().any(|(_, _, view)| view.upgrade().is_some_and(|v| v.read(cx).unsaved(cx))))
}

/// 앱을 끝내기 전에 부른다. 저장하지 않은 창이 있으면 그 창에 묻고 true를 돌려준다.
pub fn hold_quit(cx: &mut App) -> bool {
    let Some(editors) = cx.try_global::<Editors>() else { return false };
    let waiting = editors.0.iter().find_map(|(_, handle, view)| {
        let view = view.upgrade()?;
        view.read(cx).unsaved(cx).then(|| (*handle, view))
    });
    let Some((handle, view)) = waiting else { return false };
    view.update(cx, |view, cx| view.may_close(cx));
    // 지금 이 호출이 다른 창을 처리하는 중일 수 있어 다음 차례에 앞으로 가져온다.
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
    });
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// 저장하지 않고 닫으려 한다.
    Close,
    /// 연 뒤에 다른 곳에서 파일이 바뀌었다. 저장한 뒤 닫을지.
    Overwrite { then_close: bool },
}

struct EditorView {
    path: PathBuf,
    file: TextFile,
    state: Entity<EditorState>,
    theme: Theme,
    /// 마지막 저장 뒤에 글이 바뀐 적이 있다 (표시용).
    touched: bool,
    ask: Option<Ask>,
    note: SharedString,
    _changes: Subscription,
}

impl EditorView {
    fn new(path: PathBuf, file: TextFile, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| {
            EditorState::new(window, cx).language(language(&path)).line_number(true).default_value(file.text.clone())
        });
        state.update(cx, |state, cx| state.focus(window, cx));
        let changes = cx.subscribe(&state, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.touched = true;
                this.note = SharedString::default();
                cx.notify();
            }
        });
        EditorView { path, file, state, theme, touched: false, ask: None, note: SharedString::default(), _changes: changes }
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.touched && self.state.read(cx).value().as_ref() != self.file.text
    }

    /// 창을 닫아도 되면 true. 아니면 아래에 묻는 줄을 띄운다.
    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.unsaved(cx) {
            return true;
        }
        self.ask = Some(Ask::Close);
        cx.notify();
        false
    }

    fn save(&mut self, then_close: bool, overwrite: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !overwrite && self.file.changed_on_disk(&self.path) {
            self.ask = Some(Ask::Overwrite { then_close });
            cx.notify();
            return;
        }
        let text = self.state.read(cx).value();
        self.ask = None;
        match self.file.save(&self.path, &text) {
            Ok(()) => {
                self.touched = false;
                self.note = tx("저장했습니다").into();
                if then_close {
                    window.remove_window();
                }
            }
            Err(refusal) => self.note = why(refusal).into(),
        }
        cx.notify();
    }

    /// 편집한 내용을 버리고 디스크의 파일을 다시 읽는다.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask = None;
        match TextFile::open(&self.path) {
            Ok(file) => {
                self.state.update(cx, |state, cx| state.set_value(file.text.clone(), window, cx));
                self.file = file;
                self.touched = false;
                self.note = SharedString::default();
            }
            Err(refusal) => self.note = why(refusal).into(),
        }
        cx.notify();
    }

    fn button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let hover = self.theme.hover_bg;
        div()
            .id(id)
            .flex_none()
            .min_h(px(crate::ui_panel::button_height()))
            .px_3()
            .py(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .line_height(px(crate::ui_panel::button_line_height()))
            .rounded(px(7.))
            .bg(self.theme.button_bg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)))
            .child(crate::ui_panel::button_label(label, false))
    }
}

impl Render for EditorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.clone();
        let kind = format!("{} · {}", self.file.encoding.name(), if self.file.crlf { "CRLF" } else { "LF" });
        let bar = |bg: Rgba| div().flex().flex_row().items_center().gap_2().px_2().py_1().bg(bg);
        let top = bar(t.header_bg)
            .child(self.button("editor_save", tx("저장 (Ctrl+S)"), cx, |this, window, cx| this.save(false, false, window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(format!("{}{}", if self.touched { "● " } else { "" }, self.path.display())),
            )
            .child(div().flex_none().text_color(t.muted).child(self.note.clone()))
            .child(div().flex_none().text_color(t.muted).child(kind));
        let ask = self.ask.map(|ask| {
            let question = match ask {
                Ask::Close => tx("저장하지 않은 내용이 있습니다"),
                Ask::Overwrite { .. } => tx("이 파일이 다른 곳에서 바뀌었습니다"),
            };
            let row = bar(t.header_bg).child(div().flex_1().child(question));
            let row = match ask {
                Ask::Close => row
                    .child(self.button("ask_save", tx("저장"), cx, |this, window, cx| this.save(true, false, window, cx)))
                    .child(self.button("ask_discard", tx("저장 안 함"), cx, |_, window, _| window.remove_window())),
                Ask::Overwrite { then_close } => row
                    .child(self.button("ask_overwrite", tx("덮어쓰기"), cx, move |this, window, cx| {
                        this.save(then_close, true, window, cx)
                    }))
                    .child(self.button("ask_reload", tx("다시 읽기"), cx, |this, window, cx| this.reload(window, cx))),
            };
            row.child(self.button("ask_cancel", tx("계속 편집"), cx, |this, _, cx| {
                this.ask = None;
                cx.notify();
            }))
        });
        div()
            .when_some(crate::ui_font(crate::lang::current()), |d, font| d.font_family(font))
            .size_full()
            .text_size(px(crate::settings::font_px()))
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.text)
            .text_size(px(crate::settings::font_px()))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.control && event.keystroke.key == "s" {
                    cx.stop_propagation();
                    this.save(false, false, window, cx);
                }
            }))
            .child(top)
            .child(div().flex_1().min_h(px(0.)).child(Editor::new(&self.state).h_full()))
            .children(ask)
    }
}

#[cfg(test)]
mod tests {
    // `use super::*`는 gpui의 `test` 매크로까지 들여온다.
    use super::language;
    use std::path::Path;

    #[test]
    fn highlighting_follows_the_extension() {
        assert_eq!(language(Path::new(r"C:\a\main.PY")), "python");
        assert_eq!(language(Path::new("lib.rs")), "rust");
        assert_eq!(language(Path::new("README.md")), "markdown");
        assert_eq!(language(Path::new("notes.txt")), "text");
        assert_eq!(language(Path::new("Makefile")), "text");
    }
}
