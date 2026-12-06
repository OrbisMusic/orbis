#![allow(clippy::unwrap_used)]

use orbis_types::alpha::{AlphaIndex, AlphaTarget};
use orbis_types::library_query::{AlbumQuery, AlbumSort};
use orbis_ui::alpha_bar::{
    ALPHA_PEEK_MS, AlphaBarState, active_alpha_bucket, dock_weight, jump_scroll_y, nearest_populated_bucket, nearest_populated_slot, track_sort_text,
};
use orbis_ui::library_view::alpha::AlphaCache;
use orbis_ui::tracks::TrackSortColumn;
use std::time::{Duration, Instant};

#[test]
fn dock_weight_peaks_at_zero_and_decays_smoothly() {
    assert!((dock_weight(0.0) - 1.0).abs() < 1e-5);
    assert!(dock_weight(1.0) > dock_weight(2.0));
    assert!(dock_weight(2.0) > 0.0);
    assert_eq!(dock_weight(3.0), 0.0);
    assert_eq!(dock_weight(10.0), 0.0);
}

#[test]
fn active_alpha_bucket_uses_visible_item_else_index_fallback() {
    let mut offsets = [None; 27];
    offsets[0] = Some(0);
    offsets[1] = Some(3);
    offsets[13] = Some(20);
    assert_eq!(active_alpha_bucket(20, Some(2), &offsets), Some(2));
    assert_eq!(active_alpha_bucket(22, None, &offsets), Some(13));
    assert_eq!(active_alpha_bucket(0, None, &offsets), Some(0));
    assert_eq!(active_alpha_bucket(0, None, &[None; 27]), None);

    // DESC order: Z at row 0, M at row 10, A at row 20
    let mut desc = [None; 27];
    desc[26] = Some(0);
    desc[13] = Some(10);
    desc[1] = Some(20);
    assert_eq!(active_alpha_bucket(0, None, &desc), Some(26));
    assert_eq!(active_alpha_bucket(15, None, &desc), Some(13));
    assert_eq!(active_alpha_bucket(25, None, &desc), Some(1));
}

#[test]
fn nearest_populated_bucket_snaps_empty_slots_to_closest_section() {
    let mut offsets = [None; 27];
    offsets[1] = Some(0); // A
    offsets[5] = Some(12); // E
    assert_eq!(nearest_populated_bucket(1, &offsets), Some(1));
    assert_eq!(nearest_populated_bucket(0, &offsets), Some(1));
    assert_eq!(nearest_populated_bucket(2, &offsets), Some(1));
    assert_eq!(nearest_populated_bucket(3, &offsets), Some(5)); // equidistant 2 vs 2 -> prefers forward E
    assert_eq!(nearest_populated_bucket(4, &offsets), Some(5));
    assert_eq!(nearest_populated_bucket(26, &offsets), Some(5));
    assert_eq!(nearest_populated_bucket(5, &[None; 27]), None);
}

#[test]
fn nearest_populated_slot_handles_desc_order() {
    let mut offsets = [None; 27];
    offsets[26] = Some(0); // Z (slot 0 in DESC)
    offsets[22] = Some(10); // V (slot 4 in DESC)
    assert_eq!(nearest_populated_slot(0, false, &offsets), Some(26));
    assert_eq!(nearest_populated_slot(2, false, &offsets), Some(22)); // equidistant 2 vs 2 -> prefers downward slot V
    assert_eq!(nearest_populated_slot(10, false, &offsets), Some(22));
}

#[test]
fn pinned_bucket_holds_clicked_letter_until_scrolled_away_or_key_changes() {
    let mut st = AlphaBarState::default();
    st.pin_bucket(42, -500.0, 13);
    assert_eq!(st.active_pinned(42, -500.0), Some(13));
    assert_eq!(st.active_pinned(42, -501.5), Some(13));
    // Scrolling away clears the pin.
    assert_eq!(st.active_pinned(42, -520.0), None);
    // Re-pin then switch listing key clears the pin too.
    st.pin_bucket(42, -500.0, 13);
    assert_eq!(st.active_pinned(99, -500.0), None);
}

#[test]
fn jump_scroll_y_computes_row_offset_and_clamps_to_max() {
    assert_eq!(jump_scroll_y(0, 4, 240.0, 120.0, 2000.0), 0.0);
    assert_eq!(jump_scroll_y(2, 4, 240.0, 120.0, 2000.0), 0.0);
    assert_eq!(jump_scroll_y(8, 4, 240.0, 120.0, 2000.0), -(120.0 + 2.0 * 240.0 - 12.0));
    assert_eq!(jump_scroll_y(100, 4, 240.0, 120.0, 900.0), -900.0);
}

#[test]
fn alpha_bar_state_fades_in_on_peek_zooms_only_on_hover_and_settles_to_idle() {
    let mut st = AlphaBarState::default();
    let t0 = Instant::now();
    assert!(!st.step(None, t0));
    assert_eq!(st.opacity, 0.0);
    assert_eq!(st.hover_zoom, 0.0);

    // Scroll peek reveals bar without Dock zoom (`hover_zoom == 0.0`).
    st.bump_peek(t0);
    assert!(st.step(None, t0 + Duration::from_millis(16)));
    assert!(st.opacity > 0.0);
    assert_eq!(st.hover_zoom, 0.0);

    let mut now = t0;
    for _ in 0..40 {
        now += Duration::from_millis(16);
        st.step(None, now);
    }
    assert!((st.opacity - 1.0).abs() < 0.02);
    assert_eq!(st.hover_zoom, 0.0);

    // Hovering from hidden/shown brings opacity -> 1.0, hover_zoom -> 1.0, and glides focus.
    st.hovering = true;
    st.hover_pos = Some(5.0);
    assert!(st.step(Some(5.0), now + Duration::from_millis(16)));
    for _ in 0..40 {
        now += Duration::from_millis(16);
        st.step(Some(10.0), now);
    }
    assert!((st.hover_zoom - 1.0).abs() < 0.02);
    assert!(st.anim_focus.is_some_and(|f| (f - 10.0).abs() < 0.02));

    // Leaving hover shrinks hover_zoom back to 0.0 and eventually fades bar out.
    st.hovering = false;
    st.hover_pos = None;
    let after = now + Duration::from_millis(ALPHA_PEEK_MS + 10);
    assert!(st.step(None, after));
    let mut t = after;
    for _ in 0..80 {
        t += Duration::from_millis(16);
        st.step(None, t);
    }
    assert!(!st.step(None, t + Duration::from_millis(16)));
    assert_eq!(st.opacity, 0.0);
    assert_eq!(st.hover_zoom, 0.0);
    assert_eq!(st.anim_focus, None);
}

#[test]
fn alpha_cache_dedups_invalidates_and_drops_stale_replies() {
    let mut cache = AlphaCache::default();
    let non_alpha = AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByAdded, ..Default::default() });
    assert!(cache.begin(&non_alpha).is_none());

    let t = AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() });
    let e0 = cache.begin(&t).unwrap();
    assert!(cache.begin(&t).is_none());

    let mut idx = AlphaIndex::default();
    idx.offsets[1] = Some(0);
    assert!(cache.landed(e0, t.clone(), Some(idx.clone())));
    assert_eq!(cache.get(&t), Some(&idx));

    assert!(cache.invalidate());
    let e1 = cache.begin(&t).unwrap();
    assert!(!cache.landed(e0, t.clone(), Some(AlphaIndex::default())));
    assert_eq!(cache.get(&t), Some(&idx));
    assert!(!cache.landed(e1, t.clone(), Some(idx)));
}

#[test]
fn track_sort_text_maps_alpha_columns_and_skips_non_alpha() {
    let tr = orbis_types::Track {
        id: "t1".into(),
        title: "Blue in Green".into(),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: "Jazz".into(),
        duration: 327.0,
        sample_rate: 96_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: "/m/1.flac".into(),
    };
    assert_eq!(track_sort_text(&tr, TrackSortColumn::Title), Some("Blue in Green"));
    assert_eq!(track_sort_text(&tr, TrackSortColumn::Artist), Some("Miles Davis"));
    assert_eq!(track_sort_text(&tr, TrackSortColumn::Album), Some("Kind of Blue"));
    assert_eq!(track_sort_text(&tr, TrackSortColumn::Genre), Some("Jazz"));
    assert_eq!(track_sort_text(&tr, TrackSortColumn::Format), Some("FLAC"));
    for col in [TrackSortColumn::Index, TrackSortColumn::Duration, TrackSortColumn::Rating, TrackSortColumn::Plays] {
        assert_eq!(track_sort_text(&tr, col), None);
    }
}

#[test]
fn alpha_flash_triggers_and_decays_smoothly_to_none() {
    let mut st = AlphaBarState::default();
    let t0 = Instant::now();
    st.trigger_flash(77, 42);
    assert_eq!(st.flash.map(|f| (f.scroll_key, f.item_idx)), Some((77, 42)));
    assert!(st.step(None, t0 + Duration::from_millis(16)));
    assert!(st.flash.is_some_and(|f| f.strength < 1.0 && f.strength > 0.0));

    let mut now = t0;
    for _ in 0..80 {
        now += Duration::from_millis(16);
        st.step(None, now);
    }
    assert!(st.flash.is_none());
    assert!(!st.step(None, now + Duration::from_millis(16)));
}
