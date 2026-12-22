//! The windows of the Cobalt Amp skin, as the same lists of pictures, boxes and text as Float Amp; lettering on its displays is
//! Classic Amp's pixel font. Controls, hit-testing and state are shared with both.

use super::art::{Art, SEGMENTS, TitleIcon, clock, text_w};
use super::cobalt_art::{INK, LIGHT as LIGHT_HEX, Piece};
use super::float::{Align, Area, Float, Op, Spacing, Tone, area, menu, panes, thumb, title_room};
use super::float_art::{Icon, Sprite};
use super::main_win::{H, SHADE_H, Transport, W};
use super::{eq_win, lib_win, list_win, main_win};

pub const ROW: u32 = 0xff_ffff;
pub const PLAYING: u32 = 0x9f_c8ff;
pub const SELECT: u32 = 0x3f_67b0;
pub const LIGHT: u32 = 0xe8_edf7;
pub const INK_RGB: u32 = 0x1b_2434;
const GLASS: u32 = 0x1c_3d7d;
const DIM: u32 = 0x6f_8dc4;
/// The title bar, as high as a shaded window but for its rounded foot.
const BAR_H: f32 = 16.0;

const TONE: Tone = Tone {
    lip: (0x59_616f, 0xff_ffff),
    sunk: 0x0b_1a3c,
    dark: GLASS,
    head: (0x3a_5f9f, 0x1f_3f7a),
    rule: (0x6f_8dc4, 0x55_78b8),
    groove: 0x0f_2550,
    thumb: (0xff_ffff, 0xa9_b1bf),
    button: (0xff_ffff, 0xb9_c0cd),
    lit: (0x9d_c0fa, 0x2f_5cab),
    ridge: 0x59_616f,
    pick: (0xa9_c8fb, 0x4a_76c2),
    menu: (0x2a_4f93, 0x16_305f),
    menu_edge: 0xb9_c4d8,
    light: LIGHT,
    ink: INK_RGB,
};

impl Float {
    fn piece(&mut self, p: Piece, x: f32, y: f32) {
        self.centred(Sprite::Cobalt(p), x, y);
    }

    /// Pixel lettering and digits.
    fn pixels(&mut self, a: Art) {
        for p in a.0 {
            self.fill(area([p.x, p.y, p.w, p.h]), 0.0, p.c, p.c);
        }
    }

    /// Window in a dark outline: silver under a navy title bar with silver rails beside the title.
    fn case(&mut self, w: f32, h: f32, title: &str, focused: bool) {
        self.fill([0.0, 0.0, w, h], 4.0, 0x2a_3a5c, 0x2f_3643);
        self.framed([0.6, BAR_H, w - 1.2, h - BAR_H - 0.6], (0.0, 3.4), 0xd9_dde5, 0x9a_a2b0, None);
        self.bar(w, BAR_H.min(h), if h > BAR_H { 0.0 } else { 3.4 }, focused);
        let half = title.chars().count() as f32 * 4.1 + 7.0;
        for (x0, x1) in [(18.0, w / 2.0 - half), (w / 2.0 + half, w - 34.0)] {
            self.fill([x0, 6.0, x1 - x0, 3.6], 1.8, 0x0b_1833, 0x5a_6c90);
            let (top, bottom) = if focused { (0xff_ffff, 0x8e_97a8) } else { (0x9a_a5ba, 0x5b_6883) };
            self.fill([x0 + 0.5, 6.4, x1 - x0 - 1.0, 2.6], 1.3, top, bottom);
        }
        self.name(w / 2.0, 7.9, title, focused);
    }

    /// The navy bar alone.
    fn bar(&mut self, w: f32, h: f32, foot: f32, focused: bool) {
        let [a, b, c, d] = if focused { [0xb4_c2da, 0x3c_5487, 0x22_3a69, 0x12_2349] } else { [0x9a_a3b5, 0x5a_6680, 0x3d_4a66, 0x2a_3650] };
        self.framed([0.6, 0.6, w - 1.2, h - 1.2], (3.4, foot), c, d, None);
        self.framed([0.6, 0.6, w - 1.2, 5.4], (3.4, 0.0), a, b, None);
        self.fill([0.6, 6.0, w - 1.2, 1.6], 0.0, b, c);
    }

    fn name(&mut self, x: f32, y: f32, title: &str, focused: bool) {
        for (dy, c) in [(0.7, 0x0b_1833), (0.0, if focused { 0xe4_e8f0 } else { 0x9f_a9bd })] {
            let t = self.caption(x, y + dy, title, 9.6, c);
            (t.weight, t.spacing) = (800.0, Spacing::Track(0.7));
        }
    }

    /// The marks at the right end of a dark title bar.
    fn marks<const N: usize>(&mut self, w: f32, y: f32, marks: [(TitleIcon, f32, bool); N]) {
        for (i, dx, down) in marks {
            self.piece(Piece::Mark(i, true, down), w - dx, y);
        }
    }

    /// Small dark-blue display of a shaded window.
    fn strip_lcd(&mut self, a: Area) {
        self.framed(a, (2.5, 2.5), 0x16_305f, GLASS, Some((0x8f_a0c2, 0.5)));
    }

    /// Capsule with a caption.
    fn pill(&mut self, [x, y, w, h]: Area, label: &str, on: bool, down: bool) {
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.piece(Piece::Pill(w as i32, on, down), x, y);
        self.caption(x, y - if down { 0.0 } else { 0.4 }, label, 7.0, if on { 0xff_ffff } else { INK_RGB });
    }
}

/// Two pixels thick seven-segment digit in Classic's 9x13 box.
fn digit(a: &mut Art, x: i32, y: i32, n: u32) {
    const SEG: [[i32; 4]; 7] = [[1, 0, 7, 2], [7, 1, 2, 5], [7, 7, 2, 5], [1, 11, 7, 2], [0, 7, 2, 5], [0, 1, 2, 5], [1, 6, 7, 1]];
    for (i, [sx, sy, w, h]) in SEG.into_iter().enumerate() {
        if SEGMENTS[(n % 10) as usize] & (1 << i) != 0 {
            a.fill(x + sx, y + sy, w, h, 0xff_ffff);
        }
    }
}

pub fn main(v: &main_win::View) -> Float {
    use main_win::Hit;
    let mut f = Float::default();
    let is = |h: Hit| v.down == Some(h);
    let marks = [(TitleIcon::Minimize, 26.5, is(Hit::Minimize)), (TitleIcon::Shade, 16.5, is(Hit::Shade)), (TitleIcon::Close, 6.5, is(Hit::Close))];
    let w = W as f32;
    let stopped = v.transport == Transport::Stopped;
    if v.shade {
        f.fill([0.0, 0.0, w, SHADE_H as f32], 4.0, 0x2a_3a5c, 0x2f_3643);
        f.bar(w, SHADE_H as f32, 3.4, v.focused);
        f.piece(Piece::Mark(TitleIcon::Menu, true, is(Hit::Menu)), 10.5, 7.0);
        f.marks(w, 7.0, marks);
        f.name(42.0, 7.2, "ORBIS", v.focused);
        f.strip_lcd([76.0, 2.0, 88.0, 10.0]);
        for (i, &bar) in v.bars.iter().enumerate() {
            let h = f32::from(bar.min(main_win::LEVELS)) * 6.0 / f32::from(main_win::LEVELS);
            f.fill([80.0 + i as f32 * 2.0, 10.0 - h, 1.0, h], 0.0, ROW, ROW);
        }
        if !stopped {
            let (mut a, s) = (Art::default(), format!("{}{}", if v.countdown { "-" } else { "" }, clock(v.secs)));
            a.text(161 - text_w(&s), 5, &s, ROW);
            f.pixels(a);
        }
        for ((h, r), i) in main_win::SHADE_TRANSPORT.into_iter().zip(Icon::TRANSPORT) {
            if is(h) {
                f.fill([r[0] as f32, 2.0, 9.0, 10.0], 2.0, 0x6f_94d8, 0x6f_94d8);
            }
            f.piece(Piece::Glyph(i, LIGHT_HEX), r[0] as f32 + 4.5, 7.0);
        }
        let [x, _, w, _] = area(main_win::SHADE_SEEK);
        f.strip_lcd([x, 5.2, w, 3.6]);
        if let Some(at) = v.seek {
            f.fill([x + at.clamp(0.0, 1.0) * (w - 3.0), 3.8, 3.0, 6.4], 1.3, 0xff_ffff, 0xa9_b1bf);
        }
        return f;
    }
    f.case(w, H as f32, "ORBIS", v.focused);
    f.sprite(Sprite::Cobalt(Piece::Main), 0.0, 0.0);
    f.piece(Piece::Mark(TitleIcon::Menu, true, is(Hit::Menu)), 10.5, 7.7);
    f.marks(w, 7.7, marks);
    // Display: the lit marks of the left column, state, clock, spectrum, title and format.
    let lamps = [(Hit::Options, false), (Hit::OnTop, v.on_top), (Hit::Info, false), (Hit::Double, v.double), (Hit::Visualizer, v.visualizer)];
    for ((h, on), y) in lamps.into_iter().zip([28.0, 36.0, 44.0, 52.0, 60.0]) {
        if on || is(h) {
            f.fill([11.4, y - 1.2, 5.2, 2.4], 1.2, ROW, PLAYING);
        }
    }
    let status = match v.transport {
        Transport::Playing => Icon::Play,
        Transport::Paused => Icon::Pause,
        Transport::Stopped => Icon::Stop,
    };
    f.piece(Piece::Glyph(status, LIGHT_HEX), 30.0, 32.5);
    let mut a = Art::default();
    if !stopped {
        let (hi, lo) = main_win::digits(v.secs);
        if v.countdown {
            a.fill(39, 32, 5, 1, ROW);
        }
        for (x, n) in [(48, hi / 10), (60, hi), (78, lo / 10), (90, lo)] {
            digit(&mut a, x, 26, n);
        }
        a.fill(72, 29, 2, 2, ROW);
        a.fill(72, 35, 2, 2, ROW);
    }
    // Every other row of the spectrum is lit.
    let [vx, vy, _, vh] = main_win::VIS;
    for (i, (&bar, &peak)) in v.bars.iter().zip(&v.peaks).enumerate() {
        let x = vx + i as i32 * 4;
        for row in (0..i32::from(bar.min(main_win::LEVELS))).step_by(2) {
            a.fill(x, vy + vh - 1 - row, 3, 1, ROW);
        }
        if peak > 0 {
            a.fill(x, vy + vh - i32::from(peak.min(main_win::LEVELS)), 3, 1, PLAYING);
        }
    }
    let [mx, my, mw, _] = main_win::MARQUEE;
    if v.pixel {
        let line: String = v.title.chars().take(main_win::MARQUEE_CHARS).collect();
        a.text(mx + 2, my + 4, &line, ROW);
    } else {
        // A system font sets what the pixel font cannot write, cut at the display's edge.
        let line: String = v.title.chars().take(title_room(&v.title) + 12).collect();
        let t = f.caption(mx as f32 + 2.0, my as f32 + 6.5, &line, 8.4, ROW);
        (t.weight, t.align, t.clip) = (600.0, Align::Left, Some(mw as f32 - 4.0));
    }
    for (x1, n) in [(133, v.kbps), (171, v.khz)] {
        if let Some(s) = n.map(|n| n.to_string()) {
            a.text(x1 - text_w(&s), 45, &s, ROW);
        }
    }
    for (x, s, c) in [(136, "KBPS", PLAYING), (174, "KHZ", PLAYING), (212, "MONO", DIM), (236, "STEREO", if stopped { DIM } else { ROW })] {
        a.text(x, 45, s, c);
    }
    f.pixels(a);
    // Sliders.
    let vol = f32::from(v.volume.min(100)) * 0.54;
    f.fill([111.0, 62.6, vol + 3.0, 2.0], 1.0, 0x7f_a9ee, 0x2f_5cab);
    f.sprite(Sprite::Cobalt(Piece::Cap(is(Hit::Volume))), 107.0 + vol.round(), 58.0);
    f.sprite(Sprite::Cobalt(Piece::Cap(false)), 189.0, 58.0);
    f.pill(area(main_win::EQ), "EQ", v.equalizer, is(Hit::Equalizer));
    f.pill(area(main_win::PL), "PL", v.playlist, is(Hit::Playlist));
    if let Some(at) = v.seek {
        let [x, y, w, _] = main_win::SEEK;
        let x = x as f32 + (at.clamp(0.0, 1.0) * (w - main_win::SEEK_THUMB) as f32).round();
        f.sprite(Sprite::Cobalt(Piece::Seek(is(Hit::Seek))), x, y as f32);
    }
    // Transport row.
    for ((h, [x, _, w, _]), i) in main_win::TRANSPORT.into_iter().zip(Icon::TRANSPORT) {
        f.piece(Piece::Key(i, is(h)), x as f32 + w as f32 / 2.0, 97.0);
    }
    for (h, i, on, w, x, lamp) in [(Hit::Shuffle, Icon::Shuffle, v.shuffle, 28, 180.5, 203.0), (Hit::Repeat, Icon::Repeat, v.repeat, 18, 221.5, 236.0)] {
        f.piece(Piece::Pill(w, false, is(h)), x, 97.0);
        f.piece(Piece::Glyph(i, INK), x, 96.6);
        f.piece(Piece::Lamp(on), lamp, 97.0);
    }
    if v.repeat_one {
        f.caption(236.0, 97.0, "1", 5.4, ROW);
    }
    f.piece(Piece::Bolt(is(Hit::Library)), 258.5, 97.5);
    f
}

pub fn eq(v: &eq_win::View) -> Float {
    use eq_win::{Hit, TOP, slot_x, thumb_y};
    let mut f = Float::default();
    let is = |h: Hit| v.down == Some(h);
    let w = W as f32;
    let keys = [(Hit::Shade, TitleIcon::Shade, 16.5), (Hit::Close, TitleIcon::Close, 6.5)];
    if v.shade {
        f.fill([0.0, 0.0, w, SHADE_H as f32], 4.0, 0x2a_3a5c, 0x2f_3643);
        f.bar(w, SHADE_H as f32, 3.4, v.focused);
        f.name(w / 2.0, 7.2, "EQUALIZER", v.focused);
        f.marks(w, 7.0, keys.map(|(h, i, dx)| (i, dx, is(h))));
        return f;
    }
    f.sprite(Sprite::Cobalt(Piece::Eq), 0.0, 0.0);
    f.caption(56.0, 9.4, "EQUALIZER", 8.0, if v.focused { INK_RGB } else { 0x6d_7788 }).spacing = Spacing::Track(0.7);
    for (h, i, dx) in keys {
        f.piece(Piece::Mark(i, false, is(h)), w - dx, 7.5);
    }
    // AUTO is always lit: the core recalls the equalizer of each output by itself.
    for ((h, r), (on, s)) in eq_win::KEYS.into_iter().zip([(v.on, "ON"), (true, "AUTO"), (false, "PRESETS")]) {
        f.pill(area(r), s, on, is(h));
    }
    if v.on && !v.bands.is_empty() {
        let gains: Vec<f32> = v.bands.iter().map(|b| b.1 as f32).collect();
        f.0.push(Op::Curve(eq_win::curve_line(&gains), 0x2f_5cab, 1.1));
    }
    for (y, s) in [(43.5, "+12 dB"), (69.5, "0 dB"), (95.5, "−12 dB")] {
        f.caption(55.5, y, s, 6.4, 0x3d_4759).weight = 600.0;
    }
    let mut labels = Art::default();
    let mut fader = |x: i32, db: f64, down: bool, label: &str| {
        let (mid, top, y) = (x as f32 + 7.0, TOP as f32, (TOP + thumb_y(db)) as f32 + 5.5);
        f.framed([mid - 4.0, top, 8.0, 63.0], (4.0, 4.0), 0x8b_94a4, 0xff_ffff, None);
        f.framed([mid - 3.2, top + 0.6, 6.4, 61.6], (3.2, 3.2), 0x5a_6372, 0x8a_93a3, None);
        f.fill([mid - 1.1, top + 2.6, 2.2, 57.6], 1.1, 0x20_2836, 0x20_2836);
        f.fill([mid - 1.1, y, 2.2, top + 60.2 - y], 1.1, 0x7f_a9ee, 0x2f_5cab);
        f.piece(Piece::Knob(down), mid, y);
        labels.text(x + 7 - text_w(label) / 2, 104, label, ROW);
    };
    fader(21, v.preamp, is(Hit::Preamp), "PRE");
    for (i, &(hz, db)) in v.bands.iter().take(eq_win::BANDS).enumerate() {
        fader(slot_x(i), if v.on { db } else { 0.0 }, is(Hit::Band(i)), &eq_win::freq_label(hz));
    }
    f.pixels(labels);
    f
}

pub fn list(v: &list_win::View) -> Float {
    use list_win::{Hit, Menu};
    let mut f = Float::default();
    let g = &v.geo;
    let is = |h: Hit| v.down == Some(h);
    let (w, h) = (g.w as f32, g.h as f32);
    let marks = [(TitleIcon::Shade, 15.5, is(Hit::Shade)), (TitleIcon::Close, 6.5, is(Hit::Close))];
    if g.shade {
        f.fill([0.0, 0.0, w, SHADE_H as f32], 4.0, 0x2a_3a5c, 0x2f_3643);
        f.bar(w, SHADE_H as f32, 3.4, v.focused);
        f.strip_lcd([6.0, 2.0, w - 32.0, 10.0]);
        let t = f.caption(10.0, 7.0, &v.title, 8.0, ROW);
        (t.weight, t.align, t.clip) = (600.0, Align::Left, Some(w - 40.0));
        f.marks(w, 7.0, marks);
        return f;
    }
    f.case(w, h, "PLAYLIST", v.focused);
    f.marks(w, 7.7, marks);
    // The list and its scroll groove between silver sides, over the foot.
    let rows = h - 58.0;
    f.fill([8.0, 18.0, w - 13.0, rows + 3.0], 1.0, 0x59_616f, 0xff_ffff);
    f.fill([9.0, 19.0, w - 15.0, rows + 1.0], 0.0, 0x0b_1a3c, 0x0b_1a3c);
    f.fill([10.0, 20.0, w - 28.0, rows], 0.0, GLASS, GLASS);
    f.framed([0.6, h - 37.0, w - 1.2, 36.4], (0.0, 3.4), 0xee_f0f5, 0x8a_92a1, None);
    if g.max_top() > 0 {
        let [sx, sy, sw, sh] = area(g.scroll());
        let at = (g.top.min(g.max_top()) as f64 / g.max_top() as f64) as f32 * (sh - 18.0);
        thumb(&mut f, [sx + 0.5, sy + at.round(), sw - 1.0, 18.0], is(Hit::Scroll), &TONE);
    }
    for (m, i) in Menu::ALL.into_iter().zip(Icon::MENUS) {
        let [x, y, w, h] = area(g.button(m));
        f.piece(Piece::Key(i, is(Hit::Menu(m)) || g.menu == Some(m)), x + w / 2.0, y + h / 2.0);
    }
    f.sprite(Sprite::Cobalt(Piece::Lcd), w - 149.0, h - 33.0);
    for ((hit, i), n) in list_win::MINI.into_iter().zip(Icon::TRANSPORT).zip(0..) {
        let [x, y, w, h] = area(g.mini(n));
        if is(hit) {
            f.fill([x, y, w, h], 2.0, 0x6f_94d8, 0x6f_94d8);
        }
        f.piece(Piece::Glyph(i, LIGHT_HEX), x + w / 2.0, y + h / 2.0);
    }
    let mut a = Art::default();
    // Long queues do not fit the display with their hours; the time left matters more.
    let left = clock(v.left_secs);
    let times = format!("{}/{left}", v.selected_secs.map_or_else(|| "?".into(), clock));
    a.text(g.w - 143, g.h - 25, if text_w(&times) > 90 { &left } else { &times }, ROW);
    if let Some(s) = v.clock.map(clock) {
        a.text(g.w - 54 - text_w(&s), g.h - 13, &s, ROW);
    }
    f.pixels(a);
    f.sprite(Sprite::Cobalt(Piece::Arrows), w - 16.0, h - 37.0);
    f.sprite(Sprite::Cobalt(Piece::Grip), w - 16.0, h - 16.0);
    f
}

/// The open pop-up, drawn over the rows.
pub fn list_menu(v: &list_win::View) -> Float {
    menu(v, &TONE)
}

fn library_case(w: i32, h: i32, title: &str, down: Option<lib_win::Hit>) -> Float {
    let mut f = Float::default();
    let (w, h) = (w as f32, h as f32);
    f.case(w, h, title, true);
    f.marks(w, 7.9, [(TitleIcon::Close, 8.0, down == Some(lib_win::Hit::Close))]);
    f.sprite(Sprite::Cobalt(Piece::Grip), w - 16.0, h - 16.0);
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
