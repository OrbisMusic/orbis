//! Which views render, and how often, in the whole app on a fake core.

use crate::render_counters::ViewKey;
use crate::state::test_boot::{headless, settle};
use gpui::TestAppContext;
use orbis_deck::NativeSlot;

const PLACED: [NativeSlot; 3] = [NativeSlot::Sidebar, NativeSlot::Stage, NativeSlot::PlayerBar];

#[gpui::test]
fn headless_app_draws_every_placed_view_once(cx: &mut TestAppContext) {
    let (window, _core) = headless(cx);
    let counts = window.read_with(cx, |app, _| app.counters.snapshot()).expect("window open");
    let root = counts.get(&ViewKey::Root).copied().unwrap_or(0);
    assert_eq!(root, 1, "{counts:?}");
    for slot in PLACED {
        // The facade's boot snapshot fills the first frame; no reply redraws anything after it.
        let n = counts.get(&ViewKey::Slot(slot)).copied().unwrap_or(0);
        assert_eq!(n, 1, "{slot:?} drew {n} times: {counts:?}");
    }
}

/// Today's behaviour, recorded so D6.5 can flip it: a position tick across a whole second rebuilds the root pass
/// and the whole player bar (D6.5: only `PlayerClock`).
#[gpui::test]
fn characterize_position_tick_today(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    core.set_elapsed(10.2);
    core.set_playing(true);
    settle(cx, &core);
    let counters = window.read_with(cx, |app, _| app.counters.clone()).expect("window open");
    let before = counters.snapshot();
    // The clock moves on to 11.5 s with no core event, as wall time does while playing.
    window
        .update(cx, |app, _, cx| {
            app.audio.seek(11.5);
            app.on_tick(cx);
        })
        .expect("window open");
    settle(cx, &core);
    let grew = counters.since(&before);
    assert!(grew.contains_key(&ViewKey::Root), "{grew:?}");
    assert!(grew.contains_key(&ViewKey::Slot(NativeSlot::PlayerBar)), "{grew:?}");
}
