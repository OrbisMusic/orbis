//! The equalizer window: the first ten bands of the parametric EQ as sliders, the preamp and the response curve.

use super::art::{Art, EDGE, LABEL, Rect, TitleIcon, heat, inside, text_w};
use super::main_win::{H, SHADE_H, W};

pub const BANDS: usize = 10;
/// Gain at the ends of the sliders; the EQ itself goes to ±15 dB, which sits at the end stop.
pub const RANGE_DB: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Title,
    Shade,
    Close,
    On,
    Auto,
    Presets,
    Preamp,
    Band(usize),
}

pub const KEYS: [(Hit, Rect); 3] = [(Hit::On, [14, 18, 26, 12]), (Hit::Auto, [40, 18, 32, 12]), (Hit::Presets, [217, 18, 44, 12])];
const TITLE_KEYS: [(Hit, Rect, TitleIcon); 2] = [(Hit::Shade, [254, 3, 9, 9], TitleIcon::Shade), (Hit::Close, [264, 3, 9, 9], TitleIcon::Close)];
pub const GRAPH: Rect = [86, 17, 113, 19];
pub const TOP: i32 = 38;
const TRAVEL: i32 = 63;
const THUMB: i32 = 11;

pub fn slot_x(i: usize) -> i32 {
    78 + i as i32 * 18
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub shade: bool,
    pub focused: bool,
    pub on: bool,
    pub preamp: f64,
    /// Frequency and gain of the bands shown.
    pub bands: Vec<(f64, f64)>,
    pub down: Option<Hit>,
}

pub fn hit(x: i32, y: i32, shade: bool, bands: usize) -> Option<Hit> {
    if let Some((h, ..)) = TITLE_KEYS.iter().find(|(_, r, _)| inside(*r, x, y)) {
        return Some(*h);
    }
    if shade || y < SHADE_H {
        return Some(Hit::Title);
    }
    if let Some((h, _)) = KEYS.iter().find(|(_, r)| inside(*r, x, y)) {
        return Some(*h);
    }
    let on = |x0: i32| inside([x0, TOP, 14, TRAVEL], x, y);
    if on(21) { Some(Hit::Preamp) } else { (0..bands.min(BANDS)).find(|&i| on(slot_x(i))).map(Hit::Band) }
}

/// Gain for the pointer at `y`; close to the middle it rests on 0 dB.
pub fn gain_at(y: i32) -> f64 {
    let t = f64::from(y - TOP - THUMB / 2) / f64::from(TRAVEL - THUMB);
    let db = (RANGE_DB - t.clamp(0.0, 1.0) * 2.0 * RANGE_DB) * 10.0;
    let db = db.round() / 10.0;
    if db.abs() < 0.6 { 0.0 } else { db }
}

/// Thumb offset inside the slider for `db`.
pub fn thumb_y(db: f64) -> i32 {
    ((RANGE_DB - db.clamp(-RANGE_DB, RANGE_DB)) / (2.0 * RANGE_DB) * f64::from(TRAVEL - THUMB)).round() as i32
}

pub fn freq_label(hz: f64) -> String {
    if hz < 1000.0 {
        return format!("{hz:.0}");
    }
    let k = (hz / 100.0).round() / 10.0;
    if k.fract() == 0.0 || k >= 10.0 { format!("{k:.0}K") } else { format!("{k:.1}K") }
}

fn fader(a: &mut Art, x: i32, db: f64, down: bool) {
    let heat_at = heat(((db / RANGE_DB + 1.0) / 2.0) as f32);
    a.fill(x + 4, TOP, 6, TRAVEL, EDGE);
    a.fill(x + 5, TOP + 1, 1, TRAVEL - 2, 0xff_f0b0);
    a.fill(x + 6, TOP + 1, 3, TRAVEL - 2, heat_at);
    let y = TOP + thumb_y(db);
    a.thumb([x + 1, y, 12, THUMB], down);
    a.fill(x + 4, y + 4, 6, 1, super::art::GLYPH);
    a.fill(x + 4, y + 6, 6, 1, super::art::GLYPH);
}

pub fn draw(v: &View) -> Art {
    let mut a = Art::default();
    a.body(W, if v.shade { SHADE_H } else { H });
    a.title(W, "ORBIS EQUALIZER", 23, !v.focused);
    for (h, r, icon) in TITLE_KEYS {
        a.title_key(r, icon, v.down == Some(h));
    }
    if v.shade {
        return a;
    }
    a.panel(W, H);
    a.label_key(KEYS[0].1, "ON", Some(v.on), v.down == Some(Hit::On));
    // The core recalls the EQ of each output device by itself.
    a.label_key(KEYS[1].1, "AUTO", Some(true), v.down == Some(Hit::Auto));
    a.label_key(KEYS[2].1, "PRESETS", None, v.down == Some(Hit::Presets));
    // Response curve through the band gains.
    let [gx, gy, gw, gh] = GRAPH;
    a.fill(gx, gy, gw, gh, 0x20_2034);
    for i in 0..9 {
        a.fill(gx + 6 + i * 12, gy, 1, gh, 0x3a_3a58);
    }
    a.fill(gx, gy + gh / 2, gw, 1, 0x70_7090);
    if v.on && !v.bands.is_empty() {
        let gains: Vec<f32> = v.bands.iter().map(|b| b.1 as f32).collect();
        let mut prev = None;
        for px in 0..gw {
            let db = curve(&gains, px as f32 / (gw - 1) as f32);
            let y = gy + ((1.0 - (db / RANGE_DB as f32 + 1.0) / 2.0).clamp(0.0, 1.0) * (gh - 1) as f32).round() as i32;
            let (y0, y1) = prev.map_or((y, y), |p: i32| (y.min(p), y.max(p)));
            a.fill(gx + px, y0, 1, (y1 - y0).max(1), heat((db / RANGE_DB as f32 + 1.0) / 2.0));
            prev = Some(y);
        }
    }
    // Scale and faders.
    for (y, s) in [(TOP + 3, "+12DB"), (TOP + 29, "+0DB"), (TOP + 55, "-12DB")] {
        a.text(48, y, s, 0xc9_ab5e);
        a.fill(37, y + 2, 5, 1, 0x7a_7a9a);
        for i in 0..v.bands.len().min(BANDS) {
            a.fill(slot_x(i) - 3, y + 2, 4, 1, 0x7a_7a9a);
        }
    }
    fader(&mut a, 21, v.preamp, v.down == Some(Hit::Preamp));
    a.text(14, 104, "PREAMP", LABEL);
    for (i, &(hz, db)) in v.bands.iter().take(BANDS).enumerate() {
        let x = slot_x(i);
        fader(&mut a, x, if v.on { db } else { 0.0 }, v.down == Some(Hit::Band(i)));
        let s = freq_label(hz);
        a.text(x + 7 - text_w(&s) / 2, 104, &s, if v.on { LABEL } else { 0x7a_7a9a });
    }
    a
}

/// The response curve of the band gains `g` across the graph, for the skins that draw it as a line.
pub fn curve_line(g: &[f32]) -> Vec<(f32, f32)> {
    let [x, y, w, h] = GRAPH.map(|v| v as f32);
    let at = |i: i32| {
        let db = (curve(g, i as f32 / (w - 5.0)) / RANGE_DB as f32).clamp(-1.0, 1.0);
        (x + 2.5 + i as f32, y + h / 2.0 - db * (h / 2.0 - 2.0))
    };
    (0..=GRAPH[2] - 5).map(at).collect()
}

/// Catmull-Rom through `g` at `t` (0..1 across all of them).
pub fn curve(g: &[f32], t: f32) -> f32 {
    let at = |i: isize| g[i.clamp(0, g.len() as isize - 1) as usize];
    let f = t.clamp(0.0, 1.0) * (g.len() - 1) as f32;
    let (i, u) = (f.floor() as isize, f.fract());
    let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    0.5 * (2.0 * p1 + (p2 - p0) * u + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u * u + (3.0 * p1 - p0 - 3.0 * p2 + p3) * u * u * u)
}
