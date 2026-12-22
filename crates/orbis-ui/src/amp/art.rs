//! Pixel art of the Classic Amp skin, drawn as rectangles in skin pixels (no images): the windows paint them as quads,
//! the tests rasterise them. Control positions follow MacAmp's layout constants (MIT, see NOTICE); the art is our own.

/// One filled rectangle in skin pixels; `c` is `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Px {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub c: u32,
}

/// A control's box: x, y, width, height.
pub type Rect = [i32; 4];

pub fn inside([rx, ry, w, h]: Rect, x: i32, y: i32) -> bool {
    x >= rx && y >= ry && x < rx + w && y < ry + h
}

pub const EDGE: u32 = 0x0e_0e18;
pub const BODY_TOP: u32 = 0x3e_3e5c;
pub const BODY_BOTTOM: u32 = 0x29_293f;
pub const LIGHT: u32 = 0x74_749a;
pub const SHADE: u32 = 0x1c_1c2c;
pub const GREEN: u32 = 0x00_e800;
pub const GREEN_DIM: u32 = 0x00_4a00;
pub const SELECT: u32 = 0x00_00c6;
pub const LABEL: u32 = 0xd6_dae4;
const FACE: u32 = 0xbe_ced7;
const FACE_LIP: u32 = 0xac_b1c7;
const FACE_MID: u32 = 0x7c_8797;
const FACE_DARK: u32 = 0x49_596a;
const FACE_LIT: u32 = 0xf2_ffff;
const FACE_DOWN: u32 = 0x7d_8d9c;
pub const GLYPH: u32 = 0x2c_3550;
const GOLD: u32 = 0xec_c574;

/// Lit segments a..g of the digits 0 to 9, bit 0 = a.
pub const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (a, b) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((a + (b - a) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

#[derive(Default)]
pub struct Art(pub Vec<Px>);

impl Art {
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        if w > 0 && h > 0 {
            self.0.push(Px { x, y, w, h, c });
        }
    }

    /// A vertical gradient; neighbouring rows of one colour are one rectangle.
    pub fn grad(&mut self, [x, y, w, h]: Rect, top: u32, bottom: u32) {
        let at = |i: i32| mix(top, bottom, i as f32 / (h - 1).max(1) as f32);
        let mut from = 0;
        for i in 1..=h {
            if i == h || at(i) != at(from) {
                self.fill(x, y + from, w, i - from, at(from));
                from = i;
            }
        }
    }

    /// One-pixel frame: `tl` on the top and left, `br` on the bottom and right.
    pub fn frame(&mut self, [x, y, w, h]: Rect, tl: u32, br: u32) {
        self.fill(x, y, w, 1, tl);
        self.fill(x, y, 1, h, tl);
        self.fill(x, y + h - 1, w, 1, br);
        self.fill(x + w - 1, y, 1, h, br);
    }

    /// Window body: gradient chrome inside a double bevel.
    pub fn body(&mut self, w: i32, h: i32) {
        self.grad([0, 0, w, h], BODY_TOP, BODY_BOTTOM);
        self.frame([0, 0, w, h], EDGE, EDGE);
        self.frame([1, 1, w - 2, h - 2], LIGHT, SHADE);
    }

    /// The ridge around the controls, under the title bar.
    pub fn panel(&mut self, w: i32, h: i32) {
        self.frame([5, 13, w - 10, h - 16], SHADE, SHADE);
        self.frame([6, 14, w - 12, h - 18], 0x6e_6e82, 0x6e_6e82);
    }

    /// Sunken black panel.
    pub fn well(&mut self, [x, y, w, h]: Rect) {
        self.frame([x - 1, y - 1, w + 2, h + 2], SHADE, LIGHT);
        self.fill(x, y, w, h, 0);
    }

    /// Ridges in the bottom right corner of a `w` x `h` window that can be resized there.
    pub fn grip(&mut self, w: i32, h: i32) {
        for i in 0..5 {
            self.fill(w - 5 - i * 3, h - 5, 2, 1, LABEL);
            for j in 0..=(4 - i) {
                self.fill(w - 5 - i * 3, h - 5 - j * 3, 1, 1, 0x9a_9ab8);
            }
        }
    }

    /// Raised button: a flat face inside a two-step bevel. It leaves the last row and column of `r` open and moves into them
    /// while pressed.
    pub fn key(&mut self, [x, y, w, h]: Rect, down: bool) {
        if down {
            self.fill(x, y, w, h, EDGE);
            self.fill(x + 1, y + 1, w - 1, h - 1, FACE_DOWN);
            self.frame([x + 1, y + 1, w - 1, h - 1], FACE_LIP, FACE_MID);
            return;
        }
        let (w, h) = (w - 1, h - 1);
        self.fill(x, y, w, h, FACE);
        self.frame([x + 1, y + 1, w - 3, h - 3], FACE_LIT, FACE_LIP);
        self.frame([x, y, w, h], FACE_LIP, FACE_DARK);
        self.fill(x + 1, y + h - 2, w - 2, 1, FACE_MID);
        self.fill(x + w - 2, y + 1, 1, h - 2, FACE_MID);
    }

    /// Thumb of a slider or scroll bar: shaded silver in a black outline.
    pub fn thumb(&mut self, [x, y, w, h]: Rect, down: bool) {
        self.fill(x, y, w, h, EDGE);
        let inner = [x + 1, y + 1, w - 2, h - 2];
        let (top, bottom) = if down { (FACE_MID, FACE_LIP) } else { (0xe2_e8ee, 0x9a_a6b4) };
        self.grad(inner, top, bottom);
        self.frame(inner, if down { FACE_DARK } else { FACE_LIT }, FACE_DARK);
    }

    /// The shape marked `#` in `rows`, engraved in a button's face: dark along its top and left, lit along its bottom and right.
    pub fn engrave(&mut self, x: i32, y: i32, rows: &[&str], down: bool) {
        let at = |i: i32, j: i32| i >= 0 && j >= 0 && rows.get(j as usize).and_then(|r| r.as_bytes().get(i as usize)) == Some(&b'#');
        let (dark, mid, lit) = if down { (EDGE, FACE_DARK, FACE_LIP) } else { (FACE_DARK, 0x99_a8ba, FACE_LIT) };
        for (j, row) in rows.iter().enumerate() {
            for i in 0..row.len() as i32 {
                let j = j as i32;
                let c = match () {
                    () if !at(i, j) => continue,
                    () if !at(i, j - 1) => dark,
                    () if !at(i, j + 1) => lit,
                    () if !at(i - 1, j) => dark,
                    () if !at(i + 1, j) => lit,
                    () => mid,
                };
                self.fill(x + i, y + j, 1, 1, c);
            }
        }
    }

    /// Coloured pixels: `color` gives each letter of `rows` its colour, `None` leaves a hole.
    pub fn pixels(&mut self, x: i32, y: i32, rows: &[&str], color: impl Fn(u8) -> Option<u32>) {
        for (j, row) in rows.iter().enumerate() {
            for (i, c) in row.bytes().enumerate() {
                if let Some(c) = color(c) {
                    self.fill(x + i as i32, y + j as i32, 1, 1, c);
                }
            }
        }
    }

    /// The sunken on/off lamp of a toggle in the corner of its button `r`.
    pub fn lamp(&mut self, [x, y, ..]: Rect, on: bool, down: bool) {
        let (x, y) = (x + 4 + i32::from(down), y + 3 + i32::from(down));
        self.frame([x, y, 5, 4], if down { EDGE } else { FACE_DARK }, if down { FACE_LIP } else { 0xd8_dcf4 });
        self.fill(x + 1, y + 1, 3, 2, if on { 0x00_dc00 } else { 0x0c_5c0c });
    }

    /// Button with a caption; `led` draws the on/off lamp of a toggle.
    pub fn label_key(&mut self, r: Rect, text: &str, led: Option<bool>, down: bool) {
        self.key(r, down);
        if let Some(on) = led {
            self.lamp(r, on, down);
        }
        let [x, y, w, h] = r;
        let left = if led.is_some() { 10 } else { 2 };
        let d = i32::from(down);
        self.text(x + left + (w - 3 - left - text_w(text) + 1) / 2 + d, y + (h - 6) / 2 + d, text, if down { EDGE } else { GLYPH });
    }

    /// Title bar: gold ribs either side of the caption (`dim` when another window has the focus).
    pub fn title(&mut self, w: i32, text: &str, right: i32, dim: bool) {
        let tw = text_w(text) + text.len() as i32;
        let tx = (w - tw) / 2;
        let ribs = if dim { [0x7c_7c8e, 0x9a_9aac, 0x4a_4a5c, 0x3a_3a4c, 0x7c_7c8e] } else { [GOLD, 0xff_fbf0, 0x5e_584e, 0x3c_3428, GOLD] };
        for (x0, x1) in [(17, tx - 5), (tx + tw + 4, w - right)] {
            self.fill(x0 - 1, 4, x1 - x0 + 2, 7, EDGE);
            for (y, c) in ribs.into_iter().enumerate() {
                self.fill(x0, 5 + y as i32, x1 - x0, 1, c);
            }
        }
        // Bold: each letter twice, one pixel apart, over its shadow.
        for (i, ch) in text.chars().enumerate() {
            let x = tx + i as i32 * 6;
            let s = ch.to_string();
            self.text(x + 1, 6, &s, EDGE);
            self.text(x, 5, &s, if dim { 0x8a_8a9c } else { LABEL });
            self.text(x + 1, 5, &s, if dim { 0x8a_8a9c } else { LABEL });
        }
    }

    /// 9x9 title-bar button: a bare gold shape, on a gold plate while pressed.
    pub fn title_key(&mut self, [x, y, w, h]: Rect, icon: TitleIcon, down: bool) {
        if down {
            self.fill(x, y, w, h, 0xa8_9058);
        }
        // Brown to cream, `a` to `e`.
        let ramp = |c: u8| {
            if icon == TitleIcon::Menu {
                return (c != b'.').then_some(if down { EDGE } else { GOLD });
            }
            let c = c.checked_sub(b'a')?;
            Some(mix(0x4e_4424, 0xf6_f8e8, f32::from(c) / 4.0))
        };
        let rows: &[&str] = match icon {
            TitleIcon::Menu => &["", "..d......", ".dcd.....", ".d.d...d.", "dc.d..dcd", "...d..d.d", "...dcd...", "....d....", ""],
            TitleIcon::Minimize => &["", "..aaaaa..", ".aaaaaaa.", ".bbbbbbb.", ".ccccccc.", ".ddddddd.", ".eeeeeee.", "..eeeee..", ""],
            TitleIcon::Shade => &["", "..eeeee..", ".eeeeeee.", ".ccccccc.", ".bbbbbbb.", ".bbbbbbb.", ".bbbbbbb.", "..aaaaa..", ""],
            TitleIcon::Close => &["", ".cbaaabc.", ".bdbabdb.", ".abdbdba.", ".aabebaa.", ".abdbdba.", ".bdbabdb.", ".cbaaabc.", ""],
        };
        self.pixels(x, y, rows, ramp);
    }

    /// Pixel text in the 5x5 cell font; characters it lacks leave a gap (see [`has_glyphs`]).
    pub fn text(&mut self, x: i32, y: i32, text: &str, c: u32) {
        for (i, ch) in text.chars().enumerate() {
            let Some(rows) = glyph(ch) else { continue };
            for (dy, bits) in rows.into_iter().enumerate() {
                let mut col = 0;
                while col < 5 {
                    if bits & (16 >> col) == 0 {
                        col += 1;
                        continue;
                    }
                    let start = col;
                    while col < 5 && bits & (16 >> col) != 0 {
                        col += 1;
                    }
                    self.fill(x + i as i32 * 5 + start, y + dy as i32, col - start, 1, c);
                }
            }
        }
    }

    /// 9x13 seven-segment digit; unlit segments stay faintly visible in `off` as on the real LCD.
    pub fn digit(&mut self, x: i32, y: i32, n: u32, on: u32, off: Option<u32>) {
        const SEG: [Rect; 7] = [[1, 0, 7, 1], [8, 1, 1, 5], [8, 7, 1, 5], [1, 12, 7, 1], [0, 7, 1, 5], [0, 1, 1, 5], [1, 6, 7, 1]];
        let lit = SEGMENTS[(n % 10) as usize];
        for (i, [sx, sy, w, h]) in SEG.into_iter().enumerate() {
            if let Some(c) = if lit & (1 << i) != 0 { Some(on) } else { off } {
                self.fill(x + sx, y + sy, w, h, c);
            }
        }
    }

    /// Horizontal groove with a thumb; `at` is the thumb's left edge inside the groove.
    pub fn slider(&mut self, [x, y, w, h]: Rect, color: u32, at: i32, down: bool) {
        // A sunken rounded groove, darker towards its top.
        let top = y + h / 2 - 3;
        self.fill(x + 1, top, w - 2, 6, EDGE);
        self.fill(x, top + 1, w, 4, EDGE);
        self.fill(x + 2, top + 6, w - 3, 1, LIGHT);
        self.fill(x + 2, top + 1, w - 4, 1, mix(color, 0, 0.45));
        self.fill(x + 1, top + 2, w - 2, 1, mix(color, 0, 0.2));
        self.fill(x + 1, top + 3, w - 2, 2, color);
        self.fill(x + 2, top + 5, w - 4, 1, mix(color, 0, 0.1));
        self.thumb([x + at, y + 1, 14, 11], down);
        for i in 0..3 {
            self.fill(x + at + 4 + i * 2, y + 4, 1, 5, GLYPH);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleIcon {
    Menu,
    Minimize,
    Shade,
    Close,
}

/// Green at 0 through yellow to red at 1: spectrum bars, volume and equalizer grooves.
pub fn heat(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { mix(0x18_c018, 0xe0_d020, t * 2.0) } else { mix(0xe0_d020, 0xe0_4010, t * 2.0 - 1.0) }
}

pub fn text_w(s: &str) -> i32 {
    s.chars().count() as i32 * 5
}

/// True when the pixel font can write all of `s`; other text is drawn with a system font.
pub fn has_glyphs(s: &str) -> bool {
    s.chars().all(|c| c == ' ' || glyph(c).is_some())
}

/// `m:ss`, or `h:mm:ss` from an hour up.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Five rows of five bits, leftmost pixel in bit 4.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c.to_ascii_uppercase() {
        'A' => [0x0c, 0x12, 0x1e, 0x12, 0x12],
        'B' => [0x1c, 0x12, 0x1c, 0x12, 0x1c],
        'C' => [0x0e, 0x10, 0x10, 0x10, 0x0e],
        'D' => [0x1c, 0x12, 0x12, 0x12, 0x1c],
        'E' => [0x1e, 0x10, 0x1c, 0x10, 0x1e],
        'F' => [0x1e, 0x10, 0x1c, 0x10, 0x10],
        'G' => [0x0e, 0x10, 0x16, 0x12, 0x0e],
        'H' => [0x12, 0x12, 0x1e, 0x12, 0x12],
        'I' => [0x1c, 0x08, 0x08, 0x08, 0x1c],
        'J' => [0x02, 0x02, 0x02, 0x12, 0x0c],
        'K' => [0x12, 0x14, 0x18, 0x14, 0x12],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x1e],
        'M' => [0x11, 0x1b, 0x15, 0x11, 0x11],
        'N' => [0x12, 0x1a, 0x16, 0x12, 0x12],
        'O' => [0x0c, 0x12, 0x12, 0x12, 0x0c],
        'P' => [0x1c, 0x12, 0x1c, 0x10, 0x10],
        'Q' => [0x0c, 0x12, 0x12, 0x14, 0x0a],
        'R' => [0x1c, 0x12, 0x1c, 0x14, 0x12],
        'S' => [0x0e, 0x10, 0x0c, 0x02, 0x1c],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x12, 0x12, 0x12, 0x12, 0x0c],
        'V' => [0x12, 0x12, 0x12, 0x14, 0x08],
        'W' => [0x11, 0x11, 0x15, 0x1b, 0x11],
        'X' => [0x12, 0x12, 0x0c, 0x12, 0x12],
        'Y' => [0x11, 0x0a, 0x04, 0x04, 0x04],
        'Z' => [0x1e, 0x02, 0x0c, 0x10, 0x1e],
        '0' => [0x0c, 0x12, 0x12, 0x12, 0x0c],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x0e],
        '2' => [0x1c, 0x02, 0x0c, 0x10, 0x1e],
        '3' => [0x1c, 0x02, 0x0c, 0x02, 0x1c],
        '4' => [0x12, 0x12, 0x1e, 0x02, 0x02],
        '5' => [0x1e, 0x10, 0x1c, 0x02, 0x1c],
        '6' => [0x0c, 0x10, 0x1c, 0x12, 0x0c],
        '7' => [0x1e, 0x02, 0x04, 0x08, 0x08],
        '8' => [0x0c, 0x12, 0x0c, 0x12, 0x0c],
        '9' => [0x0c, 0x12, 0x0e, 0x02, 0x0c],
        '.' => [0, 0, 0, 0, 0x08],
        ',' => [0, 0, 0, 0x08, 0x10],
        ':' => [0, 0x08, 0, 0x08, 0],
        ';' => [0, 0x08, 0, 0x08, 0x10],
        '-' | '–' | '—' => [0, 0, 0x1e, 0, 0],
        '+' => [0, 0x04, 0x0e, 0x04, 0],
        '=' => [0, 0x1e, 0, 0x1e, 0],
        '_' => [0, 0, 0, 0, 0x1e],
        '/' => [0x02, 0x04, 0x04, 0x08, 0x10],
        '\\' => [0x10, 0x08, 0x04, 0x04, 0x02],
        '(' => [0x04, 0x08, 0x08, 0x08, 0x04],
        ')' => [0x08, 0x04, 0x04, 0x04, 0x08],
        '[' => [0x0c, 0x08, 0x08, 0x08, 0x0c],
        ']' => [0x0c, 0x04, 0x04, 0x04, 0x0c],
        '\'' | '’' | '‘' | '`' => [0x08, 0x08, 0, 0, 0],
        '"' | '“' | '”' => [0x14, 0x14, 0, 0, 0],
        '!' => [0x08, 0x08, 0x08, 0, 0x08],
        '?' => [0x1c, 0x02, 0x0c, 0, 0x08],
        '&' => [0x08, 0x14, 0x08, 0x14, 0x0a],
        '*' => [0x0a, 0x04, 0x1f, 0x04, 0x0a],
        '#' => [0x0a, 0x1f, 0x0a, 0x1f, 0x0a],
        '%' => [0x12, 0x04, 0x08, 0x12, 0],
        '$' => [0x0e, 0x14, 0x0e, 0x05, 0x1e],
        '@' => [0x0c, 0x16, 0x16, 0x10, 0x0c],
        _ => return None,
    })
}
