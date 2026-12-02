//! The region table on a live app, and what the whole app redraws on a fake core.

use super::{Dirty, Region};
use crate::library_view::LibraryPages;
use crate::render_counters::{LayerKind, RenderCounters, ViewKey};
use crate::state::test_boot::{headless, settle};
use crate::state::{ActiveNav, OrbisApp};
use gpui::{TestAppContext, WindowHandle};
use orbis_deck::NativeSlot;
use orbis_types::{CoreEvent, QueryHandle};
use std::collections::BTreeMap;

fn has(app: &OrbisApp, d: Dirty, k: &ViewKey) -> bool {
    app.dirty_regions(d).contains(k)
}

#[gpui::test]
fn dirty_regions_table(cx: &mut TestAppContext) {
    use LayerKind as L;
    use NativeSlot as S;
    use ViewKey as K;
    let (window, _core) = headless(cx);
    window
        .update(cx, |app, _, _| {
            let (stage, sidebar) = (K::Slot(S::Stage), K::Slot(S::Sidebar));
            for nav in [ActiveNav::Albums, ActiveNav::Queue] {
                let queue = nav == ActiveNav::Queue;
                app.nav = nav;
                let app = &*app;
                // Position and meter ticks never redraw the root pass's own view, the sidebar or the player meta.
                for d in [Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent, Dirty::Meter] {
                    for k in [&K::Root, &sidebar, &K::PlayerMeta] {
                        assert!(!has(app, d.clone(), k), "{d:?} redraws {k:?}");
                    }
                }
                assert!(has(app, Dirty::ClockSecond, &K::PlayerClock));
                assert_eq!(has(app, Dirty::ClockSecond, &stage), queue);
                assert!(has(app, Dirty::BarColumn, &K::PlayerClock) && !has(app, Dirty::BarColumn, &stage));
                assert_eq!(has(app, Dirty::PlayedPercent, &stage), queue);
                assert!(!has(app, Dirty::PlayedPercent, &K::PlayerClock));
                assert!(has(app, Dirty::Transport, &K::PlayerTransport) && has(app, Dirty::Transport, &stage));
                for k in [&K::PlayerMeta, &K::PlayerClock, &K::PlayerRight] {
                    assert!(!has(app, Dirty::Transport, k), "Transport redraws {k:?}");
                }
                assert!(has(app, Dirty::Transport, &K::Layer(L::MiniPlayer)));
                assert_eq!(has(app, Dirty::Transport, &sidebar), app.session.slots.logo_pulse);
                assert!(has(app, Dirty::Track, &K::PlayerMeta) && has(app, Dirty::Track, &K::Slot(S::UpNext)) && has(app, Dirty::Track, &stage));
                assert!(!has(app, Dirty::Track, &sidebar));
                assert!(has(app, Dirty::Volume, &K::PlayerRight) && has(app, Dirty::Volume, &K::Layer(L::MiniPlayer)));
                assert!(!has(app, Dirty::Volume, &stage) && !has(app, Dirty::Volume, &K::PlayerClock));
                assert!(has(app, Dirty::Queue, &stage) && has(app, Dirty::Queue, &K::Slot(S::UpNext)));
                assert!(!has(app, Dirty::Queue, &K::PlayerClock) && !has(app, Dirty::Queue, &sidebar));
                // The fidelity pill sits in the player's right cluster.
                assert!(has(app, Dirty::Fidelity, &K::PlayerRight) && has(app, Dirty::Fidelity, &K::Slot(S::FidelityPill)));
                assert!(!has(app, Dirty::Fidelity, &K::PlayerMeta) && !has(app, Dirty::Volume, &K::PlayerMeta));
                assert!(!has(app, Dirty::Fidelity, &stage));
                assert!(has(app, Dirty::Library, &stage) && !has(app, Dirty::Library, &sidebar) && !has(app, Dirty::Library, &K::PlayerClock));
                assert!(has(app, Dirty::Nav, &sidebar) && has(app, Dirty::Nav, &stage) && has(app, Dirty::Nav, &K::Layer(L::Titlebar)));
                assert!(has(app, Dirty::Toast, &K::Layer(L::Toast)) && !has(app, Dirty::Toast, &stage));
                assert_eq!(app.dirty_regions(Dirty::Layer(L::Modal)), Region::of(&K::Layer(L::Modal)));
                assert_eq!(app.dirty_regions(Dirty::Local(K::PlayerClock)), Region::of(&K::PlayerClock));
                assert!(has(app, Dirty::Local(K::Slot(S::Queue)), &K::Slot(S::Queue)));
                assert_eq!(has(app, Dirty::Local(K::Slot(S::Queue)), &stage), queue);
                assert!(has(app, Dirty::Meter, &K::Slot(S::VuRack)) && has(app, Dirty::Meter, &K::Layer(L::MiniPlayer)));
                assert_eq!(app.dirty_regions(Dirty::Mod("clock".into())), Region::MOD_ALL);
                assert_eq!(app.dirty_regions(Dirty::All), Region::ALL);
            }
        })
        .expect("window open");
}

pub(super) fn counters(window: &WindowHandle<OrbisApp>, cx: &mut TestAppContext) -> RenderCounters {
    window.read_with(cx, |app, _| app.counters.clone()).expect("window open")
}

/// The root pass and the stage view: what a stage-only change draws on the studio-reference layout.
fn root_and_stage() -> BTreeMap<ViewKey, u32> {
    BTreeMap::from([(ViewKey::Root, 1), (ViewKey::Slot(NativeSlot::Stage), 1)])
}

#[gpui::test]
fn idle_renders_nothing(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    for _ in 0..100 {
        window.update(cx, |app, _, cx| app.on_tick(cx)).expect("window open");
        cx.run_until_parked();
    }
    settle(cx, &core);
    let grew = counters.since(&before);
    assert!(grew.is_empty(), "{grew:?}");
}

#[gpui::test]
fn snapshot_without_changes_renders_nothing(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    // The first snapshot brings the UI to the fake core's whole state; the same one again changes nothing.
    core.update(|_| {});
    settle(cx, &core);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    core.update(|_| {});
    settle(cx, &core);
    let grew = counters.since(&before);
    assert!(grew.is_empty(), "{grew:?}");
}

#[gpui::test]
fn queue_change_renders_only_queue_views(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.nav = ActiveNav::Queue;
            app.invalidate(Dirty::Nav, cx);
        })
        .expect("window open");
    core.update(|_| {});
    settle(cx, &core);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    core.update(|s| s.queue_rev += 1);
    settle(cx, &core);
    assert_eq!(counters.since(&before), root_and_stage());
}

#[gpui::test]
fn library_landed_renders_only_the_stage(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    // Readers that never answer keep the tracks listing opening, so the catalog change must repaint its page.
    let (tx, _never_read) = async_channel::unbounded();
    window
        .update(cx, |app, _, cx| {
            app.pages = LibraryPages::new(&QueryHandle(tx));
            app.pages.tracks.want(0..10, cx);
        })
        .expect("window open");
    settle(cx, &core);
    let counters = counters(&window, cx);
    let before = counters.snapshot();
    core.emit(CoreEvent::LibraryUpdated { track_count: 200 });
    settle(cx, &core);
    assert_eq!(counters.since(&before), root_and_stage());
}
