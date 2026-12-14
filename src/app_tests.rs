use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui;

use super::*;
use crate::app::context_menu::MenuCmd;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("qh_app_{tag}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 임시 폴더를 홈으로 쓰는 앱. 4개 패널은 모두 홈을 보게 한다.
fn app(home: &Path) -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let cache = temp_dir("cache").join("index.txt");
    let mut app = App::with_home(&ctx, home.to_path_buf(), cache);
    for p in app.panels.iter_mut() {
        p.go_to(home);
    }
    (app, ctx)
}

fn click(app: &mut App, panel: usize, path: &Path) {
    app.active_panel = panel;
    app.panels[panel].click_select(path, false, false);
    app.select_file(path.to_path_buf());
}

#[test]
fn paste_goes_into_the_folder_of_the_active_panel() {
    let home = temp_dir("paste");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, _ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));
    app.clipboard = Some(ClipboardItem { kind: ClipboardKind::Copy, srcs: vec![home.join("a.txt")] });

    // 2번 패널에서 빈 폴더로 들어가 붙여넣는다.
    app.active_panel = 1;
    app.panels[1].go_to(&other);
    app.do_paste();

    assert!(other.join("a.txt").exists(), "보고 있는 폴더에 붙여넣어야 한다");
}

#[test]
fn file_no_longer_listed_is_not_a_target() {
    let home = temp_dir("stale");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, _ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));

    app.panels[0].go_to(&other);

    assert_eq!(app.selection_paths(), Vec::<PathBuf>::new());
}

#[test]
fn search_result_becomes_the_target() {
    let home = temp_dir("search");
    let sub = home.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("found.txt"), "x").unwrap();
    let (mut app, _ctx) = app(&home);
    app.active_panel = 2;

    app.open_search_result(sub.join("found.txt"));

    assert_eq!(app.selection_paths(), vec![sub.join("found.txt")]);
}

#[test]
fn next_image_moves_the_target_with_the_preview() {
    let home = temp_dir("nextimg");
    for n in ["1.png", "2.png"] {
        image::RgbImage::new(2, 2).save(home.join(n)).unwrap();
    }
    let (mut app, _ctx) = app(&home);
    click(&mut app, 0, &home.join("1.png"));

    app.step_image(1);

    assert_eq!(app.selection_paths(), vec![home.join("2.png")]);
}

#[test]
fn deleted_items_leave_the_lists_even_if_one_fails() {
    let home = temp_dir("partial");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, _ctx) = app(&home);
    app.panels[0].select_all();
    app.confirm_delete = vec![home.join("a.txt"), home.join("missing.txt")];

    app.delete_confirmed(true);

    assert!(app.panels[0].entries.is_empty(), "지워진 항목은 목록에서 빠져야 한다");
    assert_eq!(app.confirm_delete, vec![home.join("missing.txt")]);
    assert!(app.fileop_msg.is_some());
}

fn key_frame(app: &mut App, ctx: &egui::Context, event: egui::Event, modifiers: egui::Modifiers) {
    let input = egui::RawInput { events: vec![event], modifiers, ..Default::default() };
    let _ = ctx.run(input, |ctx| app.handle_shortcuts(ctx));
}

#[test]
fn ctrl_c_then_ctrl_v_copies() {
    let home = temp_dir("ctrlcv");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));

    // egui-winit은 Ctrl+C/V를 Key가 아니라 Copy/Paste 이벤트로 보낸다.
    key_frame(&mut app, &ctx, egui::Event::Copy, egui::Modifiers::COMMAND);
    app.active_panel = 1;
    app.panels[1].go_to(&other);
    key_frame(&mut app, &ctx, egui::Event::Paste("x".into()), egui::Modifiers::COMMAND);

    assert!(other.join("a.txt").exists());
}

#[test]
fn shift_delete_asks_to_delete_instead_of_cutting() {
    let home = temp_dir("shiftdel");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));

    key_frame(&mut app, &ctx, egui::Event::Cut, egui::Modifiers::SHIFT);

    assert_eq!(app.confirm_delete, vec![home.join("a.txt")]);
    assert!(app.clipboard.is_none());
}

#[test]
fn shortcuts_are_ignored_while_a_dialog_is_open() {
    let home = temp_dir("dialog");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));
    app.rename_target = Some(home.join("a.txt"));

    let del = egui::Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    key_frame(&mut app, &ctx, del, Default::default());

    assert!(app.confirm_delete.is_empty());
}

#[test]
fn list_row_can_be_dragged() {
    let ctx = egui::Context::default();
    let mut rect = egui::Rect::NOTHING;
    let mut started = false;
    let mut frame = |events: Vec<egui::Event>, t: f64| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))),
            time: Some(t),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = entry_row(ui, false, "file name here".to_string(), SIZE_COL + DATE_COL);
                rect = r.rect;
                started |= r.drag_started();
            });
        });
        rect
    };
    let r = frame(vec![], 0.0);
    frame(vec![], 0.1);
    let p = r.center();
    let press = egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    };
    frame(vec![egui::Event::PointerMoved(p), press], 0.2);
    for i in 1..8 {
        let to = p + egui::vec2(i as f32 * 20.0, i as f32 * 10.0);
        frame(vec![egui::Event::PointerMoved(to)], 0.2 + i as f64 * 0.1);
    }

    assert!(started);
}

#[test]
fn dragging_onto_a_panel_showing_the_same_folder_changes_nothing() {
    let home = temp_dir("samedrag");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, _ctx) = app(&home);

    app.finish_drag(DragState { paths: vec![home.join("a.txt")], from_panel: 0, copy: false }, 1);

    assert!(home.join("a.txt").exists());
    assert!(!home.join("a (1).txt").exists());
}

#[test]
fn indexing_results_are_taken_in_small_steps_per_frame() {
    let home = temp_dir("budget");
    let (mut app, _ctx) = app(&home);
    let (tx, rx) = std::sync::mpsc::channel();
    app.index_rx = rx;
    for b in 0..40 {
        let batch = (0..512).map(|i| (home.join(format!("{b}_{i}")).into(), (0, 0, 0))).collect();
        tx.send(IndexMsg::Batch(batch)).unwrap();
    }
    tx.send(IndexMsg::Done(40 * 512)).unwrap();

    app.drain_index();

    assert!(!app.indexing_done, "한 프레임에 전부 처리하면 화면이 멈춘다");
    assert!(app.index.len() < 40 * 512);
    for _ in 0..40 {
        app.drain_index();
    }
    assert!(app.indexing_done);
    assert_eq!(app.index.len(), 40 * 512);
}

#[test]
fn tabs_are_restored_when_the_app_starts_again() {
    let home = temp_dir("restore");
    let sub = home.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let cache = temp_dir("restore_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut first = App::with_home(&ctx, home.clone(), cache.clone());
    first.tabs[0].open(&mut first.panels[0], sub.clone());
    first.save_tabs_if_changed();

    let second = App::with_home(&ctx, home.clone(), cache);

    assert_eq!(second.tabs[0].dirs.len(), 2);
    assert_eq!(second.panels[0].current_dir, sub);
}

#[test]
fn ctrl_t_and_ctrl_w_work_on_the_active_panel() {
    let home = temp_dir("ctrlt");
    let (mut app, ctx) = app(&home);
    app.active_panel = 2;
    let key = |k| egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };

    key_frame(&mut app, &ctx, key(egui::Key::T), egui::Modifiers::COMMAND);
    assert_eq!(app.tabs[2].dirs.len(), 2);
    assert_eq!(app.tabs[0].dirs.len(), 1);
    key_frame(&mut app, &ctx, key(egui::Key::W), egui::Modifiers::COMMAND);
    assert_eq!(app.tabs[2].dirs.len(), 1);
}

#[test]
fn shortcuts_still_work_after_clicking_a_row() {
    let home = temp_dir("afterclick");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));

    let mut rect = egui::Rect::NOTHING;
    let mut frame = |app: &mut App, events: Vec<egui::Event>, t: f64| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))),
            time: Some(t),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.handle_shortcuts(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                rect = entry_row(ui, false, "a.txt".to_string(), SIZE_COL + DATE_COL).rect;
            });
        });
        rect
    };
    let p = frame(&mut app, vec![], 0.0).center();
    let button = |pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![egui::Event::PointerMoved(p), button(true)], 0.1);
    frame(&mut app, vec![button(false)], 0.2);
    let del = egui::Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![del], 0.3);

    assert!(app.confirm_delete.is_empty() && !home.join("a.txt").exists(), "Delete 키는 바로 휴지통으로");
}

#[test]
fn starts_with_two_panels_and_remembers_the_choice() {
    let home = temp_dir("count");
    let cache = temp_dir("count_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut first = App::with_home(&ctx, home.clone(), cache.clone());
    assert_eq!(first.panel_count, 2);

    first.set_panel_count(3);

    assert_eq!(App::with_home(&ctx, home, cache).panel_count, 3);
}

#[test]
fn a_hidden_panel_is_never_a_target() {
    let home = temp_dir("hidden");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, _ctx) = app(&home);
    app.set_panel_count(4);
    click(&mut app, 3, &home.join("a.txt"));
    app.target_panel = 3;
    app.panel_rects[3] = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0));

    app.set_panel_count(2);

    assert_eq!(app.active_panel, 0);
    assert_eq!(app.selection_paths(), Vec::<PathBuf>::new());
    assert!(app.panels[3].selection.is_empty());
    assert!(app.target_panel < 2);
    assert_eq!(app.panel_rects[3], egui::Rect::NOTHING);
}

#[test]
fn shortcuts_work_after_clicking_a_button() {
    let home = temp_dir("afterbutton");
    let (mut app, ctx) = app(&home);
    let total = |a: &App| a.tabs.iter().map(|t| t.dirs.len()).sum::<usize>();
    let tabs_before = total(&app);

    let mut rect = egui::Rect::NOTHING;
    let mut frame = |app: &mut App, events: Vec<egui::Event>, t: f64, ctrl: bool| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))),
            time: Some(t),
            events,
            modifiers: if ctrl { egui::Modifiers::COMMAND } else { Default::default() },
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.handle_shortcuts(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                rect = ui.button("상위").rect;
            });
        });
        rect
    };
    let p = frame(&mut app, vec![], 0.0, false).center();
    let button = |pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![egui::Event::PointerMoved(p), button(true)], 0.1, false);
    frame(&mut app, vec![button(false)], 0.2, false);
    let ctrl_t = egui::Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(&mut app, vec![ctrl_t], 0.3, true);

    assert_eq!(total(&app), tabs_before + 1);
}

#[test]
fn shortcuts_are_blocked_only_while_typing_in_the_search_box() {
    let home = temp_dir("typing");
    let (mut app, ctx) = app(&home);
    let total = |a: &App| a.tabs.iter().map(|t| t.dirs.len()).sum::<usize>();
    let before = total(&app);
    let mut text = String::new();
    let mut focus = true;
    let mut frame = |app: &mut App, events: Vec<egui::Event>, focus: bool| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))),
            events,
            modifiers: egui::Modifiers::COMMAND,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.handle_shortcuts(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut text);
                app.search_box_id = Some(r.id);
                if focus {
                    r.request_focus();
                }
            });
        });
    };
    let ctrl_t = || egui::Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(&mut app, vec![], focus);
    frame(&mut app, vec![], focus);
    frame(&mut app, vec![ctrl_t()], focus);
    assert_eq!(total(&app), before, "입력 중에는 막혀야 한다");

    focus = false;
    ctx.memory_mut(|m| m.surrender_focus(app.search_box_id.unwrap()));
    frame(&mut app, vec![], focus);
    frame(&mut app, vec![ctrl_t()], focus);
    assert_eq!(total(&app), before + 1, "입력이 끝나면 동작해야 한다");
}

#[test]
fn theme_defaults_to_system_and_is_remembered() {
    let home = temp_dir("theme");
    let cache = temp_dir("theme_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());
    assert_eq!(ctx.options(|o| o.theme_preference), egui::ThemePreference::System);

    app.set_theme(&ctx, egui::ThemePreference::Light);
    assert_eq!(ctx.options(|o| o.theme_preference), egui::ThemePreference::Light);

    let ctx2 = egui::Context::default();
    let _ = App::with_home(&ctx2, home, cache);
    assert_eq!(ctx2.options(|o| o.theme_preference), egui::ThemePreference::Light);
}

#[test]
fn a_broken_theme_file_falls_back_to_system() {
    let home = temp_dir("theme_bad");
    let dir = temp_dir("theme_bad_cache");
    fs::write(dir.join("theme-v1.txt"), "???").unwrap();
    let ctx = egui::Context::default();
    let _ = App::with_home(&ctx, home, dir.join("index.txt"));
    assert_eq!(ctx.options(|o| o.theme_preference), egui::ThemePreference::System);
}

#[test]
fn windows_defaults_to_dx12_but_respects_the_env_choice() {
    use eframe::egui_wgpu::wgpu::Backends;
    if cfg!(windows) {
        assert_eq!(pick_backends(None, graphics::Mode::Dx12), Backends::DX12);
        assert_eq!(pick_backends(None, graphics::Mode::Vulkan), Backends::VULKAN);
    }
    assert_eq!(pick_backends(Some(Backends::DX12), graphics::Mode::Vulkan), Backends::DX12, "환경 변수가 먼저");
    use eframe::Renderer;
    assert_eq!(pick_renderer(false, graphics::Mode::OpenGl), Renderer::Glow);
    assert_eq!(pick_renderer(true, graphics::Mode::OpenGl), Renderer::Wgpu, "환경 변수가 먼저");
    for mode in [graphics::Mode::Vulkan, graphics::Mode::Dx12, graphics::Mode::Auto] {
        assert_eq!(pick_renderer(false, mode), Renderer::Wgpu);
    }
}

#[test]
fn ctrl_t_through_a_full_frame_adds_a_visible_saved_tab() {
    let home = temp_dir("fullframe");
    let cache = temp_dir("fullframe_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home, cache.clone());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 900.0));
    let run = |app: &mut App, events: Vec<egui::Event>, mods: egui::Modifiers, t: f64| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(t),
            events,
            modifiers: mods,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.run_frame(ctx));
    };
    run(&mut app, vec![], Default::default(), 0.0);
    run(&mut app, vec![], Default::default(), 0.1);
    let before = app.tabs[0].dirs.len();

    let ev = egui::Event::Key {
        key: egui::Key::T,
        physical_key: Some(egui::Key::T),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    run(&mut app, vec![ev], egui::Modifiers::COMMAND, 0.2);
    assert_eq!(app.tabs[0].dirs.len(), before + 1, "탭이 늘어야 한다");
    run(&mut app, vec![], Default::default(), 0.3);
    assert_eq!(app.tabs[0].dirs.len(), before + 1, "다음 프레임에도 유지");
    let saved = fs::read_to_string(cache.with_file_name("tabs-v1.txt")).unwrap();
    assert!(saved.lines().filter(|l| l.starts_with("0\t")).count() == before + 1, "{saved}");
}

#[test]
fn address_text_resolves_only_to_existing_folders() {
    let home = temp_dir("addr");
    let sub = home.join("하위 폴더");
    fs::create_dir_all(&sub).unwrap();
    fs::write(home.join("f.txt"), "x").unwrap();
    let q = |p: &Path| format!("\"{}\"  ", p.display());
    assert_eq!(resolve_dir_input(&q(&sub)), Some(sub.clone()));
    assert_eq!(resolve_dir_input(&sub.display().to_string()), Some(sub));
    assert_eq!(resolve_dir_input(&home.join("f.txt").display().to_string()), None);
    assert_eq!(resolve_dir_input(&home.join("없음").display().to_string()), None);
    assert_eq!(resolve_dir_input("   "), None);
}

#[test]
fn shortcuts_are_blocked_while_typing_in_an_address_box() {
    let home = temp_dir("addrtyping");
    let (mut app, ctx) = app(&home);
    let total = |a: &App| a.tabs.iter().map(|t| t.dirs.len()).sum::<usize>();
    let before = total(&app);
    let mut text = String::new();
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))),
            events,
            modifiers: egui::Modifiers::COMMAND,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.handle_shortcuts(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut text);
                app.path_box_ids[1] = Some(r.id);
                r.request_focus();
            });
        });
    };
    let ctrl_t = egui::Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    frame(&mut app, vec![ctrl_t]);
    assert_eq!(total(&app), before);
}

#[test]
fn preview_defaults_to_the_right_and_is_remembered() {
    let home = temp_dir("pvpos");
    let cache = temp_dir("pvpos_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());
    assert_eq!(app.preview_pos, PreviewPos::Right);

    app.set_preview_pos(PreviewPos::Off);

    assert_eq!(App::with_home(&ctx, home, cache).preview_pos, PreviewPos::Off);
}

#[test]
fn every_preview_position_draws_a_frame_with_a_selected_file() {
    let home = temp_dir("pvdraw");
    fs::write(home.join("a.txt"), "내용").unwrap();
    let cache = temp_dir("pvdraw_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache);
    app.select_file(home.join("a.txt"));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 900.0));
    for (i, pos) in [PreviewPos::Right, PreviewPos::Bottom, PreviewPos::Off].into_iter().enumerate() {
        app.set_preview_pos(pos);
        for n in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some((i * 2 + n) as f64),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.run_frame(ctx));
        }
    }
}

#[test]
fn file_lists_fill_the_window_height() {
    let home = temp_dir("fill");
    let cache = temp_dir("fill_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home, cache);
    app.set_panel_count(2);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    for n in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(n as f64),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.run_frame(ctx));
    }
    let h = app.panel_rects[0].height();
    assert!(h > 550.0, "패널 높이가 {h}px: 아래가 비어 보인다");
    assert!(app.panel_rects[0].bottom() < 900.0, "창 밖으로 넘치면 안 된다");
}

fn tiny_png(path: &Path, shade: u8) {
    let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([shade, 40, 40, 255]));
    img.save(path).unwrap();
}

#[test]
fn compare_sends_the_right_hand_panels_choice_to_the_second_preview() {
    let home = temp_dir("cmp_route");
    let (mut app, _ctx) = app(&home);
    let (a, b) = (home.join("a.txt"), home.join("b.txt"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();

    app.select_in_panel(1, a.clone()); // 비교가 꺼져 있으면 모두 하나뿐인 미리보기로
    assert_eq!(app.selected.as_deref(), Some(a.as_path()));
    assert_eq!(app.alt.selected, None);

    app.set_compare(true);
    app.select_in_panel(0, a.clone());
    app.select_in_panel(1, b.clone());
    assert_eq!(app.selected.as_deref(), Some(a.as_path()));
    assert_eq!(app.alt.selected.as_deref(), Some(b.as_path()));

    app.set_compare(false);
    app.select_in_panel(1, b.clone());
    assert_eq!(app.selected.as_deref(), Some(b.as_path()), "끄면 다시 하나만");
}

#[test]
fn compare_needs_two_panels() {
    let home = temp_dir("cmp_one");
    let (mut app, _ctx) = app(&home);
    app.set_compare(true);
    app.set_panel_count(1);
    assert!(!app.compare_on());
    app.set_panel_count(2);
    assert!(app.compare_on());
}

#[test]
fn compare_draws_both_previews_and_keeps_each_selection() {
    let home = temp_dir("cmp_draw");
    let cache = temp_dir("cmp_draw_cache").join("index.txt");
    let (a, b) = (home.join("a.png"), home.join("b.png"));
    tiny_png(&a, 200);
    tiny_png(&b, 20);
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home, cache);
    app.set_panel_count(2);
    app.set_compare(true);
    app.select_in_panel(0, a.clone());
    app.select_in_panel(1, b.clone());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1500.0, 900.0));
    for pos in [PreviewPos::Right, PreviewPos::Bottom] {
        app.set_preview_pos(pos);
        for n in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(n as f64),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.run_frame(ctx));
        }
        assert_eq!(app.selected.as_deref(), Some(a.as_path()), "{pos:?}: 왼쪽 유지");
        assert_eq!(app.alt.selected.as_deref(), Some(b.as_path()), "{pos:?}: 오른쪽 유지");
        assert!(app.texture.is_some(), "{pos:?}: 왼쪽 그림");
        assert!(app.alt.texture.is_some(), "{pos:?}: 오른쪽 그림");
    }
}


#[test]
fn a_new_tab_opens_my_pc_and_blocks_file_operations_there() {
    let home = temp_dir("newtab_pc");
    let (mut app, ctx) = app(&home);
    fs::write(home.join("a.txt"), "a").unwrap();
    click(&mut app, 0, &home.join("a.txt"));
    let before = app.tabs[0].dirs.len();

    key_frame_ctrl(&mut app, &ctx, egui::Key::T);

    assert_eq!(app.tabs[0].dirs.len(), before + 1);
    assert!(app.panels[0].is_my_pc());
    assert_eq!(app.tabs[0].dirs[app.tabs[0].active], panel::my_pc());
    // 내 PC에서는 드라이브가 파일 작업 대상이 되면 안 된다.
    app.panels[0].select_all();
    assert_eq!(app.selection_paths(), Vec::<PathBuf>::new());
    app.clipboard = Some(ClipboardItem { kind: ClipboardKind::Copy, srcs: vec![home.join("a.txt")] });
    app.do_paste();
    assert!(app.fileop_msg.as_deref().unwrap_or("").contains("내 PC"), "{:?}", app.fileop_msg);
}

#[test]
fn address_text_my_pc_resolves_to_the_virtual_location() {
    assert_eq!(resolve_dir_input("내 PC"), Some(panel::my_pc()));
    assert_eq!(resolve_dir_input("  내pc "), Some(panel::my_pc()));
}

#[test]
fn ctrl_tab_cycles_the_active_panels_tabs() {
    let home = temp_dir("ctrl_tab");
    let (mut app, ctx) = app(&home);
    app.tabs[0].open(&mut app.panels[0], home.clone());
    app.tabs[0].open(&mut app.panels[0], home.clone());
    assert_eq!(app.tabs[0].active, 2);
    key_frame_ctrl(&mut app, &ctx, egui::Key::Tab);
    assert_eq!(app.tabs[0].active, 0, "다음 탭 (끝에서 처음으로)");
}

#[test]
fn the_preview_toggle_returns_to_the_previous_position() {
    let home = temp_dir("pvtoggle");
    let (mut app, _ctx) = app(&home);
    app.set_preview_pos(PreviewPos::Bottom);
    app.toggle_preview();
    assert_eq!(app.preview_pos, PreviewPos::Off);
    app.toggle_preview();
    assert_eq!(app.preview_pos, PreviewPos::Bottom);
}

/// Ctrl+키 한 번을 보낸 프레임을 돌린다.
fn key_frame_ctrl(app: &mut App, ctx: &egui::Context, key: egui::Key) {
    let ev = egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        events: vec![ev],
        modifiers: egui::Modifiers::COMMAND,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.handle_shortcuts(ctx));
}

#[test]
fn first_run_starts_every_panel_at_my_pc_only_when_asked() {
    let home = temp_dir("firstrun");
    let cache = temp_dir("firstrun_cache").join("index.txt");
    let ctx = egui::Context::default();
    let plain = App::with_home(&ctx, home.clone(), cache.clone());
    assert!(!plain.panels[0].is_my_pc(), "테스트·일반 생성은 홈 폴더");
    let first = App::build(&ctx, home, cache, true);
    assert!(first.panels.iter().all(|p| p.is_my_pc()));
}

#[test]
fn the_app_starts_at_my_pc_even_when_tabs_were_saved_unless_restore_is_on() {
    let home = temp_dir("firstrun2");
    let cache = temp_dir("firstrun2_cache").join("index.txt");
    fs::write(cache.with_file_name("tabs-v1.txt"), format!("0\t1\t{}\n", home.display())).unwrap();
    let ctx = egui::Context::default();
    let app = App::build(&ctx, home.clone(), cache.clone(), true);
    assert!(app.panels.iter().all(|p| p.is_my_pc()), "기본: 내 PC에서 시작");
    assert!(!app.restore_tabs);

    fs::write(cache.with_file_name("startup-v1.txt"), "restore").unwrap();
    let app = App::build(&ctx, home.clone(), cache, true);
    assert!(app.restore_tabs);
    assert_eq!(app.panels[0].current_dir, home, "켜면 저장된 탭을 되살린다");
    assert!(app.panels[1].is_my_pc(), "저장되지 않은 패널은 내 PC");
}

#[test]
fn the_restore_tabs_choice_is_saved() {
    let home = temp_dir("restorepref");
    let cache = temp_dir("restorepref_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::build(&ctx, home.clone(), cache.clone(), true);
    app.set_restore_tabs(true);
    assert_eq!(fs::read_to_string(cache.with_file_name("startup-v1.txt")).unwrap().trim(), "restore");
    app.set_restore_tabs(false);
    assert_eq!(fs::read_to_string(cache.with_file_name("startup-v1.txt")).unwrap().trim(), "mypc");
}

#[test]
fn window_state_is_restored_and_a_frame_without_viewport_info_writes_nothing() {
    let home = temp_dir("winrestore");
    let dir = temp_dir("winrestore_cache");
    let cache = dir.join("index.txt");
    fs::write(dir.join("window-v1.txt"), "100 60 1400 900 0").unwrap();
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home, cache);
    assert_eq!(app.win_normal.map(|w| w.size), Some((1400.0, 900.0)));
    fs::remove_file(dir.join("window-v1.txt")).unwrap();
    app.save_window_state(&ctx);
    assert!(!dir.join("window-v1.txt").exists());
}

#[test]
fn the_window_icon_decodes_and_is_not_blank() {
    let icon = window_icon().expect("아이콘이 읽혀야 한다");
    assert_eq!((icon.width, icon.height), (256, 256));
    assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    let center = (128 * 256 + 128) * 4;
    assert_eq!(icon.rgba[center + 3], 255, "가운데(별)는 불투명");
    assert_eq!(icon.rgba[3], 0, "모서리는 투명");
}

#[test]
fn the_exe_icon_file_holds_every_size() {
    let ico = include_bytes!("../assets/icon.ico");
    assert_eq!(&ico[0..4], &[0, 0, 1, 0], "ICO 머리글");
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert_eq!(count, 7, "16·24·32·48·64·128·256");
}

fn zip_home(tag: &str) -> (PathBuf, PathBuf) {
    let home = temp_dir(tag);
    let z = home.join("pack.zip");
    crate::archive::make_test_zip(&z, &[("a.txt", b"hello"), ("pics/x.png", b"2")]);
    (home, z)
}

#[test]
fn a_typed_zip_address_enters_the_archive() {
    let (_home, z) = zip_home("zip_addr");
    let zs = z.to_string_lossy().into_owned();
    assert_eq!(resolve_dir_input(&zs), Some(crate::archive::join(&z, "")));
    assert_eq!(resolve_dir_input(&format!("{zs}\\pics")), Some(crate::archive::join(&z, "pics")));
    assert_eq!(resolve_dir_input(&format!("{zs}\\ghost")), None);
}

#[test]
fn the_address_bar_shows_a_zip_location_with_backslashes() {
    let (_home, z) = zip_home("zip_show");
    assert_eq!(display_path(&crate::archive::join(&z, "pics")), format!("{}\\pics", z.display()));
}

#[test]
fn double_clicking_a_zip_file_opens_it_like_a_folder() {
    let (home, z) = zip_home("zip_dbl");
    let (mut app, _ctx) = app(&home);
    assert_eq!(open_target(&z, false), Some(crate::archive::join(&z, "")));
    assert_eq!(open_target(&home.join("plain.txt"), false), None);
    assert_eq!(open_target(&home, true), Some(home.clone()));
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    assert_eq!(app.panels[0].entries.len(), 2);
}

#[test]
fn pasting_into_a_zip_is_refused_with_a_message() {
    let (home, z) = zip_home("zip_paste");
    let (mut app, _ctx) = app(&home);
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    app.active_panel = 0;
    app.clipboard = Some(ClipboardItem { kind: ClipboardKind::Copy, srcs: vec![home.join("pack.zip")] });
    app.do_paste();
    assert!(app.fileop_msg.as_deref().unwrap_or("").contains("압축"), "{:?}", app.fileop_msg);
}

#[test]
fn dragging_out_of_a_zip_copies_even_without_ctrl_and_leaves_the_zip_alone() {
    let (home, z) = zip_home("zip_drag");
    let out = home.join("out");
    fs::create_dir_all(&out).unwrap();
    let (mut app, _ctx) = app(&home);
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    app.panels[1].go_to(&out);
    let src = crate::archive::join(&z, "a.txt");
    app.finish_drag(DragState { paths: vec![src], from_panel: 0, copy: false }, 1);
    assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"hello");
    assert!(z.is_file());
    assert!(app.fileop_msg.as_deref().unwrap_or("").contains("복사"), "{:?}", app.fileop_msg);
}

#[test]
fn selecting_an_image_in_a_zip_shows_its_preview() {
    let home = temp_dir("zip_prev");
    let z = home.join("img.zip");
    let png = {
        let img = image::RgbaImage::from_pixel(5, 2, image::Rgba([1, 2, 3, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    crate::archive::make_test_zip(&z, &[("p.png", &png)]);
    let (mut app, _ctx) = app(&home);
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    click(&mut app, 0, &crate::archive::join(&z, "p.png"));
    assert!(app.preview.is_image);
    assert_eq!(app.preview.rgba.as_ref().map(|r| (r.0, r.1)), Some((5, 2)));
}

#[test]
fn a_zip_location_survives_save_and_restore_of_tabs() {
    let (home, z) = zip_home("zip_tabs");
    let (mut app, ctx) = app(&home);
    let inside = crate::archive::join(&z, "pics");
    app.tabs[0].open(&mut app.panels[0], inside.clone());
    let text = tabs::serialize(&app.tabs);
    let restored = tabs::parse(&text);
    assert_eq!(restored[0].as_ref().unwrap().dirs[1], inside);
    drop(ctx);
}

fn secret_zip(tag: &str) -> (PathBuf, PathBuf) {
    let home = temp_dir(tag);
    let z = home.join("secret.zip");
    crate::archive::make_test_zip_encrypted(&z, &[("s.txt", b"top secret"), ("d/t.txt", b"tt")], "열쇠1");
    crate::archive::clear_password(&z);
    (home, z)
}

#[test]
fn entering_an_encrypted_archive_asks_for_the_password_and_lists_after_it_is_right() {
    let (home, z) = secret_zip("pw_enter");
    let (mut app, _ctx) = app(&home);
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    assert!(app.panels[0].entries.is_empty());
    assert_eq!(app.panels[0].archive_error.as_deref(), Some(crate::archive::PW_REQUIRED));
    app.check_password_prompt();
    let prompt = app.pw_prompt.as_ref().expect("암호 창이 열려야 한다");
    assert_eq!(prompt.zip, z);
    assert!(!prompt.wrong);

    app.pw_prompt.as_mut().unwrap().input = "틀림".into();
    app.submit_password();
    assert!(app.pw_prompt.is_none());
    app.check_password_prompt();
    assert!(app.pw_prompt.as_ref().expect("다시 묻는다").wrong, "틀렸다고 알려야 한다");

    app.pw_prompt.as_mut().unwrap().input = "열쇠1".into();
    app.submit_password();
    app.check_password_prompt();
    assert!(app.pw_prompt.is_none());
    assert_eq!(app.panels[0].entries.len(), 2);
    assert!(app.panels[0].archive_error.is_none());
    crate::archive::clear_password(&z);
}

#[test]
fn cancelling_the_password_prompt_leaves_the_archive() {
    let (home, z) = secret_zip("pw_cancel");
    let (mut app, _ctx) = app(&home);
    app.panels[0].go_to(&crate::archive::join(&z, ""));
    app.check_password_prompt();
    app.cancel_password();
    assert!(app.pw_prompt.is_none());
    assert_eq!(app.panels[0].current_dir, home);
    app.check_password_prompt();
    assert!(app.pw_prompt.is_none(), "더 이상 묻지 않는다");
}

#[test]
fn extracting_an_encrypted_archive_asks_first_then_extracts_after_the_password() {
    let (home, z) = secret_zip("pw_extract");
    let out = home.join("out");
    fs::create_dir_all(&out).unwrap();
    let (mut app, _ctx) = app(&home);
    app.extract_paths(vec![crate::archive::join(&z, "")], out.clone(), false);
    assert!(app.pw_prompt.is_some(), "암호를 먼저 물어야 한다");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
    app.pw_prompt.as_mut().unwrap().input = "열쇠1".into();
    app.submit_password();
    assert_eq!(fs::read(out.join("secret").join("s.txt")).unwrap(), b"top secret");
    assert!(app.fileop_msg.as_deref().unwrap_or("").contains("압축 풀기"), "{:?}", app.fileop_msg);
    crate::archive::clear_password(&z);
}

#[test]
fn extract_here_puts_a_folder_next_to_the_archive_and_other_panel_uses_that_panels_folder() {
    let (home, z) = zip_home("zip_extract_menu");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    let (mut app, _ctx) = app(&home);
    app.panels[1].go_to(&other);
    assert_eq!(app.extract_dest(0, ExtractTo::Here, &z), Some(home.clone()));
    assert_eq!(app.extract_dest(0, ExtractTo::OtherPanel, &z), Some(other.clone()));
    let inside = crate::archive::join(&z, "pics");
    assert_eq!(app.extract_dest(0, ExtractTo::Here, &inside), Some(home.clone()), "압축 파일이 있는 폴더");
    app.panels[1].go_to(&crate::archive::join(&z, ""));
    assert_eq!(app.extract_dest(0, ExtractTo::OtherPanel, &z), None, "압축 파일 안은 대상이 될 수 없다");
    assert_eq!(app.extract_dest(0, ExtractTo::Named, &z), Some(home.clone()));
    app.extract_paths(vec![crate::archive::join(&z, "")], home.clone(), false);
    assert_eq!(fs::read(home.join("pack").join("a.txt")).unwrap(), b"hello");
    // "현재 폴더에"는 폴더를 만들지 않고, 겹치는 이름은 번호를 붙인다.
    let here = home.join("here");
    fs::create_dir_all(&here).unwrap();
    fs::write(here.join("a.txt"), "mine").unwrap();
    app.extract_paths(vec![crate::archive::join(&z, "")], here.clone(), true);
    assert!(!here.join("pack").exists(), "{:?}", app.fileop_msg);
    assert!(app.index.items().any(|i| i.raw_name() == "a (1).txt"), "바로 푼 것도 검색된다");
    assert_eq!(fs::read(here.join("a.txt")).unwrap(), b"mine");
    assert_eq!(fs::read(here.join("a (1).txt")).unwrap(), b"hello");
}

#[test]
fn a_file_change_refreshes_only_panels_showing_that_folder() {
    let (home, z) = zip_home("watch_refresh");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    let (mut app, _ctx) = app(&home);
    app.panels[1].go_to(&other);
    app.panels[2].go_to(&crate::archive::join(&z, ""));
    let before_other = app.panels[1].entries.len();
    fs::write(home.join("fresh.txt"), b"x").unwrap();
    fs::write(other.join("untouched.txt"), b"x").unwrap();

    let ops = vec![indexer::WatchOp::Add(home.join("fresh.txt"))];
    app.refresh_panels_for(&ops);

    assert!(app.panels[0].entries.iter().any(|e| e.name == "fresh.txt"), "바뀐 폴더를 보는 패널은 갱신");
    assert_eq!(app.panels[1].entries.len(), before_other, "상관없는 폴더는 다시 읽지 않는다");
    assert_eq!(app.panels[2].entries.len(), 2, "압축 파일 안은 건드리지 않는다");
}

fn press(app: &mut App, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
    let ev = egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers };
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        events: vec![ev],
        modifiers,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.handle_shortcuts(ctx));
}

fn kb_home(tag: &str) -> PathBuf {
    let home = temp_dir(tag);
    for n in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        fs::write(home.join(n), n).unwrap();
    }
    fs::create_dir_all(home.join("dir")).unwrap();
    fs::write(home.join("dir").join("inner.txt"), "i").unwrap();
    home
}

#[test]
fn arrow_down_and_up_move_the_selection_and_the_preview_follows() {
    let home = kb_home("kb_arrows");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    press(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE); // dir
    assert_eq!(app.panels[0].selection, vec![home.join("dir")]);
    press(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE); // a.txt
    assert_eq!(app.panels[0].selection, vec![home.join("a.txt")]);
    assert_eq!(app.selected.as_deref(), Some(home.join("a.txt").as_path()), "파일이면 미리보기가 따라온다");
    press(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].selection, vec![home.join("dir")]);
}

#[test]
fn shift_arrow_extends_the_selection_and_home_end_jump() {
    let home = kb_home("kb_shift");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    press(&mut app, &ctx, egui::Key::End, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].selection, vec![home.join("d.txt")]);
    press(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::SHIFT);
    press(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::SHIFT);
    let mut got: Vec<_> = app.panels[0].selection.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    got.sort();
    assert_eq!(got, vec!["b.txt", "c.txt", "d.txt"]);
    press(&mut app, &ctx, egui::Key::Home, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].selection, vec![home.join("dir")]);
}

#[test]
fn enter_opens_a_folder_and_backspace_goes_back_up() {
    let home = kb_home("kb_enter");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    press(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE); // dir
    press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].current_dir, home.join("dir"));
    press(&mut app, &ctx, egui::Key::Backspace, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].current_dir, home);
}

#[test]
fn enter_on_a_zip_opens_it_and_arrows_work_inside_it() {
    let (home, z) = zip_home("kb_zip");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    let zp = home.join("pack.zip");
    app.panels[0].click_select(&zp, false, false);
    press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].current_dir, crate::archive::join(&z, ""));
    press(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE);
    assert_eq!(app.panels[0].selection, vec![crate::archive::join(&z, "pics")]);
}

#[test]
fn ctrl_a_selects_everything_and_ctrl_click_style_toggles_still_work() {
    let home = kb_home("kb_ctrla");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    press(&mut app, &ctx, egui::Key::A, egui::Modifiers::COMMAND);
    assert_eq!(app.panels[0].selection.len(), app.panels[0].entries.len());
    let a = home.join("a.txt");
    app.panels[0].click_select(&a, true, false);
    assert!(!app.panels[0].selection.contains(&a));
}

#[test]
fn arrow_keys_do_nothing_while_the_search_box_has_focus() {
    let home = kb_home("kb_blocked");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    let id = egui::Id::new("search_box_test");
    app.search_box_id = Some(id);
    let mut text = String::new();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut text).id(id)).request_focus();
        });
    });
    assert_eq!(ctx.memory(|m| m.focused()), Some(id), "입력칸에 포커스가 있어야 이 테스트가 의미가 있다");
    press(&mut app, &ctx, egui::Key::ArrowDown, egui::Modifiers::NONE);
    assert!(app.panels[0].selection.is_empty());
}

fn png_file(path: &Path, w: u32, h: u32) {
    image::RgbaImage::from_pixel(w, h, image::Rgba([9, 9, 9, 255])).save(path).unwrap();
}

fn wait_for_preview(app: &mut App, ctx: &egui::Context) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.preview.loading && std::time::Instant::now() < end {
        app.poll_preview(ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_preview_loads_in_the_background_without_blocking_the_click() {
    let home = temp_dir("async_prev");
    png_file(&home.join("one.png"), 7, 3);
    let (mut app, ctx) = app(&home);
    app.async_preview = true;
    app.select_file(home.join("one.png"));
    assert!(app.preview.loading, "클릭 직후에는 불러오는 중");
    assert_eq!(app.selected.as_deref(), Some(home.join("one.png").as_path()));
    wait_for_preview(&mut app, &ctx);
    assert!(!app.preview.loading);
    assert_eq!(app.preview.rgba.as_ref().map(|r| (r.0, r.1)), Some((7, 3)));
}

#[test]
fn only_the_latest_selection_is_shown_when_clicks_come_faster_than_loading() {
    let home = temp_dir("async_latest");
    png_file(&home.join("a.png"), 2, 2);
    png_file(&home.join("b.png"), 5, 5);
    let (mut app, ctx) = app(&home);
    app.async_preview = true;
    app.select_file(home.join("a.png"));
    app.select_file(home.join("b.png"));
    wait_for_preview(&mut app, &ctx);
    assert_eq!(app.preview.path.as_deref(), Some(home.join("b.png").as_path()));
    assert_eq!(app.preview.rgba.as_ref().map(|r| (r.0, r.1)), Some((5, 5)));
}

#[test]
fn the_my_pc_screen_draws_headers_and_drive_rows_without_trouble() {
    let home = temp_dir("mypc_draw");
    let (mut app, ctx) = app(&home);
    for p in app.panels.iter_mut() {
        p.go_to(&my_pc());
    }
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        ..Default::default()
    };
    for _ in 0..3 {
        let _ = ctx.run(input(), |ctx| app.run_frame(ctx));
    }
    assert!(app.panels[0].entries.iter().any(|e| e.is_header()));
}

#[test]
fn edit_commands_behave_the_same_from_the_menu_and_the_context_menu() {
    let home = temp_dir("editcmd");
    fs::write(home.join("a.txt"), "x").unwrap();
    fs::write(home.join("b.txt"), "y").unwrap();
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    assert!(!app.edit_enabled(EditCmd::Copy), "선택이 없으면 복사는 꺼진다");
    assert!(!app.edit_enabled(EditCmd::Delete));
    assert!(app.edit_enabled(EditCmd::Paste));
    assert!(app.edit_enabled(EditCmd::SelectAll));
    app.panels[0].click_select(&home.join("a.txt"), false, false);
    assert!(app.edit_enabled(EditCmd::Copy));
    assert!(app.edit_enabled(EditCmd::Rename));
    app.run_edit(&ctx, EditCmd::Copy);
    assert!(app.clipboard.is_some());
    app.run_edit(&ctx, EditCmd::Rename);
    assert_eq!(app.rename_target, Some(home.join("a.txt")));
    // 일반 삭제는 묻지 않고 휴지통으로 보낸다.
    app.run_edit(&ctx, EditCmd::Delete);
    assert!(app.confirm_delete.is_empty() && !home.join("a.txt").exists());
    fs::write(home.join("a.txt"), "x").unwrap();
    app.panels[0].refresh();
    app.run_edit(&ctx, EditCmd::SelectAll);
    assert_eq!(app.panels[0].selection.len(), 2);
    assert!(app.edit_enabled(EditCmd::Rename), "둘 이상이면 함께 바꾼다");
    app.run_edit(&ctx, EditCmd::Rename);
    assert!(app.batch.is_some());
}

#[test]
fn the_places_list_starts_with_my_pc_then_folders_then_drives() {
    let places = quick_places();
    assert_eq!(places[0].1, my_pc());
    let system = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    assert!(places.iter().any(|(_, p)| *p == system), "{places:?}");
    let docs = places.iter().position(|(n, _)| n == "문서");
    let drive = places.iter().position(|(_, p)| *p == system).unwrap();
    assert!(docs.is_none_or(|d| d < drive), "폴더가 드라이브보다 먼저 나온다");
}

#[test]
fn choosing_a_place_from_the_address_bar_list_navigates_and_closes_it() {
    let home = temp_dir("places");
    let (mut app, _ctx) = app(&home);
    app.open_path_popup(1);
    assert_eq!(app.path_popup.as_ref().map(|p| p.0), Some(1));
    assert!(!app.path_popup.as_ref().unwrap().1.is_empty());
    app.choose_place(1, my_pc());
    assert!(app.panels[1].is_my_pc());
    assert_eq!(app.active_panel, 1);
    assert!(app.path_popup.is_none());
}

#[test]
fn the_menu_bar_popup_and_info_windows_draw_without_trouble() {
    let home = temp_dir("menus");
    let (mut app, ctx) = app(&home);
    app.open_path_popup(0);
    app.show_about = true;
    app.show_help = true;
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        ..Default::default()
    };
    for _ in 0..3 {
        let _ = ctx.run(input(), |ctx| app.run_frame(ctx));
    }
    assert!(app.show_about && app.show_help);
}

#[test]
fn enter_and_double_click_open_a_plain_file_with_its_default_app() {
    let home = kb_home("open_file");
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    app.panels[0].click_select(&home.join("b.txt"), false, false);
    app.panels[0].cursor = Some(home.join("b.txt"));
    press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(app.last_opened, Some(home.join("b.txt")));
    app.last_opened = None;
    app.open_file(home.join("c.txt"));
    assert_eq!(app.last_opened, Some(home.join("c.txt")));
}

#[test]
fn a_file_inside_a_zip_is_extracted_to_a_temp_folder_before_opening() {
    let home = temp_dir("open_zip_file");
    let zip = home.join("a.zip");
    crate::archive::make_test_zip(&zip, &[("dir/hello.txt", b"hello zip")]);
    let (mut app, _ctx) = app(&home);
    app.open_file(crate::archive::join(&zip, "dir/hello.txt"));
    let opened = app.last_opened.clone().expect("열 파일");
    assert_eq!(opened.file_name().unwrap(), "hello.txt");
    assert_eq!(fs::read_to_string(&opened).unwrap(), "hello zip");
    assert!(!opened.starts_with(&home), "원본 폴더를 더럽히지 않는다");
}

fn frames(app: &mut App, ctx: &egui::Context, n: usize) {
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.run_frame(ctx));
    }
}

#[test]
fn a_folder_full_of_pictures_opens_in_thumbnail_view_and_a_text_folder_does_not() {
    let root = temp_dir("auto_thumbs");
    let pics = root.join("pics");
    let docs = root.join("docs");
    fs::create_dir_all(&pics).unwrap();
    fs::create_dir_all(&docs).unwrap();
    for i in 0..5 {
        png_file(&pics.join(format!("p{i}.png")), 40, 30);
        fs::write(docs.join(format!("t{i}.txt")), "x").unwrap();
    }
    let (mut app, ctx) = app(&root);
    app.panels[0].go_to(&pics);
    frames(&mut app, &ctx, 2);
    assert!(app.panels[0].thumbs, "사진 폴더는 썸네일 보기");
    app.panels[0].go_to(&docs);
    frames(&mut app, &ctx, 2);
    assert!(!app.panels[0].thumbs, "문서 폴더는 자세히 보기");
}

#[test]
fn a_view_chosen_by_hand_is_remembered_for_that_folder() {
    let root = temp_dir("remember_view");
    let pics = root.join("pics");
    fs::create_dir_all(&pics).unwrap();
    for i in 0..5 {
        png_file(&pics.join(format!("p{i}.png")), 40, 30);
    }
    let (mut app, ctx) = app(&root);
    app.panels[0].go_to(&pics);
    frames(&mut app, &ctx, 2);
    assert!(app.panels[0].thumbs);
    app.set_thumbs(0, false); // 사용자가 직접 끈다
    app.panels[0].go_to(&root);
    frames(&mut app, &ctx, 2);
    app.panels[0].go_to(&pics);
    frames(&mut app, &ctx, 2);
    assert!(!app.panels[0].thumbs, "직접 끈 폴더는 다시 들어가도 자세히 보기");
}

#[test]
fn view_choices_and_list_size_survive_a_restart() {
    let root = temp_dir("views_saved");
    let pics = root.join("pics");
    fs::create_dir_all(&pics).unwrap();
    for i in 0..5 {
        png_file(&pics.join(format!("p{i}.png")), 20, 20);
    }
    let cache = temp_dir("views_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, root.clone(), cache.clone());
    a.panels[0].go_to(&pics);
    frames(&mut a, &ctx, 2);
    assert!(a.panels[0].thumbs);
    a.set_thumbs(0, false);
    a.row_scale = 1.6;
    frames(&mut a, &ctx, 1);
    std::thread::sleep(std::time::Duration::from_millis(700));
    frames(&mut a, &ctx, 1);
    drop(a);

    let ctx2 = egui::Context::default();
    let mut b = App::with_home(&ctx2, root.clone(), cache);
    assert!((b.row_scale - 1.6).abs() < 0.01, "목록 크기 복원: {}", b.row_scale);
    b.panels[0].go_to(&pics);
    frames(&mut b, &ctx2, 2);
    assert!(!b.panels[0].thumbs, "직접 끈 폴더는 다시 켜도 자세히 보기");
}

#[test]
fn thumbnails_are_requested_only_for_the_rows_on_screen() {
    let root = temp_dir("thumbs_visible");
    for i in 0..300 {
        png_file(&root.join(format!("p{i:03}.png")), 16, 16);
    }
    let (mut app, ctx) = app(&root);
    frames(&mut app, &ctx, 6);
    assert!(app.panels[0].thumbs);
    std::thread::sleep(std::time::Duration::from_millis(300));
    frames(&mut app, &ctx, 3);
    let n = app.thumb_cache.textures.len();
    assert!(n > 0 && n < 100, "화면에 보이는 만큼만 만든다: {n}");
}

#[test]
fn ctrl_wheel_zooms_the_file_list_within_limits() {
    let home = temp_dir("list_zoom");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    let zoom = |z: f32| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        events: vec![egui::Event::Zoom(z)],
        ..Default::default()
    };
    let _ = ctx.run(zoom(1.25), |ctx| app.run_frame(ctx));
    assert!(app.row_scale > 1.2 && app.row_scale < 1.3, "{}", app.row_scale);
    for _ in 0..30 {
        let _ = ctx.run(zoom(1.25), |ctx| app.run_frame(ctx));
    }
    assert!(app.row_scale <= 2.4 + 1e-3, "상한을 넘으면 안 된다: {}", app.row_scale);
    for _ in 0..60 {
        let _ = ctx.run(zoom(0.7), |ctx| app.run_frame(ctx));
    }
    assert!(app.row_scale >= 0.8 - 1e-3, "하한 아래로 내려가면 안 된다: {}", app.row_scale);
}

#[test]
fn clicking_a_column_header_sorts_the_panel() {
    let home = temp_dir("header_sort");
    fs::write(home.join("a.txt"), "aaaaaa").unwrap();
    fs::write(home.join("b.txt"), "b").unwrap();
    let (mut app, ctx) = app(&home);
    app.panels[0].set_sort(crate::panel::SortKey::Size);
    let first = app.panels[0].entries[0].name.clone();
    assert_eq!(first, "b.txt", "작은 것부터");
    app.panels[0].set_sort(crate::panel::SortKey::Size);
    assert_eq!(app.panels[0].entries[0].name, "a.txt", "내림차순");
    // 화면을 그려도 정렬 상태가 유지된다 (머리글이 그려지는 경로).
    for _ in 0..3 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_frame(ctx));
    }
    assert!(!app.panels[0].sort_asc);
}

#[test]
fn the_preview_keeps_the_same_height_while_thumbnails_load() {
    let home = temp_dir("preview_stable");
    for i in 0..12 {
        png_file(&home.join(format!("img{i:02}.png")), 800 + i * 40, 500);
    }
    let (mut app, ctx) = app(&home);
    app.async_preview = false;
    crate::fonts::install(&ctx, &[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist").join("fonts")], "");
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        ..Default::default()
    };
    app.select_in_panel(0, home.join("img00.png"));
    let mut heights = vec![];
    for _ in 0..30 {
        let _ = ctx.run(input(), |ctx| app.run_frame(ctx));
        std::thread::sleep(std::time::Duration::from_millis(15));
        heights.push(app.last_preview_h);
    }
    // 이미지가 한 장 보이는 시점부터 끝까지 높이가 같아야 한다.
    let first = heights.iter().position(|h| *h > 100.0).expect("미리보기가 그려져야 한다");
    let (lo, hi) = heights[first..].iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(hi - lo < 1.0, "높이가 {lo}~{hi}로 흔들린다: {heights:?}");
}

#[test]
fn many_thumbnails_never_make_the_preview_panel_wider_than_the_window() {
    let home = temp_dir("thumb_width");
    for i in 0..60 {
        png_file(&home.join(format!("img{i:02}.png")), 1600, 1000);
    }
    let (mut app, ctx) = app(&home);
    app.async_preview = false;
    crate::fonts::install(&ctx, &[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist").join("fonts")], "");
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        ..Default::default()
    };
    app.panels[0].click_select(&home.join("img00.png"), false, false);
    app.select_in_panel(0, home.join("img00.png"));
    let mut widest = 0.0f32;
    for i in 0..40 {
        if i % 4 == 0 {
            app.browse_to(home.join(format!("img{:02}.png", i % 60)));
        }
        let _ = ctx.run(input(), |ctx| app.run_frame(ctx));
        std::thread::sleep(std::time::Duration::from_millis(15));
        if let Some(st) = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("preview_panel")) {
            widest = widest.max(st.rect.width());
        }
    }
    assert!(widest > 0.0, "미리보기 패널이 그려져야 한다");
    assert!(widest <= 1400.0 * 0.6 + 1.0, "패널 폭 {widest}");
}

fn panel_width(ctx: &egui::Context, id: &str) -> f32 {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(id)).map(|s| s.rect.width()).unwrap_or(0.0)
}

#[test]
fn the_preview_panel_keeps_its_width_from_the_first_frame() {
    let home = temp_dir("width_start");
    fs::write(home.join("e.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);
    frames(&mut app, &ctx, 1);
    let first = panel_width(&ctx, "preview_panel");
    for i in 0..60 {
        frames(&mut app, &ctx, 1);
        assert_eq!(panel_width(&ctx, "preview_panel"), first, "frame {i}");
    }
}

#[test]
fn moving_over_pictures_of_different_sizes_never_changes_the_preview_width() {
    let home = temp_dir("width_arrows");
    for (n, w, h) in [("a.png", 40, 30), ("b.png", 2000, 1200), ("c.png", 120, 900), ("d.png", 900, 100)] {
        png_file(&home.join(n), w, h);
    }
    fs::write(home.join("e.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);
    app.active_panel = 0;
    frames(&mut app, &ctx, 2);
    let first = panel_width(&ctx, "preview_panel");
    for n in ["a.png", "b.png", "c.png", "d.png", "e.txt", "a.png"] {
        app.select_file(home.join(n));
        for i in 0..4 {
            frames(&mut app, &ctx, 1);
            assert_eq!(panel_width(&ctx, "preview_panel"), first, "{n} frame {i}");
        }
        let over = app.last_preview_overflow;
        assert!(over <= 0.5, "{n}: 미리보기 내용이 패널보다 {over}px 넓어 잘린다");
    }
}

#[test]
fn the_bottom_preview_keeps_its_height_while_moving_over_files() {
    let home = temp_dir("height_bottom");
    for (n, w, h) in [("a.png", 40, 30), ("b.png", 2000, 1200), ("c.png", 120, 900)] {
        png_file(&home.join(n), w, h);
    }
    fs::write(home.join("e.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);
    app.preview_pos = PreviewPos::Bottom;
    let height = |ctx: &egui::Context| {
        egui::containers::panel::PanelState::load(ctx, egui::Id::new("preview_bottom")).map(|s| s.rect.height())
    };
    frames(&mut app, &ctx, 2);
    let first = height(&ctx);
    for n in ["a.png", "b.png", "e.txt", "c.png"] {
        app.select_file(home.join(n));
        for i in 0..4 {
            frames(&mut app, &ctx, 1);
            assert_eq!(height(&ctx), first, "{n} frame {i}");
        }
    }
}

#[test]
fn the_sort_order_of_each_panel_survives_a_restart() {
    let root = temp_dir("sort_saved");
    fs::write(root.join("a.txt"), "1").unwrap();
    fs::write(root.join("b.txt"), "1234567").unwrap();
    let cache = temp_dir("sort_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, root.clone(), cache.clone());
    a.panels[1].go_to(&root);
    a.panels[1].set_sort(crate::panel::SortKey::Size);
    a.panels[1].set_sort(crate::panel::SortKey::Size);
    frames(&mut a, &ctx, 1);
    std::thread::sleep(std::time::Duration::from_millis(700));
    frames(&mut a, &ctx, 1);
    drop(a);

    let ctx2 = egui::Context::default();
    let mut b = App::with_home(&ctx2, root.clone(), cache);
    assert_eq!(b.panels[1].sort_key, crate::panel::SortKey::Size);
    assert!(!b.panels[1].sort_asc);
    assert_eq!(b.panels[0].sort_key, crate::panel::SortKey::Name, "다른 패널은 그대로");
    b.panels[1].go_to(&root);
    assert_eq!(b.panels[1].entries[0].name, "b.txt", "큰 파일이 먼저");
}

#[test]
fn a_wildcard_search_finds_files_by_extension() {
    let home = temp_dir("wild");
    let (mut app, _ctx) = app(&home);
    app.index = [home.join("증명.PDF"), home.join("pdf.txt"), home.join("b.pdf")].into_iter().collect();
    app.query = "*.pdf".into();
    app.recompute_search();
    assert_eq!(app.cached_results, vec![home.join("증명.PDF"), home.join("b.pdf")]);
}

#[test]
fn favorite_folders_can_be_added_removed_and_are_kept() {
    let root = temp_dir("fav");
    let cache = temp_dir("fav_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, root.clone(), cache.clone());
    a.add_favorite(root.join("x"));
    a.add_favorite(root.join("y"));
    a.add_favorite(root.join("x"));
    a.add_favorite(crate::panel::my_pc());
    assert_eq!(a.favorites, vec![root.join("x"), root.join("y")]);
    a.remove_favorite(&root.join("x"));
    drop(a);
    let ctx2 = egui::Context::default();
    let b = App::with_home(&ctx2, root.clone(), cache);
    assert_eq!(b.favorites, vec![root.join("y")]);
}

#[test]
fn the_place_list_opens_only_from_its_button() {
    let home = temp_dir("popup");
    let (mut app, ctx) = app(&home);
    frames(&mut app, &ctx, 2);
    let id = app.path_box_ids[0].unwrap();
    ctx.memory_mut(|m| m.request_focus(id));
    frames(&mut app, &ctx, 2);
    assert!(app.path_popup.is_none(), "주소창을 눌러도 목록은 열리지 않는다");
    app.toggle_path_popup(0);
    frames(&mut app, &ctx, 2);
    assert!(app.path_popup.is_some());
    app.toggle_path_popup(0);
    assert!(app.path_popup.is_none());
}

#[test]
fn a_large_picture_is_fitted_into_the_preview_and_a_small_one_is_not_enlarged() {
    let home = temp_dir("fit");
    png_file(&home.join("big.png"), 2000, 1200);
    png_file(&home.join("small.png"), 40, 30);
    let (mut app, ctx) = app(&home);
    app.select_file(home.join("big.png"));
    frames(&mut app, &ctx, 4);
    let w = panel_width(&ctx, "preview_panel");
    // 큰 그림은 미리보기용으로 줄여 읽으므로, 실제로 그린 크기는 읽은 크기 × 배율이다.
    let (iw, ih) = app.preview.rgba.as_ref().map(|(w, h, _)| (*w as f32, *h as f32)).unwrap();
    assert!(iw * app.shown_scale <= w, "폭 {w}, 배율 {}", app.shown_scale);
    assert!(app.shown_scale > 0.1);
    assert!(app.texture.is_some(), "그림은 화면에 올라가 있고");
    assert!(app.preview.rgba.as_ref().is_some_and(|r| r.2.is_empty()), "올린 픽셀은 따로 들고 있지 않는다");
    app.select_file(home.join("small.png"));
    frames(&mut app, &ctx, 3);
    assert_eq!(app.shown_scale, 1.0);
    app.preview_pos = PreviewPos::Bottom;
    app.select_file(home.join("big.png"));
    frames(&mut app, &ctx, 4);
    let h = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("preview_bottom")).unwrap().rect.height();
    assert!(ih * app.shown_scale <= h, "아래 미리보기 높이 {h}, 배율 {}", app.shown_scale);
}

#[test]
fn zooming_leaves_fit_mode_and_the_next_file_is_fitted_again() {
    let home = temp_dir("zoomfit");
    png_file(&home.join("big.png"), 2000, 1200);
    png_file(&home.join("big2.png"), 1800, 900);
    let (mut app, ctx) = app(&home);
    app.select_file(home.join("big.png"));
    frames(&mut app, &ctx, 3);
    let fitted = app.shown_scale;
    app.zoom_step(1.25);
    frames(&mut app, &ctx, 2);
    assert!(!app.fit);
    assert!((app.shown_scale - fitted * 1.25).abs() < 0.001, "{} {fitted}", app.shown_scale);
    app.select_file(home.join("big2.png"));
    assert!(app.fit);
}

#[test]
fn details_stay_folded_until_asked_and_pinning_is_remembered() {
    let root = temp_dir("info");
    png_file(&root.join("a.png"), 20, 20);
    png_file(&root.join("b.png"), 20, 20);
    let cache = temp_dir("info_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, root.clone(), cache.clone());
    a.select_file(root.join("a.png"));
    assert!(!a.info_open);
    a.toggle_info();
    assert!(a.info_open);
    a.select_file(root.join("b.png"));
    assert!(!a.info_open, "고정하지 않으면 다음 파일에서 접힌다");
    a.toggle_info();
    a.set_info_pinned(true);
    a.select_file(root.join("a.png"));
    assert!(a.info_open);
    frames(&mut a, &ctx, 3);
    drop(a);
    let ctx2 = egui::Context::default();
    let b = App::with_home(&ctx2, root.clone(), cache);
    assert!(b.info_pinned && b.info_open);
}

fn type_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, modifiers: egui::Modifiers) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        events,
        modifiers,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.run_frame(ctx));
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers }
}

#[test]
fn ctrl_f_opens_the_quick_search_arrows_choose_and_enter_jumps_to_the_folder() {
    let home = temp_dir("quick");
    let sub = home.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("note1.txt"), "1").unwrap();
    fs::write(sub.join("note2.txt"), "2").unwrap();
    let (mut app, ctx) = app(&home);
    wait_for_index(&mut app);
    app.index = [sub.join("note1.txt"), sub.join("note2.txt")].into_iter().collect();
    app.active_panel = 1;
    frames(&mut app, &ctx, 2);
    let cmd = egui::Modifiers::COMMAND;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::F, cmd)], cmd);
    frames(&mut app, &ctx, 2);
    assert!(app.search_open);
    type_frame(&mut app, &ctx, vec![egui::Event::Text("note".into())], egui::Modifiers::NONE);
    frames(&mut app, &ctx, 1);
    assert_eq!(app.query, "note");
    let none = egui::Modifiers::NONE;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::ArrowDown, none)], none);
    assert_eq!(app.search_sel, 1);
    assert_eq!(app.selected, Some(sub.join("note2.txt")), "고른 결과가 미리보기에 뜬다");
    assert_eq!(app.panels[1].current_dir, home, "고르는 동안 패널은 그대로");
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::Enter, none)], none);
    frames(&mut app, &ctx, 1);
    assert!(!app.search_open);
    assert_eq!(app.panels[1].current_dir, sub, "사용 중인 패널이 이동한다");
    assert_eq!(app.selection_paths(), vec![sub.join("note2.txt")]);
}

#[test]
fn escape_closes_the_quick_search_and_the_panels_keep_their_height() {
    let home = temp_dir("quick_esc");
    for i in 0..50 {
        fs::write(home.join(format!("x{i}.txt")), "").unwrap();
    }
    let (mut app, ctx) = app(&home);
    wait_for_index(&mut app);
    app.index = (0..50).map(|i| home.join(format!("x{i}.txt"))).collect();
    frames(&mut app, &ctx, 3);
    let before = app.view_h[0];
    let cmd = egui::Modifiers::COMMAND;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::F, cmd)], cmd);
    frames(&mut app, &ctx, 1);
    type_frame(&mut app, &ctx, vec![egui::Event::Text("x".into())], egui::Modifiers::NONE);
    frames(&mut app, &ctx, 3);
    assert!(app.search_open && !app.cached_results.is_empty(), "open={} q={:?} n={} index={}", app.search_open, app.query, app.cached_results.len(), app.index.len());
    assert_eq!(app.view_h[0], before, "결과는 겹쳐 뜨고 패널을 밀지 않는다");
    let none = egui::Modifiers::NONE;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::Escape, none)], none);
    frames(&mut app, &ctx, 1);
    assert!(!app.search_open);
}

/// 색인 스레드는 순위를 낮춰 돌아서, 시험이 한꺼번에 돌면 몇 초 이상 밀린다. 끝나면 바로 나간다.
fn wait_for_index(app: &mut App) {
    let started = std::time::Instant::now();
    while !app.indexing_done && started.elapsed().as_secs() < 60 {
        app.drain_index();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.indexing_done, "색인이 끝나지 않음: {:?}", started.elapsed());
    if started.elapsed().as_secs() >= 5 {
        println!("SLOW_INDEX {:?}", started.elapsed());
    }
}

fn find_home(tag: &str) -> PathBuf {
    let home = temp_dir(tag);
    let sub = home.join("deep");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("small.txt"), "1").unwrap();
    fs::write(sub.join("large.txt"), "1234567890").unwrap();
    fs::write(sub.join("other.log"), "1").unwrap();
    home
}

#[test]
fn ctrl_shift_f_opens_the_search_window_which_finds_and_sorts() {
    let home = find_home("findwin");
    let (mut app, ctx) = app(&home);
    wait_for_index(&mut app);
    frames(&mut app, &ctx, 2);
    let m = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::F, m)], m);
    frames(&mut app, &ctx, 2);
    assert!(app.find.open);
    app.find.query = "*.txt".into();
    frames(&mut app, &ctx, 2);
    assert_eq!(app.find.results.len(), 2);
    app.set_find_sort(crate::panel::SortKey::Size);
    app.set_find_sort(crate::panel::SortKey::Size);
    let names: Vec<String> = app.find.results.iter().map(|r| r.0.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["large.txt", "small.txt"]);
    assert_eq!(app.find.results[0].1, 10);
}

#[test]
fn the_search_window_jumps_the_explorer_to_the_found_file_and_stays_open() {
    let home = find_home("findjump");
    let (mut app, ctx) = app(&home);
    wait_for_index(&mut app);
    app.active_panel = 1;
    app.open_find();
    app.find.query = "large".into();
    app.refresh_find();
    frames(&mut app, &ctx, 2);
    app.find_jump(&ctx, 0);
    assert_eq!(app.panels[1].current_dir, home.join("deep"));
    assert_eq!(app.selection_paths(), vec![home.join("deep").join("large.txt")]);
    assert!(app.find.open);
    let none = egui::Modifiers::NONE;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::Escape, none)], none);
    frames(&mut app, &ctx, 1);
    assert!(!app.find.open);
}

#[test]
fn an_extra_drive_can_be_added_to_the_search_index_and_is_remembered() {
    let home = temp_dir("drv_home");
    let drive = temp_dir("drv_extra");
    fs::create_dir_all(drive.join("docs")).unwrap();
    fs::write(drive.join("docs").join("far_away.txt"), "x").unwrap();
    for skipped in ["Windows", "$Recycle.Bin"] {
        fs::create_dir_all(drive.join(skipped)).unwrap();
        fs::write(drive.join(skipped).join("far_hidden.txt"), "x").unwrap();
    }
    let cache = temp_dir("drv_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, home.clone(), cache.clone());
    a.set_index_drive(drive.clone(), true);
    wait_for_index(&mut a);
    a.query = "far_".into();
    a.recompute_search();
    assert_eq!(a.cached_results, vec![drive.join("docs").join("far_away.txt")]);
    drop(a);

    let ctx2 = egui::Context::default();
    let mut b = App::with_home(&ctx2, home.clone(), cache);
    assert_eq!(b.index_drives, vec![drive.clone()]);
    wait_for_index(&mut b);
    b.set_index_drive(drive.clone(), false);
    wait_for_index(&mut b);
    assert!(!b.index.paths().iter().any(|p| p.starts_with(&drive)), "뺀 드라이브는 색인에서 사라진다");
}

#[cfg(windows)]
#[test]
fn hidden_and_system_files_are_left_out_until_asked_for() {
    let home = temp_dir("hidden");
    fs::write(home.join("seen.txt"), "1").unwrap();
    fs::write(home.join("secret.txt"), "1").unwrap();
    fs::create_dir_all(home.join("sys")).unwrap();
    for (flag, name) in [("+h", "secret.txt"), ("+s", "sys")] {
        let ok = std::process::Command::new("attrib").arg(flag).arg(home.join(name)).status().unwrap();
        assert!(ok.success());
    }
    let names = |a: &App| a.panels[0].entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    let cache = temp_dir("hidden_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, home.clone(), cache.clone());
    a.panels[0].go_to(&home);
    assert_eq!(names(&a), vec!["seen.txt"]);
    a.set_show_hidden(true);
    assert_eq!(names(&a), vec!["sys", "secret.txt", "seen.txt"]);
    drop(a);
    let ctx2 = egui::Context::default();
    let mut b = App::with_home(&ctx2, home.clone(), cache);
    b.panels[0].go_to(&home);
    assert_eq!(names(&b).len(), 3, "보기 선택은 다시 켜도 유지");
}

#[test]
fn moving_to_a_folder_does_not_leave_the_previewed_picture_highlighted() {
    let home = temp_dir("double_sel");
    fs::create_dir_all(home.join("folder")).unwrap();
    png_file(&home.join("me.png"), 8, 8);
    let (mut app, _ctx) = app(&home);
    click(&mut app, 0, &home.join("me.png"));
    assert!(app.row_highlighted(0, &home.join("me.png")));
    app.panels[0].click_select(&home.join("folder"), false, false);
    assert!(app.row_highlighted(0, &home.join("folder")));
    assert!(!app.row_highlighted(0, &home.join("me.png")), "선택은 한 곳만 보인다");
    // 고른 것이 없는 상태에서는 미리보기 중인 파일을 알려 준다.
    app.panels[0].clear_selection();
    assert!(app.row_highlighted(0, &home.join("me.png")));
}

#[test]
fn excluded_folders_drop_out_of_search_and_stay_out_after_restart() {
    let home = temp_dir("excl");
    for d in ["keep", "Skip", "full"] {
        fs::create_dir_all(home.join(d)).unwrap();
        fs::write(home.join(d).join("zz_note.txt"), "x").unwrap();
    }
    let cache = temp_dir("excl_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut a = App::with_home(&ctx, home.clone(), cache.clone());
    wait_for_index(&mut a);
    a.query = "zz_note".into();
    a.recompute_search();
    assert_eq!(a.cached_results.len(), 3);
    a.set_excluded("skip", true);
    a.set_excluded(&home.join("full").to_string_lossy(), true);
    assert_eq!(a.cached_results, vec![home.join("keep").join("zz_note.txt")], "바로 빠진다");
    drop(a);
    let ctx2 = egui::Context::default();
    let mut b = App::with_home(&ctx2, home.clone(), cache);
    wait_for_index(&mut b);
    b.query = "zz_note".into();
    b.recompute_search();
    assert_eq!(b.cached_results, vec![home.join("keep").join("zz_note.txt")]);
    b.set_excluded("skip", false);
    wait_for_index(&mut b);
    b.recompute_search();
    assert_eq!(b.cached_results.len(), 2, "다시 넣으면 다시 색인한다");
}

#[test]
fn the_settings_window_draws_every_section() {
    let home = temp_dir("settings_win");
    let (mut app, ctx) = app(&home);
    app.show_settings = true;
    app.set_excluded("tmpdir", true);
    frames(&mut app, &ctx, 3);
    assert!(app.show_settings);
}

#[test]
fn a_picture_with_the_wrong_extension_still_previews() {
    let home = temp_dir("wrong_ext");
    let real = home.join("real.png");
    png_file(&real, 8, 8);
    let fake = home.join("red.bmp");
    fs::rename(&real, &fake).unwrap();
    let data = crate::preview::load_preview(&fake);
    assert_eq!(data.error, None);
    assert!(data.rgba.is_some());
    assert!(crate::preview::open_scaled(&fake, 96).is_ok());
}

#[test]
fn choosing_a_folder_clears_the_previous_picture_from_the_preview() {
    let home = temp_dir("stale_click");
    fs::create_dir_all(home.join("folder")).unwrap();
    png_file(&home.join("me.png"), 8, 8);
    let (mut app, ctx) = app(&home);
    app.panels[0].go_to(&home);
    app.active_panel = 0;
    frames(&mut app, &ctx, 2);
    // 키보드 커서를 파일에서 폴더로 옮긴다.
    app.select_in_panel(0, home.join("me.png"));
    app.panels[0].click_select(&home.join("me.png"), false, false);
    assert!(app.selected.is_some());
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::ArrowUp, egui::Modifiers::NONE)], egui::Modifiers::NONE);
    assert_eq!(app.panels[0].selection, vec![home.join("folder")]);
    assert_eq!(app.selected, None);
    assert!(app.preview.path.is_none());
}

#[test]
fn leaving_the_folder_clears_the_preview() {
    let home = temp_dir("stale_nav");
    let pics = home.join("pics");
    fs::create_dir_all(&pics).unwrap();
    png_file(&pics.join("me.png"), 8, 8);
    let (mut app, ctx) = app(&home);
    app.panels[0].go_to(&pics);
    app.panels[1].go_to(&home);
    frames(&mut app, &ctx, 2);
    app.select_in_panel(0, pics.join("me.png"));
    frames(&mut app, &ctx, 2);
    assert!(app.preview.path.is_some(), "폴더에 머무는 동안에는 남는다");
    app.panels[0].go_up();
    frames(&mut app, &ctx, 2);
    assert_eq!(app.selected, None);
    assert!(app.preview.path.is_none());
}

fn screen_text(app: &mut App, ctx: &egui::Context) -> String {
    fn walk(shape: &egui::Shape, out: &mut String) {
        match shape {
            egui::Shape::Text(t) => {
                out.push_str(t.galley.text());
                out.push('\n');
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    // 새 창은 첫 프레임에 크기만 재므로 몇 번 돌린다.
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
            ..Default::default()
        };
        let full = ctx.run(input, |ctx| app.run_frame(ctx));
        out.clear();
        full.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    }
    out
}

#[test]
fn the_about_window_offers_the_version_history() {
    let home = temp_dir("history");
    let (mut app, ctx) = app(&home);
    app.show_about = true;
    let closed = screen_text(&mut app, &ctx);
    assert!(closed.contains("버전 기록 보기"), "{closed}");
    assert!(closed.contains("Commons Clause"), "라이선스 표시");
    assert!(!closed.contains("0.6.0 ("));
    app.show_history = true;
    let open = screen_text(&mut app, &ctx);
    assert!(open.contains(&format!("{} (", env!("CARGO_PKG_VERSION"))), "맨 위는 지금 버전: {open}");
    // 아래쪽 옛 기록은 스크롤해야 그려지므로 파일에서 확인한다.
    assert!(include_str!("../CHANGELOG.md").contains("## 0.1.0"));
}

#[test]
fn the_settings_window_has_a_sidebar_of_pages() {
    let home = temp_dir("settings_pages");
    let (mut app, ctx) = app(&home);
    app.show_settings = true;
    let general = screen_text(&mut app, &ctx);
    for name in ["일반", "모양", "탐색", "검색", "단축키", "화면 분할"] {
        assert!(general.contains(name), "{name}: {general}");
    }
    for (tab, expected) in [
        (SettingsTab::Look, "테마"),
        (SettingsTab::Browse, "숨김·시스템 파일 보기"),
        (SettingsTab::Search, "검색에서 뺄 폴더"),
        (SettingsTab::Keys, "Ctrl+Shift+F"),
    ] {
        app.settings_tab = tab;
        let page = screen_text(&mut app, &ctx);
        assert!(page.contains(expected), "{expected}: {page}");
    }
}

#[test]
fn a_settings_page_can_be_reset_to_its_defaults() {
    let home = temp_dir("settings_reset");
    let (mut app, ctx) = app(&home);
    app.set_panel_count(3);
    app.set_preview_pos(PreviewPos::Off);
    app.set_show_hidden(true);
    app.reset_settings_page(&ctx, SettingsTab::General);
    assert_eq!(app.panel_count, 2);
    assert!(app.preview_pos == PreviewPos::Right);
    assert!(app.show_hidden, "다른 페이지의 설정은 그대로");
    app.reset_settings_page(&ctx, SettingsTab::Browse);
    assert!(!app.show_hidden);
}

#[test]
fn ctrl_f_opens_the_quick_search() {
    let home = temp_dir("ctrl_f");
    let (mut app, ctx) = app(&home);
    let cmd = egui::Modifiers::COMMAND;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::F, cmd)], cmd);
    assert!(app.search_open);
    assert!(!app.find.open, "Ctrl+F는 검색 창을 열지 않는다");
}

#[test]
fn a_shortcut_can_be_changed_in_settings_and_is_remembered() {
    let home = temp_dir("rebind");
    let (mut app, ctx) = app(&home);
    app.capturing = Some(keymap::Cmd::NewTab);
    let both = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::N, both)], both);
    assert_eq!(app.capturing, None);
    assert_eq!(app.keys.label(keymap::Cmd::NewTab), "Ctrl+Shift+N");
    let tabs = app.tabs[0].dirs.len();
    type_frame(&mut app, &ctx, vec![key_event(egui::Key::N, both)], both);
    assert_eq!(app.tabs[0].dirs.len(), tabs + 1);
    let ctx2 = egui::Context::default();
    let again = App::with_home(&ctx2, home.clone(), app.cache_file.clone());
    assert_eq!(again.keys.label(keymap::Cmd::NewTab), "Ctrl+Shift+N");
}

#[test]
fn the_language_setting_switches_text_and_is_remembered() {
    let home = temp_dir("language");
    let cache = temp_dir("language_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());

    app.set_language("en");
    assert_eq!(display_path(&my_pc()), "This PC");
    crate::lang::set_english(false);
    let _again = App::with_home(&ctx, home, cache);
    assert!(crate::lang::english(), "다시 시작해도 영어");

    app.set_language("ko");
    assert_eq!(display_path(&my_pc()), "내 PC");
}

#[test]
fn striped_rows_never_hide_the_names_under_them() {
    let ctx = egui::Context::default();
    apply_style(&ctx);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        assert!(ctx.style_of(theme).visuals.faint_bg_color.a() < 128, "{theme:?}: 줄무늬는 이름 위에 덧칠하므로 비쳐야 한다");
    }
}

#[test]
fn the_tray_settings_are_remembered_and_tray_exit_really_quits() {
    let home = temp_dir("tray");
    let cache = temp_dir("tray_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());

    app.set_tray(&ctx, true);
    app.set_hotkey(&ctx, tray::Hotkey::CtrlAltSpace);
    let again = App::with_home(&ctx, home, cache);
    assert!(again.tray_enabled && again.hotkey == tray::Hotkey::CtrlAltSpace, "다시 켜도 유지");

    app.tray_event(&ctx, tray::Event::Quit);
    assert!(app.quitting);
}

#[test]
fn the_tray_hotkey_shows_only_search_and_jumping_brings_back_the_explorer() {
    let home = temp_dir("search_only");
    fs::write(home.join("found.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);

    app.tray_event(&ctx, tray::Event::Search { was_hidden: true });
    assert!(app.search_only && app.find.open);

    app.find.results = vec![(home.join("found.txt"), 1, 0)];
    app.find_jump(&ctx, 0);
    assert!(!app.search_only, "폴더로 가면 탐색기 화면");

    app.find.open = false;
    app.tray_event(&ctx, tray::Event::Search { was_hidden: false });
    assert!(!app.search_only && app.find.open, "창이 떠 있으면 검색 창만 연다");
}

#[test]
fn starting_with_windows_also_turns_the_tray_on() {
    let home = temp_dir("autostart");
    let (mut app, ctx) = app(&home);

    app.set_autostart(&ctx, true);
    assert!(tray::autostart_enabled() && app.tray_enabled);
    app.set_tray(&ctx, false);
    assert!(!tray::autostart_enabled(), "트레이를 끄면 숨어서 시작하지 않는다");
}

#[test]
fn the_off_screen_place_used_while_starting_in_the_tray_is_never_remembered() {
    let home = temp_dir("offscreen");
    let (mut app, ctx) = app(&home);
    app.win_normal = None;
    let rect = egui::Rect::from_min_size(egui::pos2(-26214.0, -26214.0), egui::vec2(1500.0, 864.0));
    let mut input = egui::RawInput::default();
    let view = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    view.inner_rect = Some(rect);
    view.outer_rect = Some(rect);
    let _ = ctx.run(input, |ctx| app.save_window_state(ctx));
    assert_eq!(app.win_normal, None);
}

#[test]
fn the_size_of_the_search_window_never_replaces_the_explorer_size() {
    let home = temp_dir("search_size");
    let (mut app, ctx) = app(&home);
    let explorer = winstate::WindowState { pos: Some((100.0, 80.0)), size: (1500.0, 900.0), maximized: false };
    app.win_normal = Some(explorer);

    app.tray_event(&ctx, tray::Event::Search { was_hidden: true });
    app.hide_to_tray(&ctx);
    // 숨은 뒤에도 창은 검색 창 크기 그대로다.
    let rect = egui::Rect::from_min_size(egui::pos2(248.0, 112.0), egui::vec2(1040.0, 640.0));
    let mut input = egui::RawInput::default();
    let view = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    view.inner_rect = Some(rect);
    view.outer_rect = Some(rect);
    let _ = ctx.run(input, |ctx| app.save_window_state(ctx));
    assert_eq!(app.win_normal, Some(explorer));
}

#[test]
fn indexing_does_not_redraw_the_screen_nonstop() {
    let home = temp_dir("repaint");
    let (mut app, ctx) = app(&home);
    // 끝나지 않는 색인.
    let (_tx, rx) = std::sync::mpsc::channel();
    app.index_rx = rx;
    app.indexing_done = false;
    let mut delay = std::time::Duration::ZERO;
    for _ in 0..5 {
        let out = ctx.run(egui::RawInput::default(), |ctx| app.run_frame(ctx));
        delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    }
    assert!(delay >= std::time::Duration::from_millis(50), "{delay:?}");
}

#[test]
fn turning_the_index_off_empties_it_keeps_the_cache_and_is_remembered() {
    let home = temp_dir("index_off");
    fs::write(home.join("needle.txt"), "x").unwrap();
    let cache = temp_dir("index_off_cache").join("index.txt");
    fs::write(&cache, format!("QH_INDEX_V1\n{}\n1\t1\t0\t{}\n", home.display(), home.join("needle.txt").display())).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());
    assert_eq!(app.index.len(), 1);

    app.set_index_on(false);
    assert!(app.index.is_empty() && app.indexing_done);
    app.update_index_add(&home.join("needle.txt"));
    app.reindex();
    app.save_index_cache(true);
    assert!(app.index.is_empty(), "꺼져 있으면 아무것도 넣지 않는다");
    assert!(fs::read_to_string(&cache).unwrap().contains("needle.txt"), "캐시를 빈 것으로 덮지 않는다");

    let again = App::with_home(&ctx, home.clone(), cache);
    assert!(!again.index_on && again.index.is_empty(), "다시 켜도 꺼진 상태");
}

#[test]
fn turning_the_index_on_again_searches_again() {
    let home = temp_dir("index_on");
    fs::write(home.join("needle.txt"), "x").unwrap();
    let (mut app, _ctx) = app(&home);
    app.set_index_on(false);
    app.set_index_on(true);
    wait_for_index(&mut app);
    app.find.query = "needle".into();
    app.refresh_find();
    assert_eq!(app.find.results.len(), 1);
}

#[test]
fn the_memory_saving_graphics_choice_is_remembered_and_reset_with_the_page() {
    let home = temp_dir("vulkan_setting");
    let cache = temp_dir("vulkan_setting_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());
    assert!(app.vulkan, "고른 적이 없으면 켜져 있다");
    app.set_vulkan(false);
    assert!(!graphics::wanted(cache.parent().unwrap()));
    app.set_vulkan(true);
    assert!(graphics::wanted(cache.parent().unwrap()));
    let mut again = App::with_home(&ctx, home, cache.clone());
    assert!(again.vulkan);
    again.set_vulkan(false);
    again.reset_settings_page(&ctx, SettingsTab::General);
    assert!(again.vulkan && graphics::wanted(cache.parent().unwrap()), "초기값은 켜짐");
}

#[test]
fn program_information_lives_in_help_and_not_in_settings() {
    let home = temp_dir("about_place");
    let (mut app, ctx) = app(&home);
    app.show_settings = true;
    let settings = screen_text(&mut app, &ctx);
    assert!(!settings.contains("정보") && !settings.contains("버전 기록"), "{settings}");
    app.show_settings = false;
    app.show_about = true;
    let about = screen_text(&mut app, &ctx);
    assert!(about.contains("GitHub") && about.contains("버전 기록 보기"), "{about}");
    assert!(!about.contains("업데이트 확인"), "업데이트는 따로 둔 창에서: {about}");
}

#[test]
fn the_update_window_compares_the_installed_and_published_versions() {
    let home = temp_dir("update_state");
    let (mut app, ctx) = app(&home);
    assert!(matches!(app.update, update::Flow::Idle), "열기 전에는 묻지 않는다");
    app.show_update = true;
    let here = env!("CARGO_PKG_VERSION");
    for (flow, expected) in [
        (update::Flow::Done(update::Status::Newer("9.9.9".to_string())), vec!["9.9.9", "지금 업데이트", "새 버전이 있습니다"]),
        (update::Flow::Done(update::Status::Latest("0.0.7".to_string())), vec!["최신 버전입니다", "0.0.7"]),
        (update::Flow::Done(update::Status::Failed), vec!["확인하지 못했습니다", "다시 확인"]),
        (update::Flow::Installed(Ok(())), vec!["설치했습니다", "지금 다시 시작"]),
        (update::Flow::Installed(Err("no space".to_string())), vec!["설치하지 못했습니다", "no space"]),
    ] {
        app.update = flow;
        let text = screen_text(&mut app, &ctx);
        assert!(text.contains(here), "{text}");
        for part in expected {
            assert!(text.contains(part), "{part}: {text}");
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    app.update = update::Flow::Checking(rx);
    assert!(screen_text(&mut app, &ctx).contains("확인 중"));
    tx.send(update::Status::Latest("0.0.7".to_string())).unwrap();
    assert!(screen_text(&mut app, &ctx).contains("최신 버전입니다"));
}

#[test]
fn the_guide_has_a_page_with_a_picture_for_each_topic() {
    let home = temp_dir("guide_pages");
    let (mut app, ctx) = app(&home);
    app.show_help = true;
    let first = screen_text(&mut app, &ctx);
    for topic in ["시작하기", "탭과 화면 분할", "파일 작업", "검색", "압축 파일", "트레이와 업데이트"] {
        assert!(first.contains(topic), "{topic}: {first}");
    }
    for (page, expected) in [
        (0, "미리보기"),
        (1, "Ctrl+Tab"),
        (2, "Ctrl+C"),
        (3, "ext:jpg"),
        (4, "7z"),
        (5, "Ctrl+Alt+F"),
    ] {
        app.help_page = page;
        let text = screen_text(&mut app, &ctx);
        assert!(text.contains(expected), "{page} {expected}: {text}");
    }
    app.help_page = 99;
    assert!(screen_text(&mut app, &ctx).contains("시작하기"), "없는 쪽 번호는 첫 쪽");
    assert!(!app.help_images.is_empty(), "그림을 읽어 두었다");
    // 창이 내용 전체를 감싼다.
    app.help_page = 0;
    screen_text(&mut app, &ctx);
    let window = ctx.memory(|m| m.area_rect(egui::Id::new("help_window"))).unwrap();
    assert!(window.width() > 600.0 && window.height() > 400.0, "{window:?}");
}

#[test]
fn every_guide_picture_can_be_read() {
    for (name, bytes) in crate::app::help::PICTURES {
        let image = image::load_from_memory(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(image.width() >= 600 && image.height() >= 500, "{name}");
    }
}

/// 화면에서 `name` 글자를 찾아 오른쪽 클릭하고, 그 뒤에 보이는 글자를 돌려준다. `None`이면 빈 곳.
fn right_click(app: &mut App, ctx: &egui::Context, name: Option<&str>) -> Vec<String> {
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.run_frame(ctx));
        out.shapes.iter().filter_map(|s| match &s.shape { egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)), _ => None }).collect()
    }
    for _ in 0..3 {
        frame(app, ctx, vec![]);
    }
    let at = match name {
        Some(name) => frame(app, ctx, vec![]).iter().find(|(t, _)| t == name).expect("row").1 + egui::vec2(5.0, 5.0),
        None => app.panel_rects[0].center_bottom() - egui::vec2(0.0, 60.0),
    };
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
    frame(app, ctx, vec![egui::Event::PointerMoved(at), button(true)]);
    frame(app, ctx, vec![button(false)]);
    frame(app, ctx, vec![]);
    frame(app, ctx, vec![]).into_iter().map(|t| t.0).collect()
}

fn has(texts: &[String], label: &str) -> bool {
    texts.iter().any(|t| t == label)
}

#[test]
fn right_click_on_a_file_offers_the_explorer_basics() {
    let home = kb_home("menu_file");
    let (mut app, ctx) = app(&home);
    let menu = right_click(&mut app, &ctx, Some("b.txt"));
    for label in ["열기", "연결 프로그램", "탐색기에서 보기", "복사    Ctrl+C", "잘라내기    Ctrl+X", "붙여넣기    Ctrl+V", "경로 복사", "바로가기 만들기", "zip으로 압축", "이름 변경    F2", "삭제    Delete", "속성", "Windows 메뉴 더 보기"] {
        assert!(has(&menu, label), "{label}: {menu:?}");
    }
    assert!(!has(&menu, "새 탭에서 열기"), "파일은 탭으로 열지 않는다");
    assert_eq!(app.panels[0].selection, vec![home.join("b.txt")]);
}

#[test]
fn right_click_on_a_folder_offers_a_new_tab() {
    let home = kb_home("menu_dir");
    std::fs::create_dir_all(home.join("zzdir")).unwrap();
    let (mut app, ctx) = app(&home);
    let menu = right_click(&mut app, &ctx, Some("zzdir"));
    assert!(has(&menu, "새 탭에서 열기") && !has(&menu, "연결 프로그램"), "{menu:?}");
}

#[test]
fn right_click_on_empty_space_offers_folder_commands() {
    let home = kb_home("menu_empty");
    let (mut app, ctx) = app(&home);
    app.panels[0].click_select(&home.join("b.txt"), false, false);
    let menu = right_click(&mut app, &ctx, None);
    for label in ["새 폴더", "새 텍스트 파일", "붙여넣기    Ctrl+V", "새로 고침", "모두 선택    Ctrl+A", "터미널 열기", "속성", "Windows 메뉴 더 보기"] {
        assert!(has(&menu, label), "{label}: {menu:?}");
    }
    assert!(!has(&menu, "이름 변경"), "{menu:?}");
    assert!(app.panels[0].selection.is_empty(), "빈 곳을 누르면 선택이 풀린다");
}

#[test]
fn folder_menu_commands_work_on_the_panel_folder() {
    let home = kb_home("menu_new");
    let (mut app, ctx) = app(&home);
    app.run_menu(&ctx, 0, None, MenuCmd::NewTextFile);
    let made = app.rename_target.clone().expect("바로 이름을 바꿀 수 있다");
    assert!(made.is_file() && made.parent() == Some(home.as_path()));
    app.rename_target = None;
    app.run_menu(&ctx, 0, None, MenuCmd::Properties);
    app.run_menu(&ctx, 0, None, MenuCmd::Terminal);
    app.run_menu(&ctx, 0, None, MenuCmd::WindowsMenu);
    assert_eq!(app.shell_log, vec![
        shell::Request::Properties(vec![home.clone()]),
        shell::Request::Terminal(home.clone()),
        shell::Request::Menu { paths: vec![home.clone()], background: true },
    ]);
}

#[test]
fn file_menu_commands_act_on_the_selection() {
    let home = kb_home("menu_files");
    let (mut app, ctx) = app(&home);
    let (b, c) = (home.join("b.txt"), home.join("c.txt"));
    app.panels[0].click_select(&b, false, false);
    app.panels[0].click_select(&c, true, false);
    let target = Some(c.clone());
    app.run_menu(&ctx, 0, target.clone(), MenuCmd::Properties);
    app.run_menu(&ctx, 0, target.clone(), MenuCmd::WindowsMenu);
    app.run_menu(&ctx, 0, target.clone(), MenuCmd::Shortcut);
    app.run_menu(&ctx, 0, target.clone(), MenuCmd::Reveal);
    assert_eq!(app.shell_log[0], shell::Request::Properties(vec![b.clone(), c.clone()]));
    assert_eq!(app.shell_log[1], shell::Request::Menu { paths: vec![b.clone(), c.clone()], background: false });
    assert!(matches!(&app.shell_log[2], shell::Request::Shortcut { target, link } if target == &c && link.extension().is_some_and(|e| e == "lnk")));
    assert_eq!(app.shell_log[3], shell::Request::Reveal(c.clone()));
    app.run_menu(&ctx, 0, target.clone(), MenuCmd::CopyPath);
    assert!(app.fileop_msg.as_deref().is_some_and(|m| m.contains("경로")), "{:?}", app.fileop_msg);
    app.run_menu(&ctx, 0, target, MenuCmd::Zip);
    assert_eq!(app.zip_name.as_ref().map(|z| z.name.as_str()), Some("b"), "이름 창이 기본 이름으로 뜬다");
    for _ in 0..3 {
        send(&mut app, &ctx, vec![]);
    }
    // Delete는 파일이 아니라 입력 칸의 고른 글자(이름 전체)를 지운다.
    send(&mut app, &ctx, vec![key_down(egui::Key::Delete)]);
    assert!(app.confirm_delete.is_empty() && b.exists(), "이름을 입력하는 동안 단축키는 쉰다");
    assert_eq!(app.zip_name.as_ref().map(|z| z.name.as_str()), Some(""));
    assert!(!home.join("b.zip").exists());
    send(&mut app, &ctx, vec![egui::Event::Text("b".into())]);
    send(&mut app, &ctx, vec![key_down(egui::Key::Enter)]);
    assert!(app.zip_name.is_none(), "Enter로 확정한다: {:?}", app.fileop_msg);
    let started = std::time::Instant::now();
    while app.zip_rx.is_some() && started.elapsed().as_secs() < 10 {
        screen_text(&mut app, &ctx);
    }
    assert!(home.join("b.zip").is_file(), "{:?}", app.fileop_msg);
}

#[test]
fn files_copied_in_explorer_can_be_pasted() {
    let home = temp_dir("from_explorer");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    app.panels[0].go_to(&other);
    crate::clipboard::external_copy(Some(crate::clipboard::Files { paths: vec![home.join("a.txt")], cut: false }));

    // 클립보드에 파일만 있으면 egui는 Paste 이벤트를 보내지 않는다. 키만 안다.
    crate::tray::note_paste_key();
    screen_text(&mut app, &ctx);

    assert!(other.join("a.txt").exists() && home.join("a.txt").exists());
}

#[test]
fn files_cut_in_explorer_are_moved_and_leave_the_clipboard() {
    let home = temp_dir("cut_explorer");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    app.panels[0].go_to(&other);
    crate::clipboard::external_copy(Some(crate::clipboard::Files { paths: vec![home.join("a.txt")], cut: true }));

    crate::tray::note_paste_key();
    screen_text(&mut app, &ctx);

    assert!(other.join("a.txt").exists() && !home.join("a.txt").exists());
    assert_eq!(crate::clipboard::read().unwrap(), None);
    assert!(app.clipboard.is_none());
}

#[test]
fn copy_and_cut_put_the_files_on_the_windows_clipboard() {
    let home = temp_dir("to_explorer");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));
    for (event, cut) in [(egui::Event::Copy, false), (egui::Event::Cut, true)] {
        key_frame(&mut app, &ctx, event, egui::Modifiers::COMMAND);
        assert_eq!(crate::clipboard::read().unwrap(), Some(crate::clipboard::Files { paths: vec![home.join("a.txt")], cut }));
    }
}

#[test]
fn copying_something_else_elsewhere_forgets_our_files() {
    let home = temp_dir("forget");
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));
    key_frame(&mut app, &ctx, egui::Event::Copy, egui::Modifiers::COMMAND);
    assert!(app.clipboard.is_some());

    crate::clipboard::external_copy(None);
    screen_text(&mut app, &ctx);

    assert!(app.clipboard.is_none());
}

#[test]
fn nothing_is_pasted_while_the_clipboard_cannot_be_read() {
    let home = temp_dir("busy_clip");
    let other = home.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(home.join("a.txt"), "a").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("a.txt"));
    key_frame(&mut app, &ctx, egui::Event::Cut, egui::Modifiers::COMMAND);
    app.panels[0].go_to(&other);
    crate::clipboard::external_copy(None);
    crate::clipboard::make_unreadable();

    crate::tray::note_paste_key();
    screen_text(&mut app, &ctx);

    assert!(home.join("a.txt").exists() && !other.join("a.txt").exists(), "옛 잘라내기를 실행하지 않는다");
}

#[test]
fn f2_on_several_files_renames_them_together_and_can_be_undone() {
    let home = kb_home("batch");
    let (mut app, ctx) = app(&home);
    app.panels[0].click_select(&home.join("c.txt"), false, false);
    app.panels[0].click_select(&home.join("a.txt"), true, false);
    app.run_menu(&ctx, 0, Some(home.join("a.txt")), MenuCmd::Edit(EditCmd::Rename));
    let batch = app.batch.as_mut().expect("일괄 변경 창");
    assert_eq!(batch.items, vec![home.join("a.txt"), home.join("c.txt")], "보이는 순서");
    batch.rules.pattern = "사진 {번호}".into();
    batch.rules.digits = 2;
    let shown = screen_text(&mut app, &ctx) + &screen_text(&mut app, &ctx);
    assert!(shown.contains("사진 02.txt"), "{shown}");

    app.apply_batch();
    assert!(app.batch.is_none());
    assert!(home.join("사진 01.txt").is_file() && home.join("사진 02.txt").is_file());
    assert!(app.panels[0].entries.iter().any(|e| e.name == "사진 01.txt"));

    app.undo();
    assert!(home.join("a.txt").is_file() && home.join("c.txt").is_file());
    assert!(app.undo_stack.is_empty());
}

#[test]
fn files_on_a_drive_added_to_search_are_picked_up_as_they_change() {
    let home = temp_dir("watch_home");
    let drive = temp_dir("watch_drive");
    let (mut app, ctx) = app(&home);
    app.set_index_drive(drive.clone(), true);
    let new = drive.join("새로 만든 파일.txt");
    let wait = |app: &mut App, wanted: bool| {
        let started = std::time::Instant::now();
        while app.index.contains(&new) != wanted && started.elapsed().as_secs() < 8 {
            screen_text(app, &ctx);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        app.index.contains(&new) == wanted
    };
    std::thread::sleep(std::time::Duration::from_millis(500)); // 처음 색인이 끝나도록
    screen_text(&mut app, &ctx);
    std::fs::write(&new, "x").unwrap();
    assert!(wait(&mut app, true), "만든 파일");
    std::fs::remove_file(&new).unwrap();
    assert!(wait(&mut app, false), "지운 파일");

    app.set_index_drive(drive.clone(), false);
    assert!(app.watched_drives.is_empty());
}

#[test]
fn dragging_out_of_the_window_hands_the_files_to_windows() {
    let home = kb_home("drag_out");
    let (mut app, ctx) = app(&home);
    let other = home.join("dir");
    app.panels[1].go_to(&other);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| app.handle_drag_drop(ctx));
    };
    app.drag = Some(DragState { paths: vec![home.join("a.txt")], from_panel: 0, copy: false });
    let inside = egui::pos2(100.0, 100.0);
    let press = egui::Event::PointerButton { pos: inside, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
    frame(&mut app, vec![egui::Event::PointerMoved(inside), press]);
    assert!(app.shell_log.is_empty(), "창 안에서는 앱 끌기");
    frame(&mut app, vec![egui::Event::PointerMoved(egui::pos2(1500.0, 100.0))]);
    assert_eq!(app.shell_log, vec![shell::Request::DragOut(vec![home.join("a.txt")])]);
    frame(&mut app, vec![]);
    assert_eq!(app.shell_log.len(), 1, "한 번만 넘긴다");

    // 다시 창 위로 돌아오면 앱 끌기가 이어진다.
    crate::tray::finish_drag_out(shell::DragEnd::Returned);
    frame(&mut app, vec![egui::Event::PointerMoved(inside)]);
    assert!(app.drag.is_some() && !app.drag_outside);

    frame(&mut app, vec![egui::Event::PointerMoved(egui::pos2(1500.0, 100.0))]);
    crate::tray::finish_drag_out(shell::DragEnd::Finished);
    frame(&mut app, vec![]);
    assert!(app.drag.is_none() && !app.drag_outside);
}

#[test]
fn this_pc_columns_do_not_overlap_in_a_narrow_panel() {
    let home = kb_home("narrow_pc");
    let (mut app, ctx) = app(&home);
    app.panels[0].go_to(&my_pc());
    for width in [700.0, 800.0, 1000.0, 1400.0, 2200.0] {
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 700.0))),
            ..Default::default()
        };
        for _ in 0..3 {
            let _ = ctx.run(input(), |ctx| app.run_frame(ctx));
        }
        let out = ctx.run(input(), |ctx| app.run_frame(ctx));
        let panel = app.panel_rects[0];
        let texts: Vec<(String, egui::Rect)> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    let rect = egui::Rect::from_min_size(t.pos, t.galley.size()).intersect(s.clip_rect);
                    Some((t.galley.text().to_string(), rect))
                }
                _ => None,
            })
            .filter(|(_, r)| r.is_positive() && panel.contains(r.center()))
            .collect();
        assert!(texts.len() > 4, "{width}: {texts:?}");
        for (i, (a, ra)) in texts.iter().enumerate() {
            for (b, rb) in &texts[i + 1..] {
                assert!(!ra.shrink(1.0).intersects(rb.shrink(1.0)), "너비 {width}: {a:?}와 {b:?}가 겹친다");
            }
        }
    }
}

#[test]
fn ctrl_z_takes_back_a_move_then_a_copy() {
    let home = kb_home("undo_ops");
    let (mut app, ctx) = app(&home);
    let dest = home.join("undo_dest");
    fs::create_dir_all(&dest).unwrap();
    let file = home.join("b.txt");
    app.panels[0].click_select(&file, false, false);
    app.do_copy_to(dest.clone());
    app.panels[0].click_select(&file, false, false);
    app.do_move_to(dest.clone());
    assert!(!file.exists(), "{:?}", app.fileop_msg);
    assert!(dest.join("b.txt").exists() && dest.join("b (1).txt").exists());

    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let input = egui::RawInput {
        modifiers: ctrl,
        events: vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.run_frame(ctx));
    assert!(file.exists(), "이동을 되돌린다: {:?}", app.fileop_msg);
    assert!(!dest.join("b (1).txt").exists() && dest.join("b.txt").exists());

    app.undo();
    assert!(!dest.join("b.txt").exists(), "복사본을 치운다");
    assert!(file.exists(), "원본은 그대로");
    assert!(app.undo_stack.is_empty());
}

#[test]
fn a_permanent_delete_is_not_offered_for_undo() {
    let home = kb_home("undo_delete");
    let (mut app, _ctx) = app(&home);
    app.confirm_delete = vec![home.join("b.txt")];
    app.delete_confirmed(true);
    assert!(!home.join("b.txt").exists());
    assert!(app.undo_stack.is_empty());
}

#[test]
fn only_one_window_of_the_help_menu_is_open_at_a_time() {
    use crate::app::settings::InfoWindow;
    let home = kb_home("one_info");
    let (mut app, _ctx) = app(&home);
    app.open_info(InfoWindow::Update);
    app.open_info(InfoWindow::About);
    assert_eq!((app.show_help, app.show_update, app.show_about), (false, false, true));
    app.open_info(InfoWindow::Help);
    assert_eq!((app.show_help, app.show_update, app.show_about), (true, false, false));
}

#[test]
fn a_newer_version_found_at_start_is_announced_until_turned_off() {
    let home = kb_home("auto_update");
    let (mut app, ctx) = app(&home);
    assert!(app.auto_check.due("2026-12-13", app.auto_done), "처음에는 켜져 있고 확인 전");
    app.auto_checked(update::Status::Failed, "2026-12-13");
    assert!(app.auto_check.due("2026-12-13", app.auto_done), "실패하면 다시 확인한다");

    app.auto_checked(update::Status::Newer("999.0.0".to_string()), "2026-12-13");
    assert!(!app.auto_check.due("2026-12-13", app.auto_done) && app.auto_check.due("2026-12-14", app.auto_done));
    assert!(app.auto_check.due("2026-12-13", false), "다시 켜면 같은 날에도 확인한다");
    let shown = screen_text(&mut app, &ctx);
    assert!(shown.contains("새 버전 999.0.0"), "{shown}");
    let saved = std::fs::read_to_string(app.cache_file.with_file_name(UPDATE_FILE_NAME)).unwrap();
    assert_eq!(update::AutoCheck::parse(&saved), app.auto_check);

    app.open_update_notice("999.0.0".to_string());
    assert!(app.show_update && !app.show_about);

    app.set_auto_check(false);
    app.show_update = false;
    let shown = screen_text(&mut app, &ctx);
    assert!(!shown.contains("새 버전 999.0.0"), "{shown}");
}

/// 소스에 적힌 영어 문구: "한글", "English"가 나란히 있는 곳과 `tr(상수, "English")`.
fn source_texts() -> std::collections::BTreeSet<String> {
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                files(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") && !path.ends_with("app_tests.rs") && !path.ends_with("lang.rs") {
                out.push(path);
            }
        }
    }
    let hangul = |t: &str| t.chars().any(|c| ('가'..='힣').contains(&c));
    let mut paths = Vec::new();
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut paths);
    let mut found = std::collections::BTreeSet::new();
    for path in paths {
        let code = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let mut chars = code.chars().peekable();
        // 앞 문자열과, 그 뒤에 나온 문자열 밖의 글.
        let (mut before, mut between) = (None::<String>, String::new());
        while let Some(ch) = chars.next() {
            if ch == '/' && chars.peek() == Some(&'/') {
                while chars.next().is_some_and(|c| c != '\n') {}
            } else if ch == '\'' {
                // 문자 리터럴 '"' 가 문자열로 읽히지 않게 건너뛴다.
                let mut ahead = chars.clone();
                let first = ahead.next();
                if first == Some('\\') {
                    ahead.next();
                }
                if ahead.next() == Some('\'') {
                    chars = ahead;
                }
                between.push(ch);
            } else if ch == '"' {
                // r"..." 안의 역슬래시는 그대로 글자다.
                let raw = between.ends_with('r');
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' if !raw => match chars.next() {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some('\n') => while chars.peek().is_some_and(|c| c.is_whitespace()) {
                                chars.next();
                            },
                            Some('u') => {
                                let hex: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                                text.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                            }
                            Some(other) => text.push(other),
                            None => {}
                        },
                        c => text.push(c),
                    }
                }
                let pair = before.as_deref().is_some_and(|b| hangul(b) && between.trim() == ",");
                let constant = between
                    .rsplit_once("tr(")
                    .and_then(|(_, rest)| rest.trim().strip_suffix(','))
                    .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_uppercase() || c == '_'));
                if (pair || constant) && !hangul(&text) && text.chars().any(|c| c.is_alphabetic()) {
                    found.insert(text.clone());
                }
                before = Some(text);
                between.clear();
            } else {
                between.push(ch);
            }
        }
    }
    found
}

fn lang_template() -> String {
    let mut out = String::from(
        "# R.S AllDir language file / 언어 파일\n\
         # 1. Copy this file and rename it: ja.txt, de.txt ... / 복사해서 이름을 바꿉니다.\n\
         # 2. Put the language name after @name= / 설정에 보일 이름을 적습니다.\n\
         # 3. Type the translation after \"=\". Empty ones stay English. / = 뒤에 번역을 적고, 비우면 영어로 보입니다.\n\
         # Keep {} {name} {:.0} as they are, {} in the same order. \\n is a new line. / 자리 표시는 그대로 둡니다.\n\
         @name=\n",
    );
    for text in source_texts() {
        let mut line = text.replace('\\', "\\\\").replace('\n', "\\n");
        if line.starts_with(['#', '=', '@']) {
            line.insert(0, '\\');
        }
        out.push_str(&format!("\n{line}\n=\n"));
    }
    out
}

/// 문구를 바꾼 뒤: `cargo test write_the_language_template -- --ignored`
#[test]
#[ignore]
fn write_the_language_template() {
    std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("lang-template.txt"), lang_template()).unwrap();
}

#[test]
fn the_language_template_lists_every_text_in_the_source() {
    let texts = source_texts();
    for expected in ["Open", "{n}{more} items", "A password is required", "Settings"] {
        assert!(texts.contains(expected), "{expected}");
    }
    assert!(texts.len() > 300, "{}", texts.len());
    let file = include_str!("../assets/lang-template.txt").replace("\r\n", "\n");
    assert_eq!(file, lang_template(), "문구가 바뀌었으면 write_the_language_template 시험을 돌린다");
}

#[test]
fn a_language_file_can_be_added_and_chosen() {
    let home = kb_home("lang_pack");
    let (mut app, ctx) = app(&home);
    app.lang_dir = home.join("lang");
    app.make_language_template();
    let template = app.lang_dir.join("template.txt");
    assert!(template.is_file(), "{}", app.lang_note);

    std::fs::write(app.lang_dir.join("ja.txt"), "@name=日本語\nSettings\n=設定テスト\n").unwrap();
    std::fs::write(app.lang_dir.join("en.txt"), "Settings\n=X\n").unwrap();
    std::fs::write(app.lang_dir.join("bad name.txt"), "").unwrap();
    app.reload_languages();
    assert_eq!(app.packs, bundled(), "내장 언어와 틀, 이상한 이름은 빼고, 같은 코드는 파일이 앞선다");

    app.set_language("ja");
    app.show_settings = true;
    let shown = screen_text(&mut app, &ctx);
    assert!(shown.contains("設定テスト") && shown.contains("日本語"), "{shown}");
    let saved = std::fs::read_to_string(app.cache_file.with_file_name(LANGUAGE_FILE_NAME)).unwrap();
    assert_eq!(saved, "ja");

    std::fs::remove_file(app.lang_dir.join("ja.txt")).unwrap();
    app.reload_languages();
    assert_eq!(app.packs, bundled());
    assert!(app.lang_code == "ja" && lang::translated("Cancel").is_some(), "파일을 지우면 내장 번역");
    std::fs::write(app.lang_dir.join("xx.txt"), "Settings\n=X\n").unwrap();
    app.reload_languages();
    app.set_language("xx");
    std::fs::remove_file(app.lang_dir.join("xx.txt")).unwrap();
    app.reload_languages();
    assert!(lang::english() && app.lang_code == "en", "파일이 없어지면 영어");
    app.set_language("ko");
}

fn bundled() -> Vec<(String, String)> {
    vec![("ja".to_string(), "日本語".to_string()), ("zh".to_string(), "简体中文".to_string())]
}

#[test]
fn the_bundled_languages_translate_every_text() {
    let texts = source_texts();
    for (code, text) in lang::BUNDLED {
        let pack = lang::Pack::parse(text);
        let missing: Vec<&String> = texts.iter().filter(|t| !pack.has(t)).collect();
        assert!(missing.is_empty(), "{code}: 번역이 없거나 자리 표시가 다름: {missing:?}");
    }
}

#[test]
fn hiding_to_the_tray_frees_pictures_and_showing_brings_them_back() {
    let home = temp_dir("hide_release");
    png_file(&home.join("big.png"), 40, 30);
    // 사진이 많으면 썸네일이 켜진다.
    for i in 0..12 {
        png_file(&home.join(format!("p{i:02}.png")), 16, 16);
    }
    let (mut app, ctx) = app(&home);
    app.select_file(home.join("big.png"));
    frames(&mut app, &ctx, 6);
    std::thread::sleep(std::time::Duration::from_millis(300));
    frames(&mut app, &ctx, 3);
    assert!(app.texture.is_some() && !app.thumb_cache.textures.is_empty());
    app.zoom = 2.0;

    app.hide_to_tray(&ctx);
    frames(&mut app, &ctx, 2);
    assert!(app.hiding(), "그래픽 드라이버가 메모리를 놓도록 몇 화면을 더 그린 뒤 숨는다");
    assert!(app.texture.is_none() && app.thumb_cache.textures.is_empty(), "그사이에 다시 만들지 않는다");
    frames(&mut app, &ctx, 8);
    assert!(!app.hiding());

    // 다시 보이면 되살아난다 (보던 배율은 그대로).
    frames(&mut app, &ctx, 4);
    std::thread::sleep(std::time::Duration::from_millis(300));
    frames(&mut app, &ctx, 3);
    assert!(app.texture.is_some() && !app.thumb_cache.textures.is_empty());
    assert_eq!(app.zoom, 2.0);
    assert_eq!(app.preview.rgba.as_ref().map(|r| (r.0, r.1)), Some((40, 30)));
}

#[test]
fn opening_from_the_tray_while_hiding_keeps_the_window() {
    let home = temp_dir("hide_cancel");
    let (mut app, ctx) = app(&home);
    app.hide_to_tray(&ctx);
    app.tray_event(&ctx, tray::Event::Open { was_hidden: false });
    assert!(!app.hiding());
}

#[test]
fn the_context_menu_layout_is_saved_loaded_and_reset() {
    let home = temp_dir("menu_layout");
    let cache = temp_dir("menu_layout_cache").join("index.txt");
    let ctx = egui::Context::default();
    let mut app = App::with_home(&ctx, home.clone(), cache.clone());
    let at = app.item_menu_layout.0.iter().position(|(id, _)| *id == "zip").unwrap();
    app.item_menu_layout.0[at].1 = false;
    app.folder_menu_layout.shift(1, true);
    app.save_menu_layout();
    let mut again = App::with_home(&ctx, home, cache);
    assert!(!again.item_menu_layout.shown().contains(&"zip"));
    assert_eq!(again.folder_menu_layout.0[0].0, "new_text");
    again.reset_settings_page(&ctx, SettingsTab::Menu);
    assert!(again.item_menu_layout.shown().contains(&"zip"));
    assert_eq!(again.folder_menu_layout.0[0].0, "new_folder");
}

fn send(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.run_frame(ctx));
}

fn key_down(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

#[test]
fn f2_renames_in_the_list_without_a_window() {
    let home = temp_dir("inline_rename");
    fs::write(home.join("old.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("old.txt"));
    app.run_edit(&ctx, EditCmd::Rename);
    for _ in 0..3 {
        send(&mut app, &ctx, vec![]);
    }
    assert!(!screen_text(&mut app, &ctx).contains("새 이름을 입력하세요"), "따로 창이 뜨면 안 된다");
    // 확장자 앞까지만 골라져 있어 바로 치면 이름만 바뀐다.
    send(&mut app, &ctx, vec![egui::Event::Text("new".into())]);
    send(&mut app, &ctx, vec![key_down(egui::Key::Enter)]);
    assert!(home.join("new.txt").is_file() && !home.join("old.txt").exists(), "{:?}", app.fileop_msg);
    assert!(app.rename_target.is_none());
}

#[test]
fn escape_leaves_the_name_alone() {
    let home = temp_dir("inline_escape");
    fs::write(home.join("old.txt"), "x").unwrap();
    let (mut app, ctx) = app(&home);
    click(&mut app, 0, &home.join("old.txt"));
    app.run_edit(&ctx, EditCmd::Rename);
    for _ in 0..3 {
        send(&mut app, &ctx, vec![]);
    }
    send(&mut app, &ctx, vec![egui::Event::Text("new".into())]);
    send(&mut app, &ctx, vec![key_down(egui::Key::Escape)]);
    send(&mut app, &ctx, vec![]);
    assert!(app.rename_target.is_none());
    assert!(home.join("old.txt").is_file());
}

#[test]
fn the_rename_box_stays_one_line_high_on_a_tall_picture_row() {
    let home = temp_dir("inline_tall");
    for i in 0..12 {
        fs::write(home.join(format!("p{i:02}.png")), "x").unwrap();
    }
    let (mut app, ctx) = app(&home);
    app.row_scale = 2.0;
    click(&mut app, 0, &home.join("p00.png"));
    app.run_edit(&ctx, EditCmd::Rename);
    for _ in 0..3 {
        send(&mut app, &ctx, vec![]);
    }
    let edit = ctx.read_response(egui::Id::new(("inline_rename", 0usize))).expect("입력 칸").rect;
    let row_h = app.row_h_for(0);
    assert!(row_h > 40.0, "큰 줄에서 봐야 한다: {row_h}");
    assert!(edit.height() < row_h - 8.0, "칸 높이 {} / 줄 {row_h}", edit.height());
}

#[test]
fn a_backend_forced_by_the_environment_is_named_truthfully() {
    use eframe::egui_wgpu::wgpu::Backends;
    assert_eq!(env_mode(Backends::GL), graphics::Mode::OpenGl);
    assert_eq!(env_mode(Backends::VULKAN), graphics::Mode::Vulkan);
    assert_eq!(env_mode(Backends::DX12), graphics::Mode::Dx12);
}

