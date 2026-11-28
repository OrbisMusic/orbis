use super::*;
use gpui::size;

#[test]
fn ease_standard_boundaries_and_monotonicity() {
    assert_eq!(ease_standard(0.0), 0.0);
    assert_eq!(ease_standard(1.0), 1.0);
    let mid = ease_standard(0.5);
    assert!(
        mid > 0.7 && mid < 0.85,
        "expected fast-out-slow-in midpoint, got {mid}"
    );
    let mut prev = 0.0;
    for i in 1..=20 {
        let cur = ease_standard(i as f32 / 20.0);
        assert!(cur >= prev);
        prev = cur;
    }
}

#[test]
fn play_and_pause_quads_match_geometry_invariants() {
    let (pl, pr) = morph_quads(0.0);
    assert_eq!(pl[1], pr[0]);
    assert_eq!(pl[2], pr[3]);
    assert_eq!(pr[1], pr[2]);
    let (ql, qr) = morph_quads(1.0);
    assert!(((ql[1].0 - ql[0].0) - (qr[1].0 - qr[0].0)).abs() < 1e-4);
    assert!(((ql[0].0 + qr[1].0) * 0.5 - 12.0).abs() < 1e-4);
}

#[test]
fn morph_state_snaps_on_mount_and_reverses_mid_flight() {
    let t0 = Instant::now();
    let mut state = MorphState::snapped(false, t0);
    assert_eq!(state.progress, 0.0);
    assert!(!state.advance(false, t0));
    assert!(state.advance(true, t0));
    let mid_time = t0 + Duration::from_millis(80);
    assert!(state.advance(true, mid_time));
    let mid_p = state.progress;
    assert!(mid_p > 0.0 && mid_p < 1.0);
    assert!(state.advance(false, mid_time));
    assert!((state.progress - mid_p).abs() < 1e-5);
    assert!(!state.advance(false, mid_time + Duration::from_secs(1)));
    assert_eq!(state.progress, 0.0);
}

#[test]
fn build_morph_path_handles_full_range() {
    let bounds = Bounds {
        origin: point(px(10.0), px(20.0)),
        size: size(px(16.0), px(16.0)),
    };
    for t in [0.0, 0.0005, 0.25, 0.5, 0.75, 1.0] {
        let _ = build_morph_path(bounds, t);
    }
}
