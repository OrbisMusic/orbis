//! Which views render, and how often, in the whole app on a fake core.

use crate::render_counters::ViewKey;
use crate::state::test_boot::{headless, settle};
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

fn three_mixes() -> Vec<orbis_types::Mix> {
    (0..3)
        .map(|i| orbis_types::Mix {
            key: format!("genre:{i}"),
            art: i,
            first: "Daily Mix".into(),
            last: i.to_string(),
            genre: String::new(),
            description: String::new(),
            ids: vec!["t000".into()],
            cover_path: None,
        })
        .collect()
}

#[gpui::test]
fn hero_flips_by_itself_every_4s_unless_hovered_or_covered(cx: &mut TestAppContext) {
    let (window, _core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.mixes = three_mixes();
            app.session.feature_index = 0;
            let (start, secs) = (app.hero_shown_at, std::time::Duration::from_secs);
            assert_eq!(app.auto_advance_hero(start + secs(3), true, cx), secs(1));
            assert_eq!(app.session.feature_index, 0);
            let mut flips = Vec::new();
            for _ in 0..3 {
                let due = app.hero_shown_at + secs(4);
                app.auto_advance_hero(due, true, cx);
                flips.push(app.session.feature_index);
            }
            assert_eq!(flips, [1, 2, 0]);
            // Always slides in from the right, the wrap included.
            assert!(app.hero_settle.is_some_and(|s| s.from_px > 0.0));

            let due = app.hero_shown_at + secs(4);
            app.hero_hovered = true;
            app.auto_advance_hero(due, true, cx);
            app.hero_hovered = false;
            app.auto_advance_hero(due + secs(4), false, cx);
            app.karaoke_open = true;
            app.auto_advance_hero(due + secs(8), true, cx);
            assert_eq!(app.session.feature_index, 0);
            // Karaoke hides the hero without a hover-out event: the hold must not outlive it.
            app.hero_hovered = true;
            app.animate(std::time::Instant::now());
            assert!(!app.hero_hovered);
        })
        .expect("window open");
}

#[gpui::test]
fn home_hero_draws_edge_to_edge_behind_the_page_title(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, cx| {
            app.mixes = three_mixes();
            app.set_hero_slide(1);
            app.invalidate(crate::region_views::Dirty::All, cx);
        })
        .expect("window open");
    settle(cx, &core);
    let layout = window.read_with(cx, |app, _| app.layout).expect("window open");
    let mut vcx = gpui::VisualTestContext::from_window(window.into(), cx);
    let hero = vcx.debug_bounds("home-hero").expect("the hero drew");
    assert_eq!(f32::from(hero.origin.y), 0.0);
    assert_eq!(f32::from(hero.size.width), layout.bleed_w());
    assert_eq!(f32::from(hero.right()), layout.win_w);
}

#[gpui::test]
fn hero_slides_are_equally_tall_and_hold_their_text(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    window
        .update(cx, |app, _, _| {
            app.mixes = three_mixes();
            app.mixes[1].first = "Wednesday afternoon ".repeat(8);
            app.mixes[1].description = "Songs you haven't really heard, from the artists and genres you love. ".repeat(6);
            app.mixes[1].genre = "Progressive Psytrance ".repeat(8);
        })
        .expect("window open");
    for (win_w, base_size) in [(1500.0, 13.5), (1000.0, 13.5), (760.0, 13.5), (1500.0, 20.0), (760.0, 20.0)] {
        let mut heights = Vec::new();
        for slide in 0..2 {
            let vcx = gpui::VisualTestContext::from_window(window.into(), cx);
            vcx.simulate_resize(gpui::size(gpui::px(win_w), gpui::px(900.0)));
            window
                .update(cx, |app, _, cx| {
                    app.engine_ui.theme_metrics.base_size = base_size;
                    app.session.feature_index = slide;
                    app.invalidate(crate::region_views::Dirty::All, cx);
                })
                .expect("window open");
            settle(cx, &core);
            let mut vcx = gpui::VisualTestContext::from_window(window.into(), cx);
            let hero = vcx.debug_bounds("home-hero").expect("the hero drew");
            let badge = vcx.debug_bounds(["hero-badge-0", "hero-badge-1"][slide]).expect("the badge drew");
            let actions = vcx.debug_bounds(["hero-actions-0", "hero-actions-1"][slide]).expect("the buttons drew");
            assert!(badge.top() >= gpui::px(123.0), "slide {slide} at {win_w}/{base_size}: {badge:?} runs into the page title");
            assert!(actions.bottom() <= hero.bottom() - gpui::px(81.0), "slide {slide} at {win_w}/{base_size}: {actions:?} runs out of {hero:?}");
            heights.push(hero.size.height);
        }
        assert_eq!(heights[0], heights[1]);
    }
}
