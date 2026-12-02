//! Settings, Queue and Radio interactions redraw only their own page; position ticks and idle frames leave them be.

use super::Dirty;
use super::harness_tests::counters;
use crate::render_counters::ViewKey;
use crate::state::test_boot::{headless, settle};
use crate::state::{ActiveNav, OrbisApp, SettingsTab};
use gpui::{Context, TestAppContext, WindowHandle};
use orbis_control::CoreFake;
use orbis_deck::NativeSlot;
use std::collections::BTreeMap;

/// The root pass and the stage view: what a page-only change draws on the studio-reference layout.
fn root_and_stage() -> BTreeMap<ViewKey, u32> {
    BTreeMap::from([(ViewKey::Root, 1), (ViewKey::Slot(NativeSlot::Stage), 1)])
}

fn open(nav: ActiveNav, cx: &mut TestAppContext) -> (WindowHandle<OrbisApp>, CoreFake) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.nav = nav;
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    core.update(|_| {});
    settle(cx, &core);
    (window, core)
}

/// What redrew while `change` ran on the app.
fn grew(
    window: &WindowHandle<OrbisApp>,
    core: &CoreFake,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut OrbisApp, &mut Context<'_, OrbisApp>),
) -> BTreeMap<ViewKey, u32> {
    let counters = counters(window, cx);
    let before = counters.snapshot();
    window.update(cx, |app, _, cx| change(app, cx)).expect("window open");
    settle(cx, core);
    counters.since(&before)
}

#[gpui::test]
fn settings_tab_switch_renders_only_stage(cx: &mut TestAppContext) {
    let (window, core) = open(ActiveNav::Settings, cx);
    let grew = grew(&window, &core, cx, |app, cx| {
        app.settings_tab = SettingsTab::AiEngine;
        app.invalidate_each(Dirty::settings(), cx);
    });
    assert_eq!(grew, root_and_stage());
}

#[gpui::test]
fn queue_reorder_renders_only_queue_views(cx: &mut TestAppContext) {
    let (window, core) = open(ActiveNav::Queue, cx);
    let grew = grew(&window, &core, cx, |app, cx| app.invalidate(Dirty::Queue, cx));
    let allowed = [ViewKey::Root, ViewKey::Slot(NativeSlot::Stage), ViewKey::Slot(NativeSlot::UpNext)];
    assert!(grew.keys().all(|k| allowed.contains(k)), "{grew:?}");
    assert_eq!(grew.get(&ViewKey::Slot(NativeSlot::Stage)), Some(&1), "{grew:?}");
}

#[gpui::test]
fn settings_ignores_position_ticks_and_idle(cx: &mut TestAppContext) {
    ticks_leave_page_alone(ActiveNav::Settings, &[Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent, Dirty::Meter], cx);
}

#[gpui::test]
fn radio_ignores_position_ticks_and_idle(cx: &mut TestAppContext) {
    ticks_leave_page_alone(ActiveNav::LiveRadio, &[Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent, Dirty::Meter], cx);
}

/// The queue page shows the clock and the played percent, so only the seek-bar column and the meters pass it by.
#[gpui::test]
fn queue_ignores_bar_column_ticks_and_idle(cx: &mut TestAppContext) {
    ticks_leave_page_alone(ActiveNav::Queue, &[Dirty::BarColumn, Dirty::Meter], cx);
}

fn ticks_leave_page_alone(nav: ActiveNav, ticks: &[Dirty], cx: &mut TestAppContext) {
    let (window, core) = open(nav, cx);
    let stage = ViewKey::Slot(NativeSlot::Stage);
    for d in ticks {
        let grew = grew(&window, &core, cx, |app, cx| app.invalidate(d.clone(), cx));
        assert!(!grew.contains_key(&stage), "{d:?} redrew the page: {grew:?}");
    }
    let idle = grew(&window, &core, cx, |app, cx| {
        app.on_tick(cx);
    });
    assert!(idle.is_empty(), "{idle:?}");
}
