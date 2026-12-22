//! Winamp's magnetic windows, as geometry on AppKit frames (origin bottom-left, y up). Follows MacAmp's rules (MIT, see NOTICE).

use crate::mini_player::WindowFrame;

/// Distance at which an edge jumps to another one.
const SNAP: f64 = 10.0;

fn overlap(a0: f64, a1: f64, b0: f64, b1: f64, slack: f64) -> bool {
    a0 < b1 + slack && b0 < a1 + slack
}

fn right(f: &WindowFrame) -> f64 {
    f.x + f.w
}

fn top(f: &WindowFrame) -> f64 {
    f.y + f.h
}

fn beside(a: &WindowFrame, b: &WindowFrame) -> bool {
    (right(a) - b.x).abs() <= 1.0 && overlap(a.y, top(a), b.y, top(b), 0.0)
}

fn above(a: &WindowFrame, b: &WindowFrame) -> bool {
    (a.y - top(b)).abs() <= 1.0 && overlap(a.x, right(a), b.x, right(b), 0.0)
}

/// `from` and every frame reached from it through `linked` pairs.
fn chain(all: &[WindowFrame], from: usize, linked: impl Fn(&WindowFrame, &WindowFrame) -> bool) -> Vec<usize> {
    let mut found = vec![from];
    let mut next = 0;
    while let Some(&i) = found.get(next) {
        next += 1;
        for j in 0..all.len() {
            if !found.contains(&j) && linked(&all[i], &all[j]) {
                found.push(j);
            }
        }
    }
    found
}

/// The windows that move with `from`: those touching it, directly or through others.
pub fn attached(all: &[WindowFrame], from: usize) -> Vec<usize> {
    chain(all, from, |a, b| beside(a, b) || beside(b, a) || above(a, b) || above(b, a))
}

/// Resizes `all[i]` keeping its top-left corner; windows docked below or to the right of it follow its edge.
pub fn resize(all: &mut [WindowFrame], i: usize, w: f64, h: f64) {
    let f = all[i];
    let (dw, dh) = (w - f.w, h - f.h);
    let (below, beyond) = (chain(all, i, above), chain(all, i, beside));
    below.into_iter().skip(1).for_each(|j| all[j].y -= dh);
    beyond.into_iter().skip(1).for_each(|j| all[j].x += dw);
    all[i] = WindowFrame { x: f.x, y: f.y - dh, w, h };
}

/// The move `(dx, dy)` of the `moving` windows, bent to the nearest edge of another window or of the screen.
pub fn snap(moving: &[WindowFrame], fixed: &[WindowFrame], screen: &WindowFrame, dx: f64, dy: f64) -> (f64, f64) {
    let (mut best_x, mut best_y) = (SNAP + 1.0, SNAP + 1.0);
    let pull = |best: &mut f64, from: f64, to: f64| {
        if (to - from).abs() <= SNAP && (to - from).abs() < best.abs() {
            *best = to - from;
        }
    };
    for m in moving {
        let m = WindowFrame { x: m.x + dx, y: m.y + dy, ..*m };
        for f in fixed {
            if overlap(m.y, top(&m), f.y, top(f), SNAP) {
                for (from, to) in [(m.x, right(f)), (right(&m), f.x), (m.x, f.x), (right(&m), right(f))] {
                    pull(&mut best_x, from, to);
                }
            }
            if overlap(m.x, right(&m), f.x, right(f), SNAP) {
                for (from, to) in [(m.y, top(f)), (top(&m), f.y), (m.y, f.y), (top(&m), top(f))] {
                    pull(&mut best_y, from, to);
                }
            }
        }
        pull(&mut best_x, m.x, screen.x);
        pull(&mut best_x, right(&m), right(screen));
        pull(&mut best_y, m.y, screen.y);
        pull(&mut best_y, top(&m), top(screen));
    }
    let bend = |d: f64, best: f64| if best.abs() <= SNAP { d + best } else { d };
    (bend(dx, best_x), bend(dy, best_y))
}

/// Where the windows go when the skin starts: the three small ones stacked left of the library, inside `screen`. Returns the
/// frames in window order (main, equalizer, playlist, library).
pub fn first_layout(library: WindowFrame, small: [(f64, f64); 2], list_w: f64, list_h: impl Fn(f64) -> f64, screen: &WindowFrame) -> [WindowFrame; 4] {
    let [(w, h0), (_, h1)] = small;
    let x = (library.x - w).max(screen.x);
    let lib_w = library.w.min(right(screen) - x - w);
    let h = library.h.min(screen.h);
    let y1 = top(&library).clamp(screen.y + h, top(screen));
    let h2 = list_h(h - h0 - h1);
    let total = h0 + h1 + h2;
    [
        WindowFrame { x, y: y1 - h0, w, h: h0 },
        WindowFrame { x, y: y1 - h0 - h1, w, h: h1 },
        WindowFrame { x, y: y1 - total, w: list_w, h: h2 },
        WindowFrame { x: x + w, y: y1 - total, w: lib_w, h: total },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(x: f64, y: f64, w: f64, h: f64) -> WindowFrame {
        WindowFrame { x, y, w, h }
    }

    /// Main over the equalizer over the playlist, the library to their right, and one window apart.
    fn desk() -> Vec<WindowFrame> {
        vec![
            f(100.0, 600.0, 275.0, 116.0),
            f(100.0, 484.0, 275.0, 116.0),
            f(100.0, 252.0, 275.0, 232.0),
            f(375.0, 252.0, 700.0, 464.0),
            f(0.0, 0.0, 50.0, 50.0),
        ]
    }

    #[test]
    fn touching_windows_move_as_one_group() {
        assert_eq!(attached(&desk(), 0), [0, 1, 3, 2]);
        assert_eq!(attached(&desk(), 4), [4]);
    }

    #[test]
    fn shading_pulls_up_what_is_docked_below_and_doubling_pushes_what_is_beside() {
        let mut d = desk();
        resize(&mut d, 0, 275.0, 14.0);
        assert_eq!((d[0].y + d[0].h, d[0].y), (716.0, 702.0));
        assert_eq!((d[1].y + d[1].h, d[2].y + d[2].h), (702.0, 586.0));
        assert_eq!(d[3], desk()[3]);
        let mut d = desk();
        resize(&mut d, 0, 550.0, 232.0);
        assert_eq!((d[1].y + d[1].h, d[3].x), (484.0, 650.0));
        assert_eq!(d[4], desk()[4]);
    }

    #[test]
    fn a_drag_snaps_to_windows_and_screen_edges_only_when_near() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        let (m, fixed) = ([f(500.0, 300.0, 275.0, 116.0)], [f(100.0, 300.0, 275.0, 116.0)]);
        assert_eq!(snap(&m, &fixed, &screen, -118.0, 6.0), (-125.0, 0.0));
        assert_eq!(snap(&m, &fixed, &screen, -60.0, 40.0), (-60.0, 40.0));
        assert_eq!(snap(&m, &[], &screen, 660.0, 480.0), (665.0, 484.0));
        // Far below, the other window's left edge does not pull.
        assert_eq!(snap(&m, &fixed, &screen, -396.0, -200.0), (-396.0, -200.0));
    }

    #[test]
    fn the_first_layout_fits_the_screen_and_lines_up() {
        let screen = f(0.0, 0.0, 1440.0, 875.0);
        let l = first_layout(f(40.0, 20.0, 1360.0, 860.0), [(275.0, 116.0); 2], 275.0, |h| 116.0 + ((h - 116.0) / 29.0).floor() * 29.0, &screen);
        assert_eq!((l[0].x, l[3].x, l[3].x + l[3].w), (0.0, 275.0, 1440.0));
        assert_eq!((l[0].y + l[0].h, l[3].y + l[3].h), (875.0, 875.0));
        assert!((l[2].y - l[3].y).abs() < 0.1 && l[2].y >= 0.0);
        assert_eq!(attached(&l, 0).len(), 4);
    }
}
