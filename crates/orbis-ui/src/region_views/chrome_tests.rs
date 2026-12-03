//! Chrome interactions (sidebar, toaster, shortcuts, likes, the logo pulse) redraw only the views that show them.

use super::Dirty;
use super::harness_tests::counters;
use super::layer_tests::{frame, only, quiet};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::test_boot::{headless, settle, synthetic_track};
use crate::state::{ActiveNav, OrbisApp};
use crate::toast::ToastKind;
use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle, point, px};
use orbis_control::CoreFake;
use orbis_deck::NativeSlot;
use std::collections::BTreeMap;

const SIDEBAR: ViewKey = ViewKey::Slot(NativeSlot::Sidebar);
const STAGE: ViewKey = ViewKey::Slot(NativeSlot::Stage);
const TITLEBAR: ViewKey = ViewKey::Layer(LayerKind::Titlebar);

/// Moves the pointer through `points` (window pixels) and returns what redrew.
fn hover(window: &WindowHandle<OrbisApp>, core: &CoreFake, cx: &mut TestAppContext, points: &[(f32, f32)]) -> BTreeMap<ViewKey, u32> {
    let counters = counters(window, cx);
    let before = counters.snapshot();
    let mut vcx = VisualTestContext::from_window((*window).into(), cx);
    for &(x, y) in points {
        vcx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
    }
    settle(cx, core);
    counters.since(&before)
}

#[gpui::test]
fn sidebar_hover_renders_only_sidebar(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    quiet(&window, cx);
    // Down the nav list: every item has a hover style, which repaints only the view that owns it.
    let points: Vec<(f32, f32)> = (0..12).map(|i| (60.0, 150.0 + 40.0 * i as f32)).collect();
    let grew = hover(&window, &core, cx, &points);
    only(&grew, &[ViewKey::Root, SIDEBAR]);
    assert!(grew.contains_key(&SIDEBAR), "{grew:?}");
}

#[gpui::test]
fn toaster_hover_renders_only_toast_layer(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.toasts.push(ToastKind::Blank, "Saved");
            app.invalidate(Dirty::Toast, cx);
        })
        .expect("window open");
    quiet(&window, cx);
    let width = window.update(cx, |_, w, _| f32::from(w.viewport_size().width)).expect("window open");
    // The toaster hangs from the top right corner, under the titlebar.
    let grew = hover(&window, &core, cx, &[(width - 60.0, 70.0)]);
    let toast = ViewKey::Layer(LayerKind::Toast);
    only(&grew, &[ViewKey::Root, toast.clone()]);
    assert!(window.read_with(cx, |app, _| app.toasts.expanded).expect("window open"), "the pointer missed the toaster");
    assert!(grew.contains_key(&toast), "{grew:?}");
}

#[gpui::test]
fn like_from_page_updates_player_meta(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    core.update(|s| s.current_track = Some(synthetic_track(5)));
    window
        .update(cx, |app, _, cx| {
            app.nav = ActiveNav::Tracks;
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    for _ in 0..200 {
        window
            .update(cx, |app, _, cx| {
                app.on_tick(cx);
            })
            .expect("window open");
        settle(cx, &core);
        if window.read_with(cx, |app, _| app.current_track().is_some()).expect("window open") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // What the heart in a Tracks row does.
    window.update(cx, |app, _, cx| app.toggle_like_now("t005", cx)).expect("window open");
    settle(cx, &core);
    let grew = counters.since(&before);
    assert!(grew.contains_key(&ViewKey::PlayerMeta) && grew.contains_key(&STAGE), "{grew:?}");
    assert!(!grew.contains_key(&SIDEBAR), "{grew:?}");
}

#[gpui::test]
fn keyboard_nav_renders_sidebar_stage_titlebar_only(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    quiet(&window, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // ⌘2 and the menu bar run the same catalog command.
    window.update(cx, |app, _, cx| app.run_shortcut("nav.albums", cx)).expect("window open");
    settle(cx, &core);
    let grew = counters.since(&before);
    // The player's queue button and the output picker's menu layer follow every page change.
    let menus = ViewKey::Layer(LayerKind::Menus);
    only(&grew, &[ViewKey::Root, SIDEBAR, STAGE, TITLEBAR, ViewKey::PlayerRight, menus]);
    for k in [SIDEBAR, STAGE, TITLEBAR] {
        assert!(grew.contains_key(&k), "{k:?} stayed stale: {grew:?}");
    }
}

#[gpui::test]
fn logo_pulse_renders_only_sidebar_logo(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window.update(cx, |app, _, _| app.session.slots.logo_pulse = true).expect("window open");
    core.set_playing(true);
    core.set_elapsed(10.0);
    settle(cx, &core);
    frame(&window, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // A few ticks within one second: the clock stands still, only the pulsing logo moves.
    for _ in 0..5 {
        window.update(cx, |app, _, cx| app.on_tick(cx)).expect("window open");
        cx.run_until_parked();
    }
    let grew = counters.since(&before);
    only(&grew, &[ViewKey::Root, SIDEBAR]);
    assert!(grew.get(&SIDEBAR).copied().unwrap_or(0) >= 5, "{grew:?}");
    assert_eq!(grew.get(&ViewKey::Root), grew.get(&SIDEBAR), "{grew:?}");
}

#[gpui::test]
fn page_detail_change_refreshes_titlebar_history(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.nav = ActiveNav::Albums;
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    settle(cx, &core);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // A page opening a detail names only itself; the back arrow and bookmark star in the titlebar still follow.
    window
        .update(cx, |app, _, cx| {
            app.selected_album = Some("Album 1".into());
            app.invalidate(Dirty::Local(STAGE), cx);
        })
        .expect("window open");
    settle(cx, &core);
    let grew = counters.since(&before);
    assert!(grew.contains_key(&TITLEBAR), "{grew:?}");
    assert!(window.read_with(cx, |app, _| app.nav_history.can_back()).expect("window open"));
}

#[gpui::test]
fn mix_page_has_made_for_you_parent_up_button(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.open_made_for_you();
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    settle(cx, &core);
    assert_eq!(window.read_with(cx, |app, _| app.parent_label()).expect("window open"), None);

    window
        .update(cx, |app, _, cx| {
            app.open_mix("discover".into());
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    settle(cx, &core);
    let label = window.read_with(cx, |app, _| app.parent_label()).expect("window open");
    assert!(label.is_some());

    window
        .update(cx, |app, _, cx| {
            app.go_parent();
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    settle(cx, &core);
    window
        .read_with(cx, |app, _| {
            assert_eq!(app.nav, ActiveNav::MadeForYou);
            assert_eq!(app.parent_label(), None);
        })
        .expect("window open");
}
