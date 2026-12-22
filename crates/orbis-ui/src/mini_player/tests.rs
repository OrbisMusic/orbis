#![allow(clippy::unwrap_used)]

use super::Look;
use super::actions::{knob_turn, pointer_deg, spring_step};
use super::lcd::marquee_offset;
use super::lcd::{MARQUEE_GAP, MARQUEE_PAUSE_SECS, MARQUEE_PT_PER_SEC};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::test_boot::{headless, settle};
use crate::state::{ActiveNav, OrbisApp};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowHandle, point, px};
use orbis_control::CoreFake;
use orbis_deck::{OrbisHome, SHIPPED_ASSETS, sync_shipped_workspace};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[test]
fn knob_turns_relative_and_wraps() {
    assert_eq!(pointer_deg(0.0, -10.0), 0.0);
    assert!((pointer_deg(10.0, 0.0) - 90.0).abs() < 1e-4);
    let (_, v) = knob_turn(0.0, 50.0, 27.0); // +27° = +10%
    assert!((v - 60.0).abs() < 1e-3);
    let (_, v) = knob_turn(170.0, 50.0, -170.0); // crossing 6 o'clock is +20°, not -340°
    assert!((v - 50.0 - 20.0 * 100.0 / 270.0).abs() < 1e-3);
    assert_eq!(knob_turn(0.0, 99.0, 90.0).1, 100.0); // clamps
    assert_eq!(knob_turn(0.0, 1.0, -90.0).1, 0.0);
}

#[test]
fn marquee_rests_then_glides_one_cycle() {
    assert_eq!(marquee_offset(5.0, 100.0, 200.0), 0.0); // fits: never moves
    assert_eq!(marquee_offset(1.0, 300.0, 200.0), 0.0); // still resting
    let x = marquee_offset(MARQUEE_PAUSE_SECS + 1.0, 300.0, 200.0);
    assert!((x - MARQUEE_PT_PER_SEC).abs() < 1e-3);
    let cycle_secs = MARQUEE_PAUSE_SECS + (300.0 + MARQUEE_GAP) / MARQUEE_PT_PER_SEC;
    assert!(marquee_offset(cycle_secs + 0.5, 300.0, 200.0) < 1e-3); // looped back to rest
}

#[test]
fn spring_settles_on_target() {
    let (mut x, mut v) = (0.0, 0.0);
    for _ in 0..120 {
        (x, v) = spring_step(x, v, 80.0, 1.0 / 60.0);
    }
    assert!((x - 80.0).abs() < 0.1 && v.abs() < 1.0, "x={x} v={v}");
}

/// An app with the shipped layouts and the example player in its own folder.
fn at_home(tag: &str, cx: &mut TestAppContext) -> (PathBuf, WindowHandle<OrbisApp>, CoreFake) {
    let root = std::env::temp_dir().join(format!("orbis-mini-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    sync_shipped_workspace(&home, SHIPPED_ASSETS).unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/js-boombox");
    std::fs::create_dir_all(root.join("mods/js-boombox")).unwrap();
    for dir in ["mods/js-boombox", "layouts", "themes"] {
        for file in std::fs::read_dir(example.join(dir)).unwrap().flatten() {
            std::fs::copy(file.path(), root.join(dir).join(file.file_name())).unwrap();
        }
    }
    let (window, core) = headless(cx);
    window.update(cx, |app, _, _| app.shell.home = Some(home)).unwrap();
    (root, window, core)
}

fn pick(window: WindowHandle<OrbisApp>, id: &str, core: &CoreFake, cx: &mut TestAppContext) {
    window.update(cx, |app, _, cx| app.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx)).unwrap();
    settle(cx, core);
}

#[gpui::test]
fn every_small_player_opens_settings_under_itself(cx: &mut TestAppContext) {
    let (root, window, core) = at_home("page", cx);
    // Picked on the Settings page, which stays behind.
    window.update(cx, |app, _, _| app.open_settings()).unwrap();
    for id in ["steel-amp", "boombox-amp", "pocket-amp", "head-amp", "js-boombox"] {
        pick(window, id, &core, cx);
        let (before, small) = window
            .update(cx, |app, _, _| {
                assert!(app.mini_player.active && !app.mini_player.page, "{id}");
                (app.counters.snapshot(), app.mini_player.window_size(1.0))
            })
            .unwrap();
        window.update(cx, |app, _, cx| app.run_shortcut("nav.settings", cx)).unwrap();
        settle(cx, &core);
        window
            .update(cx, |app, _, _| {
                assert!(app.mini_player.page && app.settings_framed() && app.mini_player.is_shaped(), "{id}");
                assert!(app.counters.since(&before).contains_key(&ViewKey::Layer(LayerKind::SettingsModal)), "{id}: the page is drawn");
                let (w, h) = app.mini_player.window_size(1.0);
                assert!(w >= 700.0 && h > small.1 + 400.0, "{id}: {w} x {h}");
                app.session.visualizer_enabled = true;
                app.toggle_visualizer();
                assert!(!app.visualizer.open, "{id}: no room for it");
                // The window follows the zoom of the panel.
                app.shell.zoom = 1.2;
                app.mini_sync();
                assert!(app.mini_player.fitted.0 >= 840.0, "{id}: {:?}", app.mini_player.fitted);
                app.shell.zoom = 1.0;
                app.mini_sync();
            })
            .unwrap();
        cx.simulate_keystrokes(window.into(), "escape");
        settle(cx, &core);
        window
            .update(cx, |app, _, _| {
                assert_eq!((app.mini_player.page, app.mini_player.window_size(1.0), app.nav == ActiveNav::Settings), (false, small, false), "{id}");
            })
            .unwrap();
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui::test]
fn a_javascript_player_is_drawn_and_its_buttons_and_case_work(cx: &mut TestAppContext) {
    let (root, window, core) = at_home("js", cx);
    pick(window, "js-boombox", &core, cx);
    // Its picture comes from the thread that runs mods.
    let mut drawn = false;
    for _ in 0..400 {
        settle(cx, &core);
        drawn = window
            .update(cx, |app, _, cx| {
                app.on_tick(cx);
                assert!(app.shell.errors.is_empty(), "{:?}", app.shell.errors);
                !app.shell.trees.is_empty()
            })
            .unwrap();
        if drawn {
            break;
        }
    }
    assert!(drawn, "the mod answered");
    settle(cx, &core);
    window.update(cx, |app, _, _| assert_eq!(app.mini_player.look, Look::Own { w: 654.0, h: 324.0, shaped: true })).unwrap();
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let at = |x: f32, y: f32| point(px((x - 3.0) * 1.5), px((y - 8.0) * 1.5));
    let held = |cx: &mut VisualTestContext, x: f32, y: f32| {
        cx.simulate_mouse_down(at(x, y), MouseButton::Left, Modifiers::default());
        let held = window.update(cx, |app, _, _| app.mini_player.grab.is_some()).unwrap();
        cx.simulate_mouse_up(at(x, y), MouseButton::Left, Modifiers::default());
        held
    };
    let pressed = |cx: &mut VisualTestContext| window.update(cx, |app, _, _| app.shell.pressed_at.is_some()).unwrap();
    assert!(held(&mut vcx, 220.0, 20.0), "the case moves the window");
    assert!(!pressed(&mut vcx), "which is no press on a control");
    assert!(!held(&mut vcx, 154.0, 171.0), "a knob does not");
    assert!(!held(&mut vcx, 269.0, 120.0), "nor does a button");
    assert!(pressed(&mut vcx));
    // That was SET.
    let mut open = false;
    for _ in 0..400 {
        settle(cx, &core);
        open = window
            .update(cx, |app, _, cx| {
                app.on_tick(cx);
                app.mini_player.page
            })
            .unwrap();
        if open {
            break;
        }
    }
    assert!(open, "SET opens Settings");
    // Leaving the layout takes a press on the mod a moment ago, and each press counts once.
    let next = |pressed: Option<Instant>, cx: &mut TestAppContext| {
        window
            .update(cx, |app, _, cx| {
                app.shell.pressed_at = pressed;
                let ask = || orbis_shell::ModActionRequest::RunCommand { name: "theme.back".into(), args: serde_json::json!({}) };
                app.apply_mod_actions(vec![ask(), ask()], cx);
                (app.shell.settings.theme.clone(), app.toasts.is_empty())
            })
            .unwrap()
    };
    assert_eq!(next(None, cx), ("js-boombox".into(), false));
    assert_eq!(next(Instant::now().checked_sub(Duration::from_secs(2)), cx).0, "js-boombox");
    assert_eq!(next(Some(Instant::now()), cx).0, "studio-reference");
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui::test]
fn the_button_opens_the_mini_layout_and_goes_back_to_the_one_before(cx: &mut TestAppContext) {
    let (root, window, core) = at_home("layout", cx);
    let press = |cx: &mut TestAppContext| {
        window.update(cx, |app, _, cx| app.run_shortcut("app.mini_player", cx)).unwrap();
        settle(cx, &core);
        window.update(cx, |app, _, _| (app.shell.settings.theme.clone(), app.mini_player.active)).unwrap()
    };
    assert_eq!(press(cx), ("steel-amp".into(), true), "saved like any layout, so it is there after a restart");
    assert_eq!(press(cx), ("studio-reference".into(), false));
    window.update(cx, |app, _, cx| app.run_ws_command("theme.switch", serde_json::json!({ "id": "float-amp" }), cx)).unwrap();
    settle(cx, &core);
    assert_eq!(press(cx), ("steel-amp".into(), true));
    assert_eq!(press(cx), ("float-amp".into(), false));
    let _ = std::fs::remove_dir_all(&root);
}
