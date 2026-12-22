//! Pictures of the Cobalt Amp skin as SVG: brushed silver, navy title bars and a dotted blue display, in the manner of the
//! 2004 players. The art is our own. [`super::float_paint`] rasterises each of them once.

use super::art::TitleIcon;
use super::float_art::{Gradient, Icon, NO_LINE, Svg};
use super::main_win::{H, W};

pub const LIGHT: &str = "#e8edf7";
pub const INK: &str = "#1b2434";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Piece {
    /// The main window under its title bar, without anything that changes.
    Main,
    /// The equalizer without its sliders.
    Eq,
    /// Round button, pressed or not.
    Key(Icon, bool),
    /// Capsule button by width; on, pressed.
    Pill(i32, bool, bool),
    Glyph(Icon, &'static str),
    Lamp(bool),
    Cap(bool),
    Seek(bool),
    Knob(bool),
    Bolt(bool),
    /// Title bar button in a frame, or bare on the equalizer; pressed.
    Mark(TitleIcon, bool, bool),
    /// The playlist's display.
    Lcd,
    Arrows,
    Grip,
}

pub const PILLS: [i32; 6] = [18, 23, 26, 28, 32, 44];

pub(super) const GRADIENTS: [Gradient; 16] = [
    ("chassis", 'v', "0:f4f6fb 12:cdd3dd 46:dfe3ea 70:a4abb9 84:858d9c 94:5f6776 100:4a5160"),
    ("wing", 'v', "0:ffffff 16:e6e9f0 52:c4cad5 80:a8afbc 95:dfe3ea 100:8a92a1"),
    ("shelf", 'v', "0:ffffff 30:e2e6ed 100:b4bbc8"),
    ("glass", 'v', "0:16305f 14:1c3d7d 70:20458c 100:2a57a6"),
    ("shine", 'v', "0:ffffff:.26 100:ffffff:0"),
    ("lip", 'v', "0:4b5464 45:9aa3b2 100:ffffff"),
    ("rim", 'v', "0:ffffff 30:dfe3eb 62:8a93a3 100:59616f"),
    ("face", 'v', "0:ffffff 38:eceff5 72:bcc3cf 100:e9edf4"),
    ("faceDown", 'v', "0:9aa4b5 50:c3cbd8 100:eef2f9"),
    ("blue", 'v', "0:8fb2ee 20:4a76c2 55:27509c 100:5d8bd8"),
    ("blueDown", 'v', "0:1c3d7d 60:2f5cab 100:7ba4ea"),
    ("lampOn", 'r', "0:ffffff 30:9cd0ff 68:2b86ff 100:0b4fd0"),
    ("lampOff", 'v', "0:5c6575 50:a7afbd 100:eef1f6"),
    ("glow", 'r', "0:3f9bff:.75 55:2b86ff:.34 100:2b86ff:0"),
    ("bolt", 'v', "0:fff3a0 40:ffb62e 100:ee5a0e"),
    ("folder", 'v', "0:ffffff 14:e9ecf2 60:cdd2dc 100:b3bac7"),
];

fn title_mark(g: &mut Svg, i: TitleIcon, c: &str) {
    match i {
        TitleIcon::Menu => {
            g.line([-2.0, 2.0, 2.0, -2.0], c, 1.0);
            g.path("M-2.6 -2.6H.2L-2.6 .2ZM2.6 2.6H-.2L2.6 -.2Z", c, NO_LINE);
        }
        TitleIcon::Minimize => g.line([-2.0, 1.8, 2.0, 1.8], c, 1.3),
        TitleIcon::Shade => g.rect([-2.3, -1.6, 4.6, 3.2], 0.4, "none", (c, 0.9)),
        TitleIcon::Close => [-2.0, 2.0].into_iter().for_each(|d| g.line([-2.0, d, 2.0, -d], c, 1.1)),
    }
}

/// A blue display let into the silver.
fn display(g: &mut Svg, [x, y, w, h]: [f32; 4], r: f32) {
    g.0.push_str(
        r##"<defs><pattern id="dots" width="2" height="2" patternUnits="userSpaceOnUse"><rect width="1" height="1" fill="#0b2456"/></pattern></defs>"##,
    );
    g.rect([x - 1.0, y - 1.0, w + 2.0, h + 2.0], r + 1.0, "lip", NO_LINE);
    g.rect([x, y, w, h], r, "glass", ("#0b1a3c", 0.7));
    g.at(0.0, 0.0, (1.0, 1.0), 0.75, |g| g.rect([x + 1.0, y + 1.0, w - 2.0, h - 2.0], r - 1.0, "dots", NO_LINE));
    g.rect([x + 1.4, y + 0.9, w - 2.8, 4.0], (r - 1.4).min(2.0), "shine", NO_LINE);
}

fn main(g: &mut Svg) {
    let (w, h) = (W as f32, H as f32);
    g.path(&format!("M.6 16H{0}V{1}Q{0} {2} {3} {2}H4Q.6 {2} .6 {1}Z", w - 0.6, h - 4.0, h - 0.6, w - 4.0), "chassis", NO_LINE);
    g.line([1.2, 16.0, 1.2, h - 5.0], "#ffffff", 0.8);
    g.line([w - 1.2, 16.0, w - 1.2, h - 5.0], "#707988", 0.8);
    display(g, [5.0, 21.0, 265.0, 49.0], 5.5);
    // Marks of the left column, and its edge.
    for y in [28.0, 36.0, 44.0, 52.0, 60.0] {
        g.line([12.4, y, 15.6, y], "#8fabdf", 1.0);
    }
    g.line([20.5, 25.0, 20.5, 66.0], "#4d74bb", 0.5);
    // The silver shelf over the display's lower right, which carries the sliders.
    let shelf = "M95 71.4C103 71.4 102 55.8 113 55.8H264Q271.4 55.8 271.4 63V71.4Z";
    g.at(0.0, -0.9, (1.0, 1.0), 0.55, |g| g.path(shelf, "#0b1a3c", NO_LINE));
    g.path(shelf, "shelf", ("#ffffff", 0.5));
    for [x, y, w] in [[112.0, 63.5, 58.0], [181.0, 63.5, 30.0], [18.0, 77.0, 244.0]] {
        g.line([x, y + 0.7, x + w, y + 0.7], "#ffffff", 3.4);
        g.line([x, y, x + w, y], "#5b6474", 3.4);
        g.line([x, y + 0.2, x + w, y + 0.2], "#8e97a6", 1.9);
    }
    // The white wing under shuffle, repeat and the bolt.
    let wing = format!("M152 {0}C163 112 157 85.6 170 85.6H{1}V{2}Q{1} {0} {3} {0}Z", h - 0.6, w - 0.6, h - 4.0, w - 4.0);
    g.at(-0.8, -0.8, (1.0, 1.0), 0.5, |g| g.path(&wing, "#3f4959", NO_LINE));
    g.path(&wing, "wing", ("#ffffff", 0.5));
}

fn eq(g: &mut Svg) {
    let (w, h) = (W as f32, H as f32);
    g.rect([0.4, 0.4, w - 0.8, h - 0.8], 4.0, "#aeb5c2", ("#4a5160", 0.8));
    g.rect([1.2, 1.2, w - 2.4, 10.0], 3.2, "#c9ced8", NO_LINE);
    // A folder whose tab holds the title.
    let folder = "M4 111V20Q4 15.4 9 15.4H14C20 15.4 18 3.2 26 3.2H86C94 3.2 92 15.4 98 15.4H266Q271 15.4 271 20V111Q271 113.4 268 113.4H7Q4 113.4 4 111Z";
    g.at(0.0, -0.8, (1.0, 1.0), 0.6, |g| g.path(folder, "#57606f", NO_LINE));
    g.path(folder, "folder", ("#ffffff", 0.7));
    // Grid of the response curve.
    for i in 0..=10u8 {
        let x = 87.5 + 11.0 * f32::from(i);
        g.line([x, 18.0, x, 35.0], "#a3acbb", 0.35);
    }
    for y in [18.0, 22.2, 30.8, 35.0] {
        g.line([87.0, y, 198.0, y], "#a3acbb", 0.35);
    }
    g.line([87.0, 26.5, 198.0, 26.5], "#7c889b", 0.6);
    // Scale between the preamp and the bands.
    for x in [38.5, 72.5] {
        g.line([x, 43.5, x, 95.5], "#6d7788", 0.5);
        for i in 0..=8u8 {
            let y = 43.5 + 6.5 * f32::from(i);
            g.line([x - if i % 4 == 0 { 2.0 } else { 1.0 }, y, x + if i % 4 == 0 { 2.0 } else { 1.0 }, y], "#6d7788", 0.6);
        }
    }
    g.rect([13.0, 102.4, 249.0, 8.0], 1.2, "#69728a", ("#4d5669", 0.4));
}

impl Piece {
    /// Every picture the windows use.
    pub fn all() -> Vec<Self> {
        const BOTH: [bool; 2] = [false, true];
        let mut out = vec![Self::Main, Self::Eq, Self::Lcd, Self::Arrows, Self::Grip];
        for down in BOTH {
            out.extend(Icon::TRANSPORT.into_iter().chain(Icon::MENUS).map(|i| Self::Key(i, down)));
            out.extend([Self::Lamp(down), Self::Cap(down), Self::Seek(down), Self::Knob(down), Self::Bolt(down)]);
            for on in BOTH {
                out.extend(PILLS.map(|w| Self::Pill(w, on, down)));
                out.extend([TitleIcon::Menu, TitleIcon::Minimize, TitleIcon::Shade, TitleIcon::Close].map(|i| Self::Mark(i, on, down)));
            }
        }
        for c in [LIGHT, INK] {
            out.extend(Icon::TRANSPORT.into_iter().chain([Icon::Shuffle, Icon::Repeat]).map(|i| Self::Glyph(i, c)));
        }
        out
    }

    /// Width and height in skin pixels.
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Main | Self::Eq => (W as f32, H as f32),
            Self::Key(..) => (24.0, 24.0),
            Self::Pill(w, ..) => (w as f32, 13.0),
            Self::Glyph(..) => (12.0, 12.0),
            Self::Lamp(_) => (14.0, 14.0),
            Self::Cap(_) => (14.0, 11.0),
            Self::Seek(_) => (29.0, 10.0),
            Self::Knob(_) => (13.0, 13.0),
            Self::Bolt(_) => (17.0, 17.0),
            Self::Mark(..) => (10.0, 10.0),
            Self::Lcd => (99.0, 31.0),
            Self::Arrows => (10.0, 13.0),
            Self::Grip => (14.0, 14.0),
        }
    }

    pub(super) fn draw(self, g: &mut Svg) {
        let (w, h) = self.size();
        let centre = |g: &mut Svg, f: &dyn Fn(&mut Svg)| g.at(w / 2.0, h / 2.0, (1.0, 1.0), 1.0, f);
        match self {
            Self::Main => main(g),
            Self::Eq => eq(g),
            Self::Key(i, down) => centre(g, &|g| {
                let r = if i == Icon::Play { 10.6 } else { 9.6 };
                g.dot(0.0, 0.6, r + 0.6, "#ffffff", NO_LINE);
                g.dot(0.0, 0.0, r + 0.3, "#3b4453", NO_LINE);
                g.dot(0.0, 0.0, r - 0.4, "rim", NO_LINE);
                g.dot(0.0, 0.0, r - 2.2, if down { "faceDown" } else { "face" }, ("#7b8494", 0.5));
                g.icon(i, 0.0, if down { 0.5 } else { 0.0 }, if i == Icon::Play { 0.9 } else { 0.8 }, if down { "#27509c" } else { INK });
            }),
            Self::Pill(_, on, down) => {
                g.rect([0.2, 0.7, w - 0.4, 12.0], 6.0, "#ffffff", NO_LINE);
                g.rect([0.2, 0.2, w - 0.4, 11.9], 5.95, "#465062", NO_LINE);
                g.rect([0.8, 0.8, w - 1.6, 10.7], 5.35, "rim", NO_LINE);
                let face = match (on, down) {
                    (false, false) => "face",
                    (false, true) => "faceDown",
                    (true, false) => "blue",
                    (true, true) => "blueDown",
                };
                g.rect([1.7, 1.7, w - 3.4, 8.9], 4.45, face, (if on { "#1b3a78" } else { "#7b8494" }, 0.4));
            }
            Self::Glyph(i, c) => centre(g, &|g| g.icon(i, 0.0, 0.0, 0.62, c)),
            Self::Lamp(on) => centre(g, &|g| {
                if on {
                    g.dot(0.0, 0.0, 6.6, "glow", NO_LINE);
                }
                g.dot(0.0, 0.3, 3.7, "#ffffff", NO_LINE);
                g.dot(0.0, 0.0, 3.4, "#465062", NO_LINE);
                g.dot(0.0, 0.0, 2.6, if on { "lampOn" } else { "lampOff" }, NO_LINE);
            }),
            Self::Cap(down) => {
                g.rect([0.6, 1.6, 12.8, 8.0], 4.0, "#465062", NO_LINE);
                g.rect([1.2, 2.1, 11.6, 6.8], 3.4, if down { "blue" } else { "face" }, ("rim", 0.7));
            }
            Self::Seek(down) => {
                g.rect([0.6, 0.6, 27.8, 8.8], 4.4, "#465062", NO_LINE);
                g.rect([1.2, 1.1, 26.6, 7.6], 3.8, if down { "blue" } else { "face" }, ("rim", 0.8));
            }
            Self::Knob(down) => centre(g, &|g| {
                g.dot(0.0, 0.7, 5.6, "#59616f", NO_LINE);
                g.dot(0.0, 0.0, 5.4, "#3b4453", NO_LINE);
                g.dot(0.0, 0.0, 4.7, if down { "blue" } else { "face" }, ("#ffffff", 0.5));
            }),
            Self::Bolt(down) => centre(g, &|g| {
                g.at(0.8, 0.8, (1.0, 1.0), 0.35, |g| g.icon(Icon::Bolt, 0.0, 0.0, 1.12, INK));
                g.icon(Icon::Bolt, 0.0, 0.0, 1.12, if down { "#c43f00" } else { "#e0500a" });
                g.icon(Icon::Bolt, -0.1, -0.1, 0.92, if down { "#ff9a1c" } else { "bolt" });
            }),
            Self::Mark(i, framed, down) => centre(g, &|g| {
                if framed {
                    g.rect([-4.3, -4.3, 8.6, 8.6], 1.6, if down { "#6f94d8" } else { "#2c416c" }, ("#b9c4d8", 0.7));
                }
                let c = match (framed, down) {
                    (true, _) => LIGHT,
                    (false, true) => "#27509c",
                    (false, false) => "#5d6677",
                };
                title_mark(g, i, c);
            }),
            Self::Lcd => display(g, [1.0, 1.0, 97.0, 28.6], 5.0),
            Self::Arrows => {
                g.path("M1.8 5.6L5 1.8L8.2 5.6Z", "none", ("#27509c", 0.9));
                g.path("M1.8 7.6L5 11.4L8.2 7.6Z", "none", ("#27509c", 0.9));
            }
            Self::Grip => {
                for i in [2.0, 6.0, 10.0] {
                    g.line([i + 0.6, 12.6, 12.6, i + 0.6], "#ffffff", 1.0);
                    g.line([i, 12.0, 12.0, i], "#59616f", 0.9);
                }
            }
        }
    }
}
