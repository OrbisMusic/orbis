//! The player bar's four parts redraw on their own: a position tick only the clock, play/pause only the transport,
//! a volume drag only the right cluster (and the titlebar's volume pill).

use super::Dirty;
use super::harness_tests::counters;
use super::layer_tests::{frame, only, quiet};
use super::marks;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::test_boot::{headless, settle, synthetic_track};
use crate::state::{ActiveNav, OrbisApp};
use gpui::{TestAppContext, WindowHandle};
use orbis_control::CoreFake;
use orbis_deck::NativeSlot;
use std::collections::BTreeMap;
use std::time::Duration;

fn parts() -> [ViewKey; 4] {
    [ViewKey::PlayerMeta, ViewKey::PlayerTransport, ViewKey::PlayerClock, ViewKey::PlayerRight]
}

/// One host tick with the facade's clock at `at`, as wall time moves it while playing.
fn tick(window: &WindowHandle<OrbisApp>, at: f64, cx: &mut TestAppContext) {
    window
        .update(cx, |app, _, cx| {
            app.audio.seek(at);
            app.on_tick(cx);
        })
        .expect("window open");
}

/// What redrew during one tick at `at`.
fn ticked(window: &WindowHandle<OrbisApp>, core: &CoreFake, at: f64, cx: &mut TestAppContext) -> BTreeMap<ViewKey, u32> {
    let counters = counters(window, cx);
    let before = counters.snapshot();
    tick(window, at, cx);
    settle(cx, core);
    counters.since(&before)
}

/// The app on `nav`, playing the first synthetic track at `at` seconds, once its row, lyrics probe and boot
/// animations have landed.
fn playing(nav: ActiveNav, at: f64, cx: &mut TestAppContext) -> (WindowHandle<OrbisApp>, CoreFake) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.nav = nav;
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    core.update(|s| {
        s.current_track = Some(synthetic_track(0));
        s.queue_len = 1;
        s.elapsed = at;
        s.playing = true;
    });
    settle(cx, &core);
    // A tick reads the rows that renders looked up; the first ones also probe the lyrics and fetch the queue.
    for _ in 0..200 {
        tick(&window, at, cx);
        settle(cx, &core);
        if window.read_with(cx, |app, _| app.current_track().is_some()).expect("window open") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..3 {
        tick(&window, at, cx);
        settle(cx, &core);
    }
    quiet(&window, cx);
    (window, core)
}

fn duration(window: &WindowHandle<OrbisApp>, cx: &mut TestAppContext) -> f64 {
    window.read_with(cx, |app, _| app.current_track().map(|t| t.duration)).expect("window open").expect("a current track")
}

#[gpui::test]
fn ten_position_ticks_render_only_the_player_clock(cx: &mut TestAppContext) {
    let (window, core) = playing(ActiveNav::Albums, 9.9, cx);
    let dur = duration(&window, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    // The clock redraws once per tick that shows a new second or column; every tick that shows anything new draws a
    // frame, and so a root pass.
    let (mut last, mut clock, mut roots) = (marks(9.9, dur), 0, 0);
    for i in 0..10 {
        let at = 10.0 + 0.25 * f64::from(i);
        let now = marks(at, dur);
        clock += u32::from(last.changes(now).any(|d| matches!(d, Dirty::ClockSecond | Dirty::BarColumn)));
        roots += u32::from(last.changes(now).next().is_some());
        last = now;
        tick(&window, at, cx);
        settle(cx, &core);
    }
    // 10 s to 12.25 s crosses at least the seconds 10, 11 and 12.
    assert!(clock >= 3, "{clock}");
    assert_eq!(counters.since(&before), BTreeMap::from([(ViewKey::Root, roots), (ViewKey::PlayerClock, clock)]));
}

#[gpui::test]
fn volume_drag_renders_only_player_right(cx: &mut TestAppContext) {
    let (window, core) = playing(ActiveNav::Albums, 10.0, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    window
        .update(cx, |app, _, cx| {
            app.vol_ui.dragging = true;
            app.set_volume(40);
            app.invalidate(Dirty::Volume, cx);
        })
        .expect("window open");
    for _ in 0..10 {
        frame(&window, cx);
    }
    window.update(cx, |app, _, _| app.vol_ui.dragging = false).expect("window open");
    settle(cx, &core);
    let grew = counters.since(&before);
    // The volume pill itself springs in the titlebar; the right cluster's fidelity tier may follow the volume.
    only(&grew, &[ViewKey::Root, ViewKey::PlayerRight, ViewKey::Layer(LayerKind::Titlebar)]);
    assert!(grew.contains_key(&ViewKey::PlayerRight), "{grew:?}");
}

#[gpui::test]
fn play_pause_renders_transport_only(cx: &mut TestAppContext) {
    let (window, core) = playing(ActiveNav::Albums, 10.0, cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    core.set_playing(false);
    settle(cx, &core);
    let grew = counters.since(&before);
    assert_eq!(grew.get(&ViewKey::PlayerTransport), Some(&1), "{grew:?}");
    for k in [ViewKey::PlayerMeta, ViewKey::PlayerClock, ViewKey::PlayerRight] {
        assert!(!grew.contains_key(&k), "{k:?} redrew: {grew:?}");
    }
}

#[gpui::test]
fn mini_player_clock_ticks_without_player_bar(cx: &mut TestAppContext) {
    let (window, core) = playing(ActiveNav::Albums, 9.9, cx);
    window
        .update(cx, |app, _, cx| {
            app.shell.workspace.layout = serde_json::from_slice(orbis_deck::shipped_bytes("layouts/mini-player.json").expect("shipped")).expect("layout");
            app.invalidate(Dirty::All, cx);
        })
        .expect("window open");
    settle(cx, &core);
    quiet(&window, cx);
    let grew = ticked(&window, &core, 10.2, cx);
    assert!(grew.contains_key(&ViewKey::Layer(LayerKind::MiniPlayer)), "{grew:?}");
    for k in parts() {
        assert!(!grew.contains_key(&k), "{k:?} redrew: {grew:?}");
    }
}

#[gpui::test]
fn queue_page_repaints_on_second_not_on_column(cx: &mut TestAppContext) {
    let (window, core) = playing(ActiveNav::Queue, 10.05, cx);
    let dur = duration(&window, cx);
    let start = marks(10.05, dur);
    // A later position in the same second and percent whose seek-bar head is one column on.
    let column = (1..19).map(|i| 10.05 + 0.05 * f64::from(i)).find(|at| start.changes(marks(*at, dur)).eq([Dirty::BarColumn]));
    let stage = ViewKey::Slot(NativeSlot::Stage);
    let grew = ticked(&window, &core, column.expect("a column step within the second"), cx);
    assert!(grew.contains_key(&ViewKey::PlayerClock) && !grew.contains_key(&stage), "{grew:?}");
    let grew = ticked(&window, &core, 11.05, cx);
    assert!(grew.contains_key(&ViewKey::PlayerClock) && grew.contains_key(&stage), "{grew:?}");
}
