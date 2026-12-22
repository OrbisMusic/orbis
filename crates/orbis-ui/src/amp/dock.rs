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

/// `f` moved the least that puts it on `screen`; its top left corner wins when it is too big.
pub fn keep_inside(f: WindowFrame, screen: &WindowFrame) -> WindowFrame {
    let y = f.y.max(screen.y).min(top(screen) - f.h);
    WindowFrame { x: f.x.min(right(screen) - f.w).max(screen.x), y, ..f }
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

/// Adds a window of `size` under the main one (`all[0]`), pushing down what is docked there, or after the whole stack when
/// `last`. Only the first `small` windows make up that stack. All that is docked moves up if the screen ends too soon.
pub fn insert_below(all: &mut Vec<WindowFrame>, small: usize, last: bool, size: (f64, f64), screen: &WindowFrame) {
    let stack = chain(&all[..small], 0, above);
    let y = if last { stack.iter().map(|i| all[*i].y).fold(all[0].y, f64::min) } else { all[0].y };
    let new = all.len();
    all.push(WindowFrame { x: all[0].x, y, w: size.0, h: 0.0 });
    resize(all, new, size.0, size.1);
    let group = attached(all, 0);
    let low = group.iter().map(|i| all[*i].y).fold(f64::INFINITY, f64::min);
    let high = group.iter().map(|i| top(&all[*i])).fold(f64::NEG_INFINITY, f64::max);
    let up = (screen.y - low).min(top(screen) - high).max(0.0);
    group.into_iter().for_each(|i| all[i].y += up);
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

/// `f` resized by its bottom right corner, whose edges jump to those of a near window or of the screen.
pub fn stretch(f: WindowFrame, fixed: &[WindowFrame], screen: &WindowFrame, dw: f64, dh: f64, min: (f64, f64)) -> WindowFrame {
    let (x1, y0) = (right(&f) + dw, f.y - dh);
    let (mut xs, mut ys) = (vec![right(screen)], vec![screen.y]);
    for g in fixed {
        if overlap(y0, top(&f), g.y, top(g), SNAP) {
            xs.extend([g.x, right(g)]);
        }
        if overlap(f.x, x1, g.x, right(g), SNAP) {
            ys.extend([g.y, top(g)]);
        }
    }
    let pull = |at: f64, to: Vec<f64>| to.into_iter().filter(|t| (t - at).abs() <= SNAP).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(at);
    let (w, h) = ((pull(x1, xs) - f.x).max(min.0), (top(&f) - pull(y0, ys)).max(min.1));
    WindowFrame { x: f.x, y: top(&f) - h, w, h }
}

/// A `w` x `h` window docked to `column` (the main window first), tops level: on the right, or on the left when `left` asks
/// for it or only that side has the room. Without room on either side it gets narrower, down to `min_w`.
pub fn beside_column(column: &[WindowFrame], (w, h): (f64, f64), min_w: f64, left: bool, screen: &WindowFrame) -> WindowFrame {
    let x0 = column.iter().map(|f| f.x).fold(f64::INFINITY, f64::min);
    let x1 = column.iter().map(right).fold(f64::NEG_INFINITY, f64::max);
    let (room_left, room_right) = (x0 - screen.x, right(screen) - x1);
    let left = room_left > room_right && room_right < w || left && room_left >= w;
    let w = w.min(if left { room_left } else { room_right }).max(min_w);
    let y = column.first().map_or(screen.y, top) - h;
    keep_inside(WindowFrame { x: if left { x0 - w } else { x1 }, y, w, h }, screen)
}

/// Where the main window and the playlist go when the skin starts: stacked, and in the middle of `at` together with the library
/// (`lib_w` wide) that may open on their right.
pub fn first_layout(at: &WindowFrame, sizes: [(f64, f64); 2], lib_w: f64, screen: &WindowFrame) -> [WindowFrame; 2] {
    let (w, h) = (sizes[0].0 + lib_w, sizes.iter().map(|s| s.1).sum::<f64>());
    let all = keep_inside(WindowFrame { x: at.x + (at.w - w) / 2.0, y: at.y + (at.h - h) / 2.0, w, h }, screen);
    let mut y = top(&all);
    sizes.map(|(w, h)| {
        y -= h;
        WindowFrame { x: all.x, y, w, h }
    })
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
    fn the_equalizer_opens_between_and_the_playlist_at_the_end() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        let (main, list, lib) = (f(100.0, 600.0, 275.0, 116.0), f(100.0, 368.0, 275.0, 232.0), f(375.0, 368.0, 550.0, 348.0));
        let mut d = vec![main, list, lib];
        insert_below(&mut d, 2, false, (275.0, 116.0), &screen);
        assert_eq!(d, [main, f(100.0, 252.0, 275.0, 232.0), lib, f(100.0, 484.0, 275.0, 116.0)]);
        // Hiding it closes the gap.
        resize(&mut d, 3, 275.0, 0.0);
        assert_eq!(d[..3], [main, list, lib]);
        let mut d = vec![main, f(100.0, 484.0, 275.0, 116.0), lib];
        insert_below(&mut d, 2, true, (275.0, 232.0), &screen);
        assert_eq!(d[3], f(100.0, 252.0, 275.0, 232.0));
    }

    #[test]
    fn the_stack_moves_up_when_the_screen_ends_too_soon() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        let mut d = vec![f(100.0, 100.0, 275.0, 116.0)];
        insert_below(&mut d, 1, true, (275.0, 232.0), &screen);
        assert_eq!(d, [f(100.0, 232.0, 275.0, 116.0), f(100.0, 0.0, 275.0, 232.0)]);
    }

    #[test]
    fn a_window_comes_back_on_screen() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        assert_eq!(keep_inside(f(1275.0, 316.0, 700.0, 300.0), &screen), f(740.0, 316.0, 700.0, 300.0));
        assert_eq!(keep_inside(f(50.0, -80.0, 275.0, 232.0), &screen), f(50.0, 0.0, 275.0, 232.0));
    }

    #[test]
    fn the_library_docks_beside_the_column_and_never_over_it() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        let dock = |x: f64, w: f64, left: bool| {
            let column = [f(x, 600.0, 275.0, 116.0), f(x, 368.0, 275.0, 232.0)];
            let l = beside_column(&column, (w, 348.0), 450.0, left, &screen);
            assert_eq!((l.y, l.h), (368.0, 348.0));
            assert_eq!(attached(&[column[0], column[1], l], 0).len(), 3);
            (l.x, l.w)
        };
        assert_eq!(dock(100.0, 550.0, false), (375.0, 550.0));
        assert_eq!(dock(800.0, 550.0, false), (250.0, 550.0), "no room on the right");
        assert_eq!(dock(600.0, 550.0, true), (50.0, 550.0));
        assert_eq!(dock(500.0, 900.0, false), (775.0, 665.0), "narrower than asked, but not over the main window");
    }

    #[test]
    fn the_corner_snaps_to_the_bottom_of_each_docked_window() {
        let screen = f(0.0, 0.0, 1440.0, 900.0);
        let (d, min) = (desk(), (450.0, 116.0));
        let to = |dw: f64, dh: f64| stretch(d[3], &d[..3], &screen, dw, dh, min);
        assert_eq!(to(-100.0, -111.0), f(375.0, 368.0 - 5.0, 600.0, 464.0 - 111.0));
        assert_eq!(to(0.0, -224.0), f(375.0, 484.0, 700.0, 232.0), "main and equalizer");
        assert_eq!(to(0.0, -355.0), f(375.0, 600.0, 700.0, 116.0), "main alone");
        assert_eq!(to(-600.0, -460.0), f(375.0, 600.0, 450.0, 116.0), "no smaller than the least size");
        assert_eq!(to(361.0, 0.0), f(375.0, 252.0, 1065.0, 464.0), "the screen's edge");
    }

    #[test]
    fn the_first_layout_stacks_in_the_middle_and_fits_the_screen() {
        let screen = f(0.0, 0.0, 1440.0, 875.0);
        let sizes = [(275.0, 116.0), (275.0, 232.0)];
        let l = first_layout(&f(40.0, 20.0, 1360.0, 860.0), sizes, 550.0, &screen);
        assert_eq!(l, [f(307.5, 508.0, 275.0, 116.0), f(307.5, 276.0, 275.0, 232.0)]);
        assert_eq!(first_layout(&f(1300.0, -300.0, 200.0, 200.0), sizes, 550.0, &screen)[1], f(615.0, 0.0, 275.0, 232.0));
    }
}
