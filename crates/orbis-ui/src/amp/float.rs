//! The windows of the Float Amp skin as lists of pictures, boxes and lines of text. They share controls, hit-testing and state
//! with Classic Amp (`main_win`, `eq_win`, `list_win`, `lib_win`); only the look is another one.

use super::art::{Rect, TitleIcon, clock, mix};
use super::float_art::{AUTO_W, FOOT_Y, INK, Icon, LIT, MINI_X, MINI_Y, ON_W, PRESETS_W, PRESS, SLEEPY, Sprite, TRANSPORT_X};
use super::main_win::{SHADE_H, Transport, W};
use super::{eq_win, lib_win, list_win, main_win};

/// x, y, width, height in skin pixels.
pub type Area = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// How the letters of a line are set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spacing {
    Font,
    /// Extra room after each letter.
    Track(f32),
    /// Every letter centred in a cell this wide.
    Cell(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub x: f32,
    /// Middle of the capitals.
    pub y: f32,
    pub text: String,
    pub size: f32,
    pub weight: f32,
    pub color: u32,
    pub align: Align,
    pub spacing: Spacing,
    /// Cuts the line off this far from `x`.
    pub clip: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Sprite(Sprite, Area),
    /// The picture side by side at its own size, cut at the area's right edge.
    Tile(Sprite, Area),
    /// A vertical gradient with its top and bottom corners rounded.
    Box {
        area: Area,
        radii: (f32, f32),
        top: u32,
        bottom: u32,
        line: Option<(u32, f32)>,
    },
    Text(Text),
    Curve(Vec<(f32, f32)>, u32, f32),
}

const TITLE_CHARS: usize = 26;

/// Letters of this song title that fit on the display.
pub fn title_room(s: &str) -> usize {
    if fits_cells(s) { TITLE_CHARS } else { 17 }
}

pub const DARK: u32 = 0x0b_1523;
pub const LIGHT: u32 = 0xed_f5ff;
pub const CYAN: u32 = 0x65_dfff;
pub const SELECT: u32 = 0x11_4566;
pub const ROW: u32 = 0xd3_e2f1;
pub const INK_RGB: u32 = 0x20_2832;
const SLEEPY_RGB: u32 = 0x63_778e;
const DIM: u32 = 0x6a_829a;
const SUB: u32 = 0x92_a6bd;
const SILVER: u32 = 0xb9_c8d7;

/// Colours of the parts that both picture skins draw alike; pairs are the ends of a gradient.
pub(super) struct Tone {
    /// Light edge around a dark panel, the line inside it, and the panel.
    pub lip: (u32, u32),
    pub sunk: u32,
    pub dark: u32,
    /// Column heads, the line under them and between them.
    pub head: (u32, u32),
    pub rule: (u32, u32),
    /// Scroll groove; thumbs and buttons, at rest and pressed.
    pub groove: u32,
    pub thumb: (u32, u32),
    pub button: (u32, u32),
    pub lit: (u32, u32),
    pub ridge: u32,
    /// Pop-ups: the entry under the pointer, the panel and its edge.
    pub pick: (u32, u32),
    pub menu: (u32, u32),
    pub menu_edge: u32,
    pub light: u32,
    pub ink: u32,
}

const TONE: Tone = Tone {
    lip: (0x5c_6a79, 0xff_ffff),
    sunk: 0x05_0d17,
    dark: DARK,
    head: (0x2c_4056, 0x16_263a),
    rule: (0x4a_6078, 0x56_6d86),
    groove: 0x24_384d,
    thumb: (0xf5_faff, 0xa8_b5c3),
    button: (0xff_ffff, 0xb8_c5d2),
    lit: (0xda_faff, 0x1a_a8f6),
    ridge: 0x4b_6278,
    pick: (0x8a_e5ff, 0x1a_a8f6),
    menu: (0x1b_2c3e, 0x10_1e2f),
    menu_edge: 0x9e_b3c8,
    light: LIGHT,
    ink: INK_RGB,
};

#[derive(Default)]
pub struct Float(pub Vec<Op>);

impl Float {
    pub(super) fn sprite(&mut self, s: Sprite, x: f32, y: f32) {
        let (w, h) = s.size();
        self.0.push(Op::Sprite(s, [x, y, w, h]));
    }

    pub(super) fn centred(&mut self, s: Sprite, x: f32, y: f32) {
        let (w, h) = s.size();
        self.sprite(s, x - w / 2.0, y - h / 2.0);
    }

    pub(super) fn fill(&mut self, area: Area, r: f32, top: u32, bottom: u32) {
        self.framed(area, (r, r), top, bottom, None);
    }

    pub(super) fn framed(&mut self, area: Area, radii: (f32, f32), top: u32, bottom: u32, line: Option<(u32, f32)>) {
        if area[2] > 0.0 && area[3] > 0.0 {
            self.0.push(Op::Box { area, radii, top, bottom, line });
        }
    }

    /// A centred bold caption.
    pub(super) fn caption(&mut self, x: f32, y: f32, text: &str, size: f32, color: u32) -> &mut Text {
        let t = Text { x, y, text: text.to_string(), size, weight: 700.0, color, align: Align::Center, spacing: Spacing::Font, clip: None };
        self.0.push(Op::Text(t));
        let Some(Op::Text(t)) = self.0.last_mut() else { unreachable!("pushed above") };
        t
    }

    /// Letters in even cells from `x` on, like the pixel fonts of old players.
    pub(super) fn cells(&mut self, x: f32, y: f32, text: &str, cell: f32, color: u32) -> &mut Text {
        let t = self.caption(x, y, text, cell * 1.28, color);
        (t.weight, t.align, t.spacing) = (600.0, Align::Left, Spacing::Cell(cell));
        t
    }

    fn title(&mut self, x: f32, y: f32, text: &str, focused: bool) {
        self.caption(x, y, text, 7.8, if focused { INK_RGB } else { SLEEPY_RGB }).spacing = Spacing::Track(0.85);
    }

    fn mark(&mut self, i: TitleIcon, (x, y): (f32, f32), focused: bool, down: bool) {
        self.centred(
            Sprite::Mark(
                i,
                if down {
                    PRESS
                } else if focused {
                    INK
                } else {
                    SLEEPY
                },
            ),
            x,
            y,
        );
    }

    /// The one-row strip of a shaded window.
    fn strip(&mut self, w: f32) {
        self.framed([0.5, 0.5, w - 1.0, SHADE_H as f32 - 1.0], (6.5, 6.5), 0xf4_f8fc, 0xa9_b6c3, Some((0xf0_f6ff, 0.5)));
    }

    fn slot(&mut self, area: Area) {
        self.framed(area, (area[3] / 2.0, area[3] / 2.0), 0x0c_1724, 0x11_2438, Some((0x7d_8a97, 0.5)));
    }

    /// Sunken dark panel.
    pub(super) fn well(&mut self, [x, y, w, h]: Area, r: f32, t: &Tone) {
        self.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.2], r + 1.0, t.lip.0, t.lip.1);
        self.fill([x - 0.4, y - 0.3, w + 0.8, h + 0.8], r + 0.4, t.sunk, t.sunk);
        self.fill([x, y, w, h], r, t.dark, t.dark);
    }

    /// The silver top edge with its slits, whose title is `text`.
    fn top(&mut self, w: i32, text: &str, focused: bool) {
        let (w, title) = (w as f32, ((w - 100) / 2) as f32);
        self.sprite(Sprite::TopLeft, 0.0, 0.0);
        self.0.push(Op::Tile(Sprite::TopTile, [25.0, 0.0, title - 25.0, 20.0]));
        self.sprite(Sprite::TopTitle, title, 0.0);
        self.0.push(Op::Tile(Sprite::TopTile, [title + 100.0, 0.0, w - 125.0 - title, 20.0]));
        self.sprite(Sprite::TopRight, w - 25.0, 0.0);
        self.title(title + 50.5, 8.5, text, focused);
    }
}

pub(super) fn area([x, y, w, h]: Rect) -> Area {
    [x as f32, y as f32, w as f32, h as f32]
}

/// True when every letter is narrow enough for a cell (Latin with any accents, Greek, Cyrillic; not CJK).
fn fits_cells(s: &str) -> bool {
    s.chars().all(|c| (c as u32) < 0x2e80)
}

pub fn main(v: &main_win::View) -> Float {
    use main_win::Hit;
    let mut f = Float::default();
    let is = |h: Hit| v.down == Some(h);
    let marks = [(Hit::Menu, TitleIcon::Menu, 10.25), (Hit::Minimize, TitleIcon::Minimize, 245.875), (Hit::Shade, TitleIcon::Shade, 255.875)];
    let marks = marks.into_iter().chain([(Hit::Close, TitleIcon::Close, 265.875)]);
    let stopped = v.transport == Transport::Stopped;
    if v.shade {
        f.strip(W as f32);
        f.title(48.0, 7.2, "ORBIS", v.focused);
        f.centred(Sprite::Logo, 23.0, 7.0);
        f.slot([76.0, 1.8, 87.0, 10.4]);
        for (i, &bar) in v.bars.iter().enumerate() {
            let h = f32::from(bar.min(main_win::LEVELS)) * 6.0 / f32::from(main_win::LEVELS);
            f.fill([82.0 + i as f32 * 2.0, 10.0 - h, 1.0, h], 0.0, 0x7d_e5ff, 0x17_8cd7);
        }
        if !stopped {
            let s = format!("{}{}", if v.countdown { "-" } else { "" }, clock(v.secs));
            f.cells(159.0, 7.1, &s, 5.6, CYAN).align = Align::Right;
        }
        for ((h, r), i) in main_win::SHADE_TRANSPORT.into_iter().zip(Icon::TRANSPORT) {
            f.centred(Sprite::Small(i, if is(h) { PRESS } else { INK }), r[0] as f32 + 4.5, 7.25);
        }
        let [x, _, w, _] = area(main_win::SHADE_SEEK);
        f.slot([x, 5.6, w, 3.0]);
        if let Some(at) = v.seek {
            f.framed([x + at.clamp(0.0, 1.0) * (w - 3.0), 4.0, 3.0, 6.2], (1.4, 1.4), 0xda_faff, 0x08_7cc9, Some((INK_RGB, 0.25)));
        }
        for (h, i, x) in marks {
            f.mark(i, (x, 7.0), v.focused, is(h));
        }
        return f;
    }
    f.sprite(Sprite::Main, 0.0, 0.0);
    f.title(143.0, 8.4, "ORBIS", v.focused);
    f.centred(Sprite::Logo, 119.5, 8.25);
    for (h, i, x) in marks {
        f.mark(i, (x, 8.5), v.focused, is(h));
    }
    let lamps = [(Hit::Options, false), (Hit::OnTop, v.on_top), (Hit::Info, false), (Hit::Double, v.double), (Hit::Visualizer, v.visualizer)];
    for ((h, on), y) in lamps.into_iter().zip([29.0, 36.5, 43.5, 51.0, 58.5]) {
        if on || is(h) {
            f.centred(Sprite::Lamp, 14.0, y);
        }
    }
    // Display.
    let status = match v.transport {
        Transport::Playing => Icon::Play,
        Transport::Paused => Icon::Pause,
        Transport::Stopped => Icon::Stop,
    };
    f.centred(Sprite::Status(status), 30.5, 32.5);
    if v.transport == Transport::Playing {
        f.fill([24.4, 31.4, 2.2, 2.2], 1.1, 0xc9_f6ff, 0x2f_b9f5);
    }
    if !stopped {
        let (hi, lo) = main_win::digits(v.secs);
        if v.countdown {
            f.caption(41.5, 32.0, "-", 13.0, LIGHT).weight = 500.0;
        }
        for (x, n) in [(52.5, hi / 10 % 10), (64.5, hi % 10), (82.5, lo / 10), (94.5, lo % 10)] {
            f.caption(x, 32.5, &n.to_string(), 16.0, 0xf5_fbff).weight = 500.0;
        }
        for y in [29.95, 35.05] {
            f.fill([72.43, y - 1.02, 2.04, 2.04], 1.02, LIGHT, LIGHT);
        }
    }
    let [vx, vy, _, vh] = area(main_win::VIS);
    for (i, (&bar, &peak)) in v.bars.iter().zip(&v.peaks).enumerate() {
        let x = vx + i as f32 * 4.0;
        let bar = f32::from(bar.min(main_win::LEVELS));
        f.fill([x, vy + vh - bar, 3.0, bar], 0.0, mix(0x0b_9df4, 0xcd_faff, bar / 16.0), 0x0b_9df4);
        if peak > 0 {
            f.fill([x, vy + vh - f32::from(peak.min(main_win::LEVELS)), 3.0, 1.0], 0.0, 0xe4_f8ff, 0xe4_f8ff);
        }
    }
    if fits_cells(&v.title) {
        let line: String = v.title.to_uppercase().chars().take(TITLE_CHARS).collect();
        f.cells(112.0, 30.0, &line, 5.8, 0xe9_f3ff);
    } else {
        let t = f.caption(112.0, 30.0, &v.title, 8.6, 0xe9_f3ff);
        (t.weight, t.align, t.clip) = (600.0, Align::Left, Some(152.0));
    }
    for (x, n) in [(111.5, v.kbps), (157.0, v.khz)] {
        if let Some(n) = n {
            f.cells(x, 46.0, &n.to_string(), 5.4, LIGHT);
        }
    }
    f.caption(143.5, 46.0, "KBPS", 6.2, SUB).weight = 600.0;
    f.caption(181.0, 46.0, "kHz", 6.4, SUB).weight = 600.0;
    f.caption(219.0, 46.0, "MONO", 6.1, DIM);
    f.caption(249.5, 46.0, "STEREO", 6.1, if stopped { DIM } else { CYAN });
    // Sliders.
    let vol = f32::from(v.volume.min(100)) * 0.54;
    if v.volume > 0 {
        f.fill([114.0, 62.8, vol.min(51.0), 1.4], 0.7, 0x1a_b3fe, 0x1a_b3fe);
    }
    f.sprite(Sprite::Cap(is(Hit::Volume)), 107.0 + vol.round(), 58.0);
    f.sprite(Sprite::Cap(false), 189.0, 58.0);
    for (h, [x, ..], on, s) in [(Hit::Equalizer, main_win::EQ, v.equalizer, "EQ"), (Hit::Playlist, main_win::PL, v.playlist, "PL")] {
        f.sprite(Sprite::Badge(on, is(h)), x as f32 + 0.5, 58.0);
        f.caption(x as f32 + 11.5, 63.8, s, 6.8, if on { 0x07_2c4a } else { 0x24_3244 });
    }
    if let Some(at) = v.seek {
        let [x, y, w, _] = main_win::SEEK;
        let x = x as f32 + (at.clamp(0.0, 1.0) * (w - main_win::SEEK_THUMB) as f32).round();
        f.sprite(Sprite::Seek(is(Hit::Seek)), x, y as f32);
    }
    // Transport row.
    for (((h, _), i), x) in main_win::TRANSPORT.into_iter().zip(Icon::TRANSPORT).zip(TRANSPORT_X) {
        if is(h) {
            f.centred(Sprite::Pressed(i), x, 98.5);
        }
    }
    f.centred(Sprite::Shuffle(v.shuffle, is(Hit::Shuffle)), 187.5, 98.5);
    f.centred(Sprite::Repeat(v.repeat, is(Hit::Repeat)), 224.0, 98.5);
    if v.repeat_one {
        f.framed([229.5, 90.3, 7.0, 7.0], (3.5, 3.5), 0xda_faff, 0x1a_a8f6, Some((INK_RGB, 0.5)));
        f.caption(233.0, 93.8, "1", 5.2, INK_RGB);
    }
    if is(Hit::Library) {
        f.centred(Sprite::Lamp, 253.0, 98.5);
    }
    f
}

pub fn eq(v: &eq_win::View) -> Float {
    use eq_win::{Hit, TOP, slot_x, thumb_y};
    let mut f = Float::default();
    let is = |h: Hit| v.down == Some(h);
    if v.shade {
        f.strip(W as f32);
        f.title(137.5, 7.2, "EQUALIZER", v.focused);
    } else {
        f.sprite(Sprite::Eq, 0.0, 0.0);
        f.title(137.5, 8.4, "EQUALIZER", v.focused);
    }
    for (h, i, x) in [(Hit::Shade, TitleIcon::Shade, 255.875), (Hit::Close, TitleIcon::Close, 265.875)] {
        f.mark(i, (x, if v.shade { 7.0 } else { 8.5 }), v.focused, is(h));
    }
    if v.shade {
        return f;
    }
    // AUTO is always lit: the core recalls the equalizer of each output by itself.
    for ((h, [x, y, ..]), (w, on, s)) in eq_win::KEYS.into_iter().zip([(ON_W, v.on, "ON"), (AUTO_W, true, "AUTO"), (PRESETS_W, false, "PRESETS")]) {
        f.sprite(Sprite::Toggle(w, on, is(h)), x as f32, y as f32 + 0.5);
        let y = y as f32 + 6.4 + if is(h) { 0.5 } else { 0.0 };
        f.caption((x + w / 2) as f32, y, s, 6.7, if on { 0x05_2745 } else { INK_RGB });
    }
    if v.on && !v.bands.is_empty() {
        let gains: Vec<f32> = v.bands.iter().map(|b| b.1 as f32).collect();
        f.0.push(Op::Curve(eq_win::curve_line(&gains), 0x7d_e5ff, 1.0));
    }
    for (y, s) in [(48.0, "+12"), (68.5, "0 dB"), (89.0, "−12")] {
        f.caption(48.2, y, s, 5.9, LIGHT).weight = 600.0;
    }
    let mut fader = |x: i32, db: f64, down: bool, label: &str| {
        let (x, y) = (x as f32, (TOP + thumb_y(db)) as f32);
        f.sprite(Sprite::EqTrack, x - 1.0, TOP as f32);
        let from = y + 5.5;
        f.fill([x + 5.4, from, 2.2, 94.6 - from], 1.1, 0x06_93e8, 0x06_93e8);
        f.fill([x + 6.0, from, 1.0, 94.2 - from], 0.5, 0x6d_dcff, 0x6d_dcff);
        f.sprite(Sprite::EqGrip(down), x + 1.0, y);
        f.caption(x + 6.5, 102.6, label, 6.6, LIGHT).weight = 600.0;
    };
    fader(21, v.preamp, is(Hit::Preamp), "PRE");
    for (i, &(hz, db)) in v.bands.iter().take(eq_win::BANDS).enumerate() {
        fader(slot_x(i), if v.on { db } else { 0.0 }, is(Hit::Band(i)), &eq_win::freq_label(hz));
    }
    f
}

pub fn list(v: &list_win::View) -> Float {
    use list_win::{Hit, Menu};
    let mut f = Float::default();
    let g = &v.geo;
    let is = |h: Hit| v.down == Some(h);
    let (w, h) = (g.w as f32, g.h as f32);
    if g.shade {
        f.strip(w);
        f.slot([6.0, 1.8, w - 32.0, 10.4]);
        let t = f.caption(11.0, 7.0, &v.title, 8.0, LIGHT);
        (t.weight, t.align, t.clip) = (600.0, Align::Left, Some(w - 42.0));
    } else {
        f.top(g.w, "PLAYLIST", v.focused);
    }
    for (h, i, dx) in [(Hit::Shade, TitleIcon::Shade, 18.125), (Hit::Close, TitleIcon::Close, 9.125)] {
        f.mark(i, (w - dx, if g.shade { 7.0 } else { 8.5 }), v.focused, is(h));
    }
    if g.shade {
        return f;
    }
    // Sides, and the dark list between them.
    let (y, rows) = (20.0, h - 58.0);
    f.fill([1.0, y, w - 2.0, rows], 0.0, 0x80_92a4, 0x80_92a4);
    f.fill([2.0, y, w - 4.0, rows], 0.0, 0xf3_f8ff, 0xf3_f8ff);
    f.fill([2.65, y, w - 5.3, rows], 0.0, SILVER, SILVER);
    f.fill([8.5, y, w - 14.0, rows], 0.0, 0x64_7589, 0x64_7589);
    f.fill([9.0, y, w - 15.0, rows], 0.0, 0x0a_121d, 0x0a_121d);
    f.fill([12.0, y, w - 32.0, rows], 0.0, DARK, DARK);
    f.fill([w - 12.0, y, 2.0, rows], 0.0, 0x35_475c, 0x35_475c);
    f.fill([w - 11.5, y, 1.0, rows], 0.0, 0x09_0f18, 0x09_0f18);
    f.0.push(Op::Tile(Sprite::FootTile, [125.0, h - 38.0, w - 275.0, 38.0]));
    f.sprite(Sprite::FootLeft, 0.0, h - 38.0);
    f.sprite(Sprite::FootRight, w - 150.0, h - 38.0);
    if g.max_top() > 0 {
        let [sx, sy, sw, sh] = area(g.scroll());
        let at = (g.top.min(g.max_top()) as f64 / g.max_top() as f64) as f32 * (sh - 18.0);
        thumb(&mut f, [sx + 1.0, sy + at.round(), sw - 2.0, 18.0], is(Hit::Scroll), &TONE);
    }
    for (m, i) in Menu::ALL.into_iter().zip(Icon::MENUS) {
        if is(Hit::Menu(m)) || g.menu == Some(m) {
            let [x, ..] = g.button(m);
            f.centred(Sprite::MenuDown(i), x as f32 + 12.0, h - 38.0 + FOOT_Y);
        }
    }
    for ((hit, i), x) in list_win::MINI.into_iter().zip(Icon::TRANSPORT).zip(MINI_X) {
        if is(hit) {
            f.centred(Sprite::Small(i, LIT), w - 150.0 + x, h - 38.0 + MINI_Y);
        }
    }
    let times = format!("{}/{}", v.selected_secs.map_or_else(|| "?".into(), clock), clock(v.left_secs));
    f.cells(w - 142.0, h - 20.8, &times, (92.0 / times.len() as f32).min(5.8), 0xe9_f3ff);
    if let Some(s) = v.clock.map(clock) {
        f.cells(w - 52.0, h - 38.0 + MINI_Y, &s, 5.6, 0xe9_f3ff).align = Align::Right;
    }
    f
}

/// A scroll thumb with its three ridges.
pub(super) fn thumb(f: &mut Float, a: Area, down: bool, t: &Tone) {
    let (top, bottom) = if down { t.lit } else { t.thumb };
    f.framed(a, (3.0, 3.0), top, bottom, Some((0x18_2f49, 0.5)));
    for i in [-1.5, 0.0, 1.5] {
        f.fill([a[0] + 1.5, a[1] + a[3] / 2.0 + i - 0.35, a[2] - 3.0, 0.7], 0.3, t.ridge, t.ridge);
    }
}

/// The open pop-up, drawn over the rows.
pub fn list_menu(v: &list_win::View) -> Float {
    menu(v, &TONE)
}

pub(super) fn menu(v: &list_win::View, t: &Tone) -> Float {
    let mut f = Float::default();
    let g = &v.geo;
    let Some(m) = g.menu else { return f };
    let entries = m.spec().1;
    let [x, y, w, h] = area(g.entry(m, 0));
    f.framed([x + 0.5, y, w - 1.0, h * entries.len() as f32], (5.0, 5.0), t.menu.0, t.menu.1, Some((t.menu_edge, 0.7)));
    for (i, (item, lines)) in entries.iter().enumerate() {
        let [x, y, w, h] = area(g.entry(m, i));
        let on = v.down == Some(list_win::Hit::Item(*item));
        if on {
            f.fill([x + 1.5, y + 1.0, w - 3.0, h - 2.0], 4.0, t.pick.0, t.pick.1);
        }
        let color = if on { t.ink } else { t.light };
        let two = !lines[1].is_empty();
        f.caption(x + w / 2.0, y + if two { 5.4 } else { 9.0 }, lines[0], 6.2, color);
        if two {
            f.caption(x + w / 2.0, y + 12.6, lines[1], 6.2, color);
        }
    }
    f
}

fn library_case(w: i32, h: i32, title: &str, down: Option<lib_win::Hit>) -> Float {
    let mut f = Float::default();
    f.top(w, title, true);
    let (w, h, foot) = (w as f32, h as f32, lib_win::FOOT_H as f32);
    // The body carries on from the top edge: a grey rim, a light line and the silver.
    for (d, c) in [(1.0, 0x80_92a4), (2.0, 0xf3_f8ff), (2.65, SILVER)] {
        f.framed([d, 16.0, w - 2.0 * d, h - 16.0 - d], (0.0, 14.0 - d), c, c, None);
    }
    f.framed([2.65, h - foot, w - 5.3, foot - 2.65], (0.0, 11.35), SILVER, 0x9a_abbc, None);
    f.mark(TitleIcon::Close, (w - 9.125, 8.5), true, down == Some(lib_win::Hit::Close));
    f.sprite(Sprite::Corner, w - 19.0, h - 18.0);
    f
}

/// The window around Settings.
pub fn page(w: i32, h: i32, down: Option<lib_win::Hit>) -> Float {
    let mut f = library_case(w, h, "SETTINGS", down);
    f.well(area(lib_win::page_well(w, h)), 3.0, &TONE);
    f
}

pub fn library(g: &lib_win::Geometry, down: Option<lib_win::Hit>) -> Float {
    let mut f = library_case(g.w, g.h, "LIBRARY", down);
    panes(&mut f, g, down, &TONE);
    f
}

/// The library's panes, search box and buttons.
pub(super) fn panes(f: &mut Float, g: &lib_win::Geometry, down: Option<lib_win::Hit>, t: &Tone) {
    use lib_win::{HEAD_H, Hit, KEYS, Pane};
    for p in Pane::ALL.into_iter().filter(|p| g.pane(*p)[3] > 0) {
        let ([x, y, pw, ph], [bx, by, bw, bh]) = (area(g.pane(p)), area(g.bar(p)));
        f.well([x, y, pw, ph], 3.0, t);
        if p != Pane::Tree {
            let head = HEAD_H as f32 - 1.0;
            f.framed([x, y, pw, head], (3.0, 0.0), t.head.0, t.head.1, None);
            f.fill([x, y + head - 0.5, pw, 0.5], 0.0, t.rule.0, t.rule.0);
        }
        if g.max_top(p) > 0 && bh > lib_win::THUMB as f32 {
            let long = lib_win::THUMB as f32;
            f.fill([bx + bw / 2.0 - 1.0, by + 2.0, 2.0, bh - 4.0], 1.0, t.groove, t.groove);
            let at = (g.top[p as usize].min(g.max_top(p)) as f64 / g.max_top(p) as f64) as f32 * (bh - long);
            thumb(f, [bx + 3.0, by + at.round(), bw - 6.0, long], down == Some(Hit::Scroll(p)), t);
        }
    }
    let [x, y, ..] = area(g.pane(Pane::Tracks));
    for (cx, _) in g.columns().into_iter().skip(1) {
        f.fill([x + cx as f32 - 0.5, y + 3.0, 0.5, HEAD_H as f32 - 7.0], 0.0, t.rule.1, t.rule.1);
    }
    f.well(area(g.search()), 8.0, t);
    for (i, (hit, _, _, label)) in KEYS.into_iter().enumerate() {
        let ([x, y, w, h], on) = (area(g.key(i)), down == Some(hit));
        f.fill([x - 0.5, y - 0.3, w + 1.0, h + 1.2], 8.0, 0x51_606e, 0xff_ffff);
        let (top, bottom) = if on { t.lit } else { t.button };
        f.framed([x, y, w, h], (h / 2.0, h / 2.0), top, bottom, Some((0x7d_8a97, 0.4)));
        f.caption(x + w / 2.0, y + h / 2.0, label, 7.2, t.ink);
    }
}
