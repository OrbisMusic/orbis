//! Overlay layers and widgets draw in their own cached views: the root pass places them and builds none of them.

use super::harness_tests::counters;
use super::{Dirty, Region};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::test_boot::{headless, settle};
use crate::state::{ModalKind, OrbisApp};
use crate::toast::ToastKind;
use gpui::{Keystroke, TestAppContext, WindowHandle};
use orbis_deck::{LayoutNodeV2, NativeSlot};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// One vsync frame: steps the animations as the root pass does, then redraws what they ask for; `true` while
/// something still moves.
pub(super) fn frame(window: &WindowHandle<OrbisApp>, cx: &mut TestAppContext) -> bool {
    let moving = window
        .update(cx, |app, _, cx| {
            let r = app.animate(Instant::now());
            app.notify_region(r, cx);
            !r.is_empty()
        })
        .expect("window open");
    cx.run_until_parked();
    moving
}

/// Runs frames until nothing animates (a volume peek after boot, say), so a test measures only its own change.
pub(super) fn quiet(window: &WindowHandle<OrbisApp>, cx: &mut TestAppContext) {
    for _ in 0..300 {
        if !frame(window, cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn only(grew: &BTreeMap<ViewKey, u32>, allowed: &[ViewKey]) {
    for k in grew.keys() {
        assert!(allowed.contains(k), "{k:?} redrew: {grew:?}");
    }
}

#[gpui::test]
fn toast_animation_frames_render_only_the_toast_layer(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    quiet(&window, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    window
        .update(cx, |app, _, cx| {
            app.toasts.push(ToastKind::Blank, "Saved");
            app.invalidate(Dirty::Toast, cx);
        })
        .expect("window open");
    cx.run_until_parked();
    for _ in 0..20 {
        frame(&window, cx);
    }
    settle(cx, &core);
    let grew = counters.since(&before);
    let (toast, titlebar) = (ViewKey::Layer(LayerKind::Toast), ViewKey::Layer(LayerKind::Titlebar));
    only(&grew, &[ViewKey::Root, toast.clone(), titlebar.clone()]);
    assert!(grew.get(&toast).is_some_and(|n| *n > 1), "{grew:?}");
    // The bell's unread badge once; a blank toast never rings it.
    assert!(grew.get(&titlebar).copied().unwrap_or(0) <= 1, "{grew:?}");
}

#[gpui::test]
fn opening_a_modal_renders_only_the_modal_layer(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    window
        .update(cx, |app, _, cx| {
            app.modal = Some(ModalKind::Shortcuts);
            app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
        })
        .expect("window open");
    settle(cx, &core);
    assert_eq!(counters.since(&before), BTreeMap::from([(ViewKey::Root, 1), (ViewKey::Layer(LayerKind::Modal), 1)]));
}

#[gpui::test]
fn root_pass_builds_no_page_sidebar_or_player(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // No toast is up, so the toast layer is not placed: only the root pass redraws.
    window.update(cx, |app, _, cx| app.notify_region(Region::of(&ViewKey::Layer(LayerKind::Toast)), cx)).expect("window open");
    settle(cx, &core);
    assert_eq!(counters.since(&before), BTreeMap::from([(ViewKey::Root, 1)]));
}

#[gpui::test]
fn layout_reload_renders_every_placed_view_once(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    let counters = counters(&window, cx);
    let placed: Vec<ViewKey> = window.read_with(cx, |app, _| app.region_views.borrow().placed.iter().cloned().collect()).expect("window open");
    let before = counters.snapshot();
    window.update(cx, |app, _, cx| app.invalidate(Dirty::All, cx)).expect("window open");
    settle(cx, &core);
    let want: BTreeMap<ViewKey, u32> = placed.into_iter().chain([ViewKey::Root]).map(|k| (k, 1)).collect();
    assert!(want.contains_key(&ViewKey::Layer(LayerKind::Titlebar)) && want.contains_key(&ViewKey::Slot(NativeSlot::Stage)), "{want:?}");
    assert_eq!(counters.since(&before), want);
}

#[gpui::test]
fn text_field_keeps_ime_after_root_split(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.input_text.clear();
            app.modal = Some(ModalKind::Search);
            app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
        })
        .expect("window open");
    settle(cx, &core);
    // Typed text reaches a field only through the input method once one is up (Telex: "a" composes "ă").
    cx.dispatch_keystroke(window.into(), Keystroke::parse("a->ă").expect("a keystroke"));
    settle(cx, &core);
    let text = window.read_with(cx, |app, _| app.input_text.clone()).expect("window open");
    assert_eq!(text, "ă");
}

#[gpui::test]
fn meter_frames_render_only_meter_views(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            if let LayoutNodeV2::Column { children, .. } = &mut app.shell.workspace.layout.root {
                let vu = serde_json::json!({ "kind": "block", "id": "vu", "size": { "px": 60 }, "content": { "native": "vu_rack" } });
                children.insert(1, serde_json::from_value(vu).expect("a vu rack block"));
            }
            app.invalidate(Dirty::All, cx);
        })
        .expect("window open");
    quiet(&window, cx);
    core.set_playing(true);
    settle(cx, &core);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    for _ in 0..10 {
        frame(&window, cx);
    }
    let grew = counters.since(&before);
    let vu = ViewKey::Slot(NativeSlot::VuRack);
    only(&grew, &[ViewKey::Root, vu.clone()]);
    assert_eq!(grew.get(&vu), Some(&10), "{grew:?}");
}
