use super::*;

#[test]
fn anchors_top_left_and_clamps_to_screen_bounds() {
    let screen = WindowFrame {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };
    let full = WindowFrame {
        x: 40.0,
        y: 20.0,
        w: 1360.0,
        h: 860.0,
    };
    let mini = anchor_top_left_frame(full, 368.0, 92.0, screen);
    assert_eq!(mini.x, 40.0);
    assert_eq!(mini.y, 788.0);
    assert_eq!(mini.y + mini.h, full.y + full.h);

    let off_edge = WindowFrame {
        x: 1300.0,
        y: 40.0,
        w: 368.0,
        h: 92.0,
    };
    let clamped = anchor_top_left_frame(off_edge, 368.0, 92.0, screen);
    assert_eq!(clamped.x, 1440.0 - 368.0 - SCREEN_EDGE_PAD);
    assert_eq!(clamped.y, 40.0);
}
