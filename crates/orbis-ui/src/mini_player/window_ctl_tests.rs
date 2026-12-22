use super::*;

#[test]
fn anchors_top_left_and_clamps_to_screen_bounds() {
    let screen = WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
    let full = WindowFrame { x: 40.0, y: 20.0, w: 1360.0, h: 860.0 };
    let mini = anchor_top_left_frame(full, 368.0, 92.0, screen);
    assert_eq!((mini.x, mini.y, mini.y + mini.h), (40.0, 788.0, full.y + full.h));
    let off_edge = WindowFrame { x: 1300.0, y: 40.0, w: 368.0, h: 92.0 };
    let clamped = anchor_top_left_frame(off_edge, 368.0, 92.0, screen);
    assert_eq!((clamped.x, clamped.y), (1440.0 - 368.0 - SCREEN_EDGE_PAD, 40.0));
    // Non-finite inputs never panic.
    let nan_safe = anchor_top_left_frame(WindowFrame { x: f64::NAN, y: f64::INFINITY, w: 0.0, h: f64::NAN }, f64::NAN, f64::NAN, screen);
    assert!(nan_safe.x.is_finite() && nan_safe.y.is_finite() && nan_safe.w >= MINI_MIN_W);
}

#[test]
fn mini_size_limits_widen_for_custom_mod_sizes() {
    assert_eq!(mini_size_limits(368.0, 92.0), ((MINI_MIN_W, MINI_MIN_H), (MINI_MAX_W, MINI_MAX_H)));
    assert_eq!(mini_size_limits(640.0, 200.0).1, (640.0, 200.0));
    assert_eq!(mini_size_limits(240.0, 70.0).0, (240.0, 70.0));
}

#[test]
fn a_player_opened_at_the_edge_of_the_screen_goes_back_to_where_it_was() {
    let screen = WindowFrame { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 };
    let fit = |cur: WindowFrame, w: f64, anchor: Anchor| anchor_top_left_frame(WindowFrame { x: anchor.left(cur, w), ..cur }, w, cur.h, screen);
    for x in [12.0, 549.0, 1086.0] {
        let shut = WindowFrame { x, y: 100.0, w: 342.0, h: 394.0 };
        let open = fit(shut, 778.0, Anchor::Middle);
        assert!(open.x >= SCREEN_EDGE_PAD && open.x + open.w <= 1440.0 - SCREEN_EDGE_PAD, "{x}");
        assert_eq!(fit(open, 342.0, Anchor::At(x)), shut);
    }
    assert_eq!(Anchor::Left.left(WindowFrame { x: 7.0, ..screen }, 342.0), 7.0);
}
