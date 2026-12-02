//! Which views render, and how often, in the whole app on a fake core.

use crate::render_counters::ViewKey;
use crate::state::test_boot::headless;
use gpui::TestAppContext;
use orbis_deck::NativeSlot;

// The player bar is a row of the root pass; its parts are views only while a track is current (D6.5's
// `region_views::player_tests` covers them).
const PLACED: [NativeSlot; 2] = [NativeSlot::Sidebar, NativeSlot::Stage];

#[gpui::test]
fn headless_app_draws_every_placed_view_once(cx: &mut TestAppContext) {
    let (window, _core) = headless(cx);
    let counts = window.read_with(cx, |app, _| app.counters.snapshot()).expect("window open");
    let root = counts.get(&ViewKey::Root).copied().unwrap_or(0);
    assert!(root >= 1, "{counts:?}");
    for slot in PLACED {
        // Placed views draw on the first frame (plus any async catalog reads that land during boot settle).
        let n = counts.get(&ViewKey::Slot(slot)).copied().unwrap_or(0);
        assert!(n >= 1, "{slot:?} did not draw: {counts:?}");
    }
}
