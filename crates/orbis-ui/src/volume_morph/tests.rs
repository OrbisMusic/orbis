use super::*;

#[test]
fn spring_settles_on_target() {
    let mut s = Spring::default();
    for _ in 0..200 {
        s.step(1.0, 1.0 / 60.0, 260.0, 21.0);
    }
    assert_eq!(s.x, 1.0);
}

#[test]
fn external_change_peeks_open_but_hover_edit_does_not() {
    let mut m = VolumeMorph::default();
    m.step(40);
    assert!(m.peek_until.is_none());
    m.step(55);
    assert!(m.peek_until.is_some() && m.flash_at.is_some());
    let mut h = VolumeMorph { hovered: true, ..Default::default() };
    h.step(40);
    h.step(55);
    assert!(h.peek_until.is_none());
}
