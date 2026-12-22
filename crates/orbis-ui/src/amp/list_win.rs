//! The playlist window: the queue as numbered rows, the pop-up button menus and the mini transport.

use super::art::{Art, GREEN, Rect, SHADE, TitleIcon, clock, inside, text_w};
use super::main_win::SHADE_H;

pub const MIN_W: i32 = 275;
pub const MIN_H: i32 = 116;
/// Resize steps, as wide and tall as the skin's border tiles.
pub const STEP_W: i32 = 25;
pub const STEP_H: i32 = 29;
pub const ROW_H: i32 = 13;
const TOP: i32 = 20;
const BOTTOM: i32 = 38;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Add,
    Rem,
    Sel,
    Misc,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    AddFolder,
    AddLibrary,
    RemoveAll,
    RemoveDuplicates,
    RemoveSelected,
    SelectAll,
    SelectNone,
    FileInfo,
    Undo,
    SaveList,
    OpenLists,
}

impl Menu {
    pub const ALL: [Self; 5] = [Self::Add, Self::Rem, Self::Sel, Self::Misc, Self::List];

    /// Two caption lines on the button, and its entries from top to bottom.
    pub fn spec(self) -> (&'static [&'static str], &'static [(Item, [&'static str; 2])]) {
        match self {
            Self::Add => (&["ADD"], &[(Item::AddLibrary, ["ADD", "LIB"]), (Item::AddFolder, ["ADD", "DIR"])]),
            Self::Rem => (&["REM"], &[(Item::RemoveAll, ["REM", "ALL"]), (Item::RemoveDuplicates, ["REM", "DUP"]), (Item::RemoveSelected, ["REM", "SEL"])]),
            Self::Sel => (&["SEL"], &[(Item::SelectNone, ["SEL", "ZERO"]), (Item::SelectAll, ["SEL", "ALL"])]),
            Self::Misc => (&["MISC"], &[(Item::Undo, ["UNDO", ""]), (Item::FileInfo, ["FILE", "INF"])]),
            Self::List => (&["LIST", "OPTS"], &[(Item::OpenLists, ["LOAD", "LIST"]), (Item::SaveList, ["SAVE", "LIST"])]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Title,
    Shade,
    Close,
    Row(u64),
    /// Below the last row.
    Blank,
    Scroll,
    Menu(Menu),
    Item(Item),
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    /// The picture skins' arrows: one row up or down.
    Step(bool),
    Grip,
}

pub const MINI: [Hit; 6] = [Hit::Prev, Hit::Play, Hit::Pause, Hit::Stop, Hit::Next, Hit::Eject];

/// Where the pointer is measured: window size in skin pixels, first row shown, rows in the queue, open menu.
#[derive(Debug, Clone, Copy, Default)]
pub struct Geometry {
    pub w: i32,
    pub h: i32,
    pub shade: bool,
    pub top: u64,
    pub len: u64,
    pub menu: Option<Menu>,
    /// A picture skin (Float, Cobalt): arrows under the scroll bar, and the foot's buttons a little lower.
    pub float: bool,
}

impl Geometry {
    pub fn list(&self) -> Rect {
        [12, TOP, self.w - 32, self.h - TOP - BOTTOM]
    }

    pub fn rows(&self) -> u64 {
        (self.list()[3] / ROW_H).max(1) as u64
    }

    pub fn max_top(&self) -> u64 {
        self.len.saturating_sub(self.rows())
    }

    pub fn scroll(&self) -> Rect {
        [self.w - 15, TOP, 8, self.h - TOP - BOTTOM]
    }

    /// First row for the scroll thumb held at `y`.
    pub fn top_at(&self, y: i32) -> u64 {
        let [_, y0, _, h] = self.scroll();
        let t = (f64::from(y - y0 - 9) / f64::from((h - 18).max(1))).clamp(0.0, 1.0);
        (t * self.max_top() as f64).round() as u64
    }

    pub fn button(&self, m: Menu) -> Rect {
        let x = match m {
            Menu::Add => 14,
            Menu::Rem => 43,
            Menu::Sel => 72,
            Menu::Misc => 101,
            Menu::List => self.w - 44,
        };
        [x - 1, self.h - if self.float { 25 } else { 30 }, 25, 18]
    }

    pub fn entry(&self, m: Menu, i: usize) -> Rect {
        let [x, y, w, h] = self.button(m);
        [x, y - (m.spec().1.len() - 1 - i) as i32 * h, w, h]
    }

    pub fn mini(&self, i: usize) -> Rect {
        [self.w - 144 + i as i32 * 9, self.h - if self.float { 15 } else { 17 }, 9, 9]
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        for (h, dx) in [(Hit::Shade, 20), (Hit::Close, 11)] {
            if inside([self.w - dx, 3, 9, 9], x, y) {
                return Some(h);
            }
        }
        if self.shade {
            return Some(Hit::Title);
        }
        if let Some(m) = self.menu {
            let at = (0..m.spec().1.len()).find(|&i| inside(self.entry(m, i), x, y));
            if let Some(i) = at {
                return Some(Hit::Item(m.spec().1[i].0));
            }
        }
        if y < TOP {
            return Some(Hit::Title);
        }
        if let Some(m) = Menu::ALL.into_iter().find(|m| inside(self.button(*m), x, y)) {
            return Some(Hit::Menu(m));
        }
        if let Some(i) = (0..MINI.len()).find(|&i| inside(self.mini(i), x, y)) {
            return Some(MINI[i]);
        }
        if self.float && inside([self.w - 16, self.h - 37, 10, 13], x, y) {
            return Some(Hit::Step(y >= self.h - 30));
        }
        if x >= self.w - 20 && y >= self.h - 20 {
            return Some(Hit::Grip);
        }
        if inside(self.scroll(), x, y) {
            return Some(Hit::Scroll);
        }
        let list = self.list();
        inside(list, x, y).then(|| {
            let row = self.top + ((y - list[1]) / ROW_H) as u64;
            if row < self.len { Hit::Row(row) } else { Hit::Blank }
        })
    }
}

/// The nearest size the border tiles allow.
pub fn snap_size(w: i32, h: i32) -> (i32, i32) {
    let step = |v: i32, min: i32, s: i32| min + ((v - min).max(0) + s / 2) / s * s;
    (step(w, MIN_W, STEP_W), step(h, MIN_H, STEP_H))
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub geo: Geometry,
    pub focused: bool,
    /// Shaded strip: the playing row.
    pub title: String,
    /// Length of the selected rows; `None` while it is unknown.
    pub selected_secs: Option<f64>,
    /// Seconds left in the queue.
    pub left_secs: f64,
    pub clock: Option<f64>,
    pub down: Option<Hit>,
}

pub fn draw(v: &View) -> Art {
    let mut a = Art::default();
    let g = &v.geo;
    let (w, h) = (g.w, if g.shade { SHADE_H } else { g.h });
    a.body(w, h);
    let keys = [(Hit::Shade, w - 20, TitleIcon::Shade), (Hit::Close, w - 11, TitleIcon::Close)];
    if g.shade {
        a.fill(4, 3, w - 28, 8, 0);
        let s: String = v.title.chars().take(((w - 32) / 5) as usize).collect();
        a.text(6, 5, &s, GREEN);
    } else {
        a.title(w, "ORBIS PLAYLIST", 23, !v.focused);
    }
    for (hit, x, icon) in keys {
        a.title_key([x, 3, 9, 9], icon, v.down == Some(hit));
    }
    if g.shade {
        return a;
    }
    a.well(g.list());
    // Scroll groove and thumb.
    let [sx, sy, sw, sh] = g.scroll();
    a.fill(sx, sy, sw, sh, SHADE);
    let at = if g.max_top() == 0 { 0 } else { (g.top.min(g.max_top()) as f64 / g.max_top() as f64 * f64::from(sh - 18)).round() as i32 };
    a.thumb([sx, sy + at, sw, 18], v.down == Some(Hit::Scroll));
    for i in 0..3 {
        a.fill(sx + 2, sy + at + 6 + i * 2, 4, 1, super::art::GLYPH);
    }
    for m in Menu::ALL {
        let r = g.button(m);
        two_lines(&mut a, r, m.spec().0, v.down == Some(Hit::Menu(m)));
    }
    // Times and mini transport.
    a.well([w - 144, h - 29, 92, 9]);
    let times = format!("{}/{}", v.selected_secs.map_or_else(|| "?".into(), clock), clock(v.left_secs));
    a.text(w - 142, h - 27, &times, GREEN);
    for (i, hit) in MINI.into_iter().enumerate() {
        let r = g.mini(i);
        mini_icon(&mut a, i, r[0] + 1, r[1] + 1, if v.down == Some(hit) { 0xff_ffff } else { 0xe8_d490 });
    }
    a.well([w - 87, h - 17, 35, 9]);
    if let Some(s) = v.clock.map(clock) {
        a.text(w - 53 - text_w(&s), h - 15, &s, GREEN);
    }
    a.grip(w, h);
    a
}

/// The open pop-up, drawn over the rows.
pub fn draw_menu(v: &View) -> Art {
    let mut a = Art::default();
    let g = &v.geo;
    if let Some(m) = g.menu {
        let entries = m.spec().1;
        let [x, y, w, h] = g.entry(m, 0);
        a.fill(x - 3, y - 1, w + 4, h * entries.len() as i32 + 2, super::art::EDGE);
        a.fill(x - 2, y, 1, h * entries.len() as i32, 0xc9_ab5e);
        for (i, (item, lines)) in entries.iter().enumerate() {
            let lines: &[&str] = if lines[1].is_empty() { &lines[..1] } else { lines };
            two_lines(&mut a, g.entry(m, i), lines, v.down == Some(Hit::Item(*item)));
        }
    }
    a
}

fn two_lines(a: &mut Art, r: Rect, lines: &[&str], down: bool) {
    a.key(r, down);
    let [x, y, w, h] = r;
    let top = y + (h - lines.len() as i32 * 7 + 2) / 2 + i32::from(down);
    for (i, s) in lines.iter().enumerate() {
        a.text(x + (w - text_w(s) + 1) / 2 + i32::from(down), top + i as i32 * 7, s, super::art::GLYPH);
    }
}

fn mini_icon(a: &mut Art, i: usize, x: i32, y: i32, c: u32) {
    let tri = |a: &mut Art, x: i32, right: bool| {
        for i in 0..3 {
            a.fill(if right { x + 2 - i } else { x + i }, y + 2 - i, 1, i * 2 + 1, c);
        }
    };
    match i {
        0 => {
            a.fill(x, y, 1, 5, c);
            tri(a, x + 2, false);
        }
        1 => tri(a, x + 1, true),
        2 => {
            a.fill(x, y, 2, 5, c);
            a.fill(x + 3, y, 2, 5, c);
        }
        3 => a.fill(x, y, 5, 5, c),
        4 => {
            tri(a, x, true);
            a.fill(x + 4, y, 1, 5, c);
        }
        _ => {
            for i in 0..3 {
                a.fill(x + 2 - i, y + i, i * 2 + 1, 1, c);
            }
            a.fill(x, y + 4, 5, 1, c);
        }
    }
}
