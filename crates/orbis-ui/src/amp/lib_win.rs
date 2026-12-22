//! The library window: tree, artist and album panes, search box, track table and buttons, laid out in skin pixels for any size.

use super::art::{Art, GLYPH, LIGHT, Rect, SHADE, TitleIcon, inside};

pub const ROW_H: i32 = 16;
pub const TITLE_H: i32 = 18;
pub const HEAD_H: i32 = 17;
const BAR_W: i32 = 13;
pub const FOOT_H: i32 = 26;
pub const THUMB: i32 = 28;
pub const MIN_W: i32 = 450;
/// As low as the main window.
pub const MIN_H: i32 = 116;
/// Below this height there is no room for the artist and album panes.
const PANES_H: i32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Tree,
    Artists,
    Albums,
    Tracks,
}

impl Pane {
    pub const ALL: [Self; 4] = [Self::Tree, Self::Artists, Self::Albums, Self::Tracks];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Title,
    Close,
    Row(Pane, u64),
    Scroll(Pane),
    Head(usize),
    Search,
    Play,
    Enqueue,
    PlayAll,
    EnqueueAll,
    Grip,
}

pub const KEYS: [(Hit, i32, i32, &str); 4] =
    [(Hit::Play, 0, 40, "PLAY"), (Hit::Enqueue, 44, 52, "ENQUEUE"), (Hit::PlayAll, 104, 54, "PLAY ALL"), (Hit::EnqueueAll, 162, 68, "ENQUEUE ALL")];

/// Window size in skin pixels, and the first row shown and row count of each pane.
#[derive(Debug, Clone, Copy, Default)]
pub struct Geometry {
    pub w: i32,
    pub h: i32,
    pub top: [u64; 4],
    pub len: [u64; 4],
}

impl Geometry {
    fn left(&self) -> i32 {
        (self.w / 5).clamp(110, 190) + 14
    }

    fn split(&self) -> i32 {
        if self.h < PANES_H { TITLE_H - 2 } else { TITLE_H + 4 + (self.h - TITLE_H - FOOT_H) * 2 / 5 }
    }

    /// The whole pane with its header and scroll bar; no height when it is left out.
    pub fn pane(&self, p: Pane) -> Rect {
        let (y, x) = (TITLE_H + 4, self.left());
        let (half, upper) = ((self.w - x - 8 - 6) / 2, (self.split() - y).max(0));
        match p {
            Pane::Tree => [8, y, x - 14, self.h - y - FOOT_H],
            Pane::Artists => [x, y, half, upper],
            Pane::Albums => [x + half + 6, y, self.w - 8 - x - half - 6, upper],
            Pane::Tracks => [x, self.split() + 28, self.w - 8 - x, self.h - self.split() - 28 - FOOT_H],
        }
    }

    /// The part of a pane that shows rows.
    pub fn body(&self, p: Pane) -> Rect {
        let [x, y, w, h] = self.pane(p);
        let head = if p == Pane::Tree { 0 } else { HEAD_H };
        [x, y + head, w - BAR_W, (h - head).max(0)]
    }

    pub fn bar(&self, p: Pane) -> Rect {
        let [x, y, w, h] = self.body(p);
        [x + w, y, BAR_W, h]
    }

    pub fn search(&self) -> Rect {
        [self.left() + 46, self.split() + 6, (self.w - self.left() - 60).min(220), 17]
    }

    pub fn rows(&self, p: Pane) -> u64 {
        if self.pane(p)[3] == 0 { 0 } else { (self.body(p)[3] / ROW_H).max(1) as u64 }
    }

    pub fn max_top(&self, p: Pane) -> u64 {
        self.len[p as usize].saturating_sub(self.rows(p))
    }

    /// First row of `p` for its scroll thumb held at `y`.
    pub fn top_at(&self, p: Pane, y: i32) -> u64 {
        let [_, y0, _, h] = self.bar(p);
        let t = (f64::from(y - y0 - THUMB / 2) / f64::from((h - THUMB).max(1))).clamp(0.0, 1.0);
        (t * self.max_top(p) as f64).round() as u64
    }

    /// Columns of the track table: left edge and width inside its body.
    pub fn columns(&self) -> [(i32, i32); 5] {
        let w = self.body(Pane::Tracks)[2];
        let names = w - 44;
        let edges = [0, names * 28 / 100, names * 62 / 100, names * 86 / 100, names, w];
        std::array::from_fn(|i| (edges[i], edges[i + 1] - edges[i]))
    }

    pub fn key(&self, i: usize) -> Rect {
        [self.left() + KEYS[i].1, self.h - 21, KEYS[i].2, 15]
    }

    /// Where the `N items [time]` line starts.
    pub fn status(&self) -> Rect {
        let x = self.left() + 238;
        [x, self.h - 21, (self.w - x - 22).max(0), 15]
    }

    pub fn pane_at(&self, x: i32, y: i32) -> Option<Pane> {
        Pane::ALL.into_iter().find(|p| inside(self.pane(*p), x, y))
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if y < TITLE_H {
            return Some(if x >= self.w - 16 { Hit::Close } else { Hit::Title });
        }
        if inside([self.w - 18, self.h - 18, 18, 18], x, y) {
            return Some(Hit::Grip);
        }
        if inside(self.search(), x, y) {
            return Some(Hit::Search);
        }
        if let Some(i) = (0..KEYS.len()).find(|i| inside(self.key(*i), x, y)) {
            return Some(KEYS[i].0);
        }
        let p = self.pane_at(x, y)?;
        let [bx, by, bw, bh] = self.body(p);
        if y < by {
            let col = |c: &(i32, i32)| x - bx >= c.0 && x - bx < c.0 + c.1;
            return (p == Pane::Tracks).then(|| self.columns().iter().position(col).map(Hit::Head)).flatten();
        }
        if x >= bx + bw {
            return Some(Hit::Scroll(p));
        }
        let row = self.top[p as usize] + ((y - by) / ROW_H) as u64;
        (row < self.len[p as usize] && (y - by) / ROW_H < bh / ROW_H).then_some(Hit::Row(p, row))
    }
}

/// Where a page stands that is open over a `w` x `h` library: all but the title bar, the edges and the corner.
pub fn page_well(w: i32, h: i32) -> Rect {
    [8, TITLE_H + 2, w - 16, h - TITLE_H - 20]
}

fn case(w: i32, h: i32, title: &str, focused: bool, down: Option<Hit>) -> Art {
    let mut a = Art::default();
    a.body(w, h);
    a.title(w, title, 18, !focused);
    a.title_key([w - 14, 4, 9, 9], TitleIcon::Close, down == Some(Hit::Close));
    a
}

/// The window around Settings.
pub fn draw_page(w: i32, h: i32, down: Option<Hit>) -> Art {
    let mut a = case(w, h, "ORBIS SETTINGS", true, down);
    a.well(page_well(w, h));
    a.grip(w, h);
    a
}

pub fn draw(g: &Geometry, focused: bool, down: Option<Hit>) -> Art {
    let mut a = case(g.w, g.h, "ORBIS LIBRARY", focused, down);
    for p in Pane::ALL.into_iter().filter(|p| g.pane(*p)[3] > 0) {
        a.well(g.pane(p));
        let ([x, y, w, _], [bx, by, bw, bh]) = (g.pane(p), g.bar(p));
        if p != Pane::Tree {
            a.grad([x, y, w, HEAD_H - 1], 0x5c_5c88, 0x40_4062);
            a.frame([x, y, w, HEAD_H - 1], LIGHT, SHADE);
        }
        a.fill(bx, by, bw, bh, 0x23_2338);
        if g.max_top(p) > 0 && bh > THUMB {
            let at = (g.top[p as usize].min(g.max_top(p)) as f64 / g.max_top(p) as f64 * f64::from(bh - THUMB)).round() as i32;
            a.thumb([bx, by + at, bw, THUMB], down == Some(Hit::Scroll(p)));
            for i in 0..3 {
                a.fill(bx + 4, by + at + 11 + i * 2, bw - 8, 1, GLYPH);
            }
        }
    }
    let [x, y, ..] = g.pane(Pane::Tracks);
    for (cx, _) in g.columns().into_iter().skip(1) {
        a.fill(x + cx - 1, y + 1, 1, HEAD_H - 3, SHADE);
        a.fill(x + cx, y + 1, 1, HEAD_H - 3, LIGHT);
    }
    a.well(g.search());
    for (i, (hit, _, _, label)) in KEYS.into_iter().enumerate() {
        a.label_key(g.key(i), label, None, down == Some(hit));
    }
    a.grip(g.w, g.h);
    a
}
