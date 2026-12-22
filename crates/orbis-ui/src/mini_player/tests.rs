#![allow(clippy::unwrap_used)]

use super::actions::{knob_turn, pointer_deg, spring_step};
use super::lcd::marquee_offset;
use super::lcd::{MARQUEE_GAP, MARQUEE_PAUSE_SECS, MARQUEE_PT_PER_SEC};
use crate::state::test_boot::{headless, settle};
use gpui::TestAppContext;
use orbis_deck::{OrbisHome, SHIPPED_ASSETS, sync_shipped_workspace};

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

#[gpui::test]
fn the_button_opens_the_mini_layout_and_goes_back_to_the_one_before(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("orbis-mini-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    sync_shipped_workspace(&home, SHIPPED_ASSETS).unwrap();
    let (window, core) = headless(cx);
    window.update(cx, |app, _, _| app.shell.home = Some(home)).unwrap();
    let press = |cx: &mut TestAppContext| {
        window.update(cx, |app, _, cx| app.run_shortcut("app.mini_player", cx)).unwrap();
        settle(cx, &core);
        window.update(cx, |app, _, _| (app.shell.settings.theme.clone(), app.mini_player.active)).unwrap()
    };
    assert_eq!(press(cx), ("mini-player".into(), true), "saved like any layout, so it is there after a restart");
    assert_eq!(press(cx), ("studio-reference".into(), false));
    window.update(cx, |app, _, cx| app.run_ws_command("theme.switch", serde_json::json!({ "id": "float-amp" }), cx)).unwrap();
    settle(cx, &core);
    assert_eq!(press(cx), ("mini-player".into(), true));
    assert_eq!(press(cx), ("float-amp".into(), false));
    let _ = std::fs::remove_dir_all(&root);
}
