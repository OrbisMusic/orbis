//! Pictures of the Float Amp skin as SVG, ported from MacAmp Float Orbit by AlexReL (MIT, see NOTICE). They hold no text:
//! the windows write it with the system font. [`super::float_paint`] rasterises each of them once.

use super::Skin;
use super::art::TitleIcon;
use super::cobalt_art::Piece;
use std::fmt::Write;

pub const INK: &str = "#202832";
pub const TEXT: &str = "#edf5ff";
pub const LIT: &str = "#65dfff";
pub const PRESS: &str = "#007bb9";
pub const SLEEPY: &str = "#63778e";
const CYAN: &str = "#6ddcff";
const SUB: &str = "#92a6bd";
const WHITE: &str = "#ffffff";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Back,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    Repeat,
    Shuffle,
    Bolt,
    Plus,
    Minus,
    Select,
    Dots,
    Folder,
    Volume,
}

impl Icon {
    pub const TRANSPORT: [Self; 6] = [Self::Back, Self::Play, Self::Pause, Self::Stop, Self::Next, Self::Eject];
    /// On the playlist's round buttons, in the order of its menus.
    pub const MENUS: [Self; 5] = [Self::Plus, Self::Minus, Self::Select, Self::Dots, Self::Folder];

    fn path(self) -> &'static str {
        match self {
            Self::Back => "M-5 -4H-3.8V4H-5ZM4.6 -4.2V4.2L-2.9 0Z",
            Self::Next => "M5 -4H3.8V4H5ZM-4.6 -4.2V4.2L2.9 0Z",
            Self::Play => "M-3.3 -4.7Q-3.3 -5.6 -2.35 -5.04L5.05 -.65Q6.05 0 5.05 .65L-2.35 5.04Q-3.3 5.6 -3.3 4.7Z",
            Self::Pause => "M-3.5 -4H-1.08V4H-3.5ZM1.08 -4H3.5V4H1.08Z",
            Self::Stop => "M-2.73 -3.65H2.73Q3.65 -3.65 3.65 -2.73V2.73Q3.65 3.65 2.73 3.65H-2.73Q-3.65 3.65 -3.65 2.73V-2.73Q-3.65 -3.65 -2.73 -3.65Z",
            Self::Eject => "M-5 1L0 -4.35L5 1ZM-4.85 2.3H4.85V3.85H-4.85Z",
            Self::Repeat => {
                "M1.75 -5.55L5 -3L1.75 -.45V-2.22H-2.25C-4.6 -2.22 -4.65 .52 -3.87 1.43L-4.99 2.42C-6.9 .2 -5.8 -3.79 -2.25 -3.79H1.75Z\
                 M-1.75 5.55L-5 3L-1.75 .45V2.22H2.25C4.6 2.22 4.65 -.52 3.87 -1.43L4.99 -2.42C6.9 -.2 5.8 3.79 2.25 3.79H-1.75Z"
            }
            Self::Shuffle => {
                "M-6 -3.7H-4Q-2.8 -3.7 -1.4 -2.3L-.9 -1.7L-2 -.53Q-3 -2.2 -4.2 -2.2H-6Z\
                 M-6 2.2H-4.3C-1.8 2.2 -.84 -3.7 2.6 -3.7H3.2V-5.4L6.3 -3L3.2 -.5V-2.2H2.7C.35 -2.2 -.64 3.7 -4.1 3.7H-6Z\
                 M.14 1.85L1.2 .7Q2.1 2.2 2.9 2.2H3.2V.5L6.3 3L3.2 5.4V3.7H2.8Q1.5 3.7 .14 1.85Z"
            }
            Self::Bolt => "M.3 -6.1H4.7L1 .12H4.2L-3 6.9L-1 1H-4Z",
            Self::Plus => "M-5 -.8H-.8V-5H.8V-.8H5V.8H.8V5H-.8V.8H-5Z",
            Self::Minus => "M-5 -.82H5V.82H-5Z",
            Self::Select => "M-5 0L-3.7 -1.3L-1.25 1.15L3.8 -4L5.15 -2.6L-1.25 3.92Z",
            Self::Dots => {
                "M-4.7 0a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0 -2.2 0ZM-1.1 0a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0 -2.2 0Z\
                 M2.5 0a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0 -2.2 0Z"
            }
            Self::Folder => "M-5 -3.6H-.8L.6 -2.3H5V3.75H-5ZM-3.9 -2.5V2.65H3.9V-1.2H.18L-1.3 -2.5Z",
            Self::Volume => "M-4 -1.6H-2.6L.15 -3.8V3.8L-2.6 1.6H-4ZM1.25 -1.9L2 -2.55Q4.05 0 2 2.55L1.25 1.87Q2.78 0 1.25 -1.9Z",
        }
    }
}

/// One picture; the flags are `on` and `down`, the strings colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sprite {
    /// The main window without anything that changes.
    Main,
    Pressed(Icon),
    Status(Icon),
    /// Lit dot of the main window's left column.
    Lamp,
    Shuffle(bool, bool),
    Repeat(bool, bool),
    /// EQ and PL.
    Badge(bool, bool),
    Cap(bool),
    Seek(bool),
    Logo,
    Mark(TitleIcon, &'static str),
    Small(Icon, &'static str),
    /// The equalizer without its sliders.
    Eq,
    EqTrack,
    EqGrip(bool),
    /// ON, AUTO and PRESETS, by width.
    Toggle(i32, bool, bool),
    TopLeft,
    TopTitle,
    TopTile,
    TopRight,
    FootLeft,
    FootTile,
    FootRight,
    MenuDown(Icon),
    Corner,
    /// A picture of the Cobalt Amp skin.
    Cobalt(Piece),
}

pub const ON_W: i32 = 26;
pub const AUTO_W: i32 = 32;
pub const PRESETS_W: i32 = 44;

/// Id, direction (`v`, `h`, `d`iagonal or `r`adial) and stops: percent, colour, opacity.
pub(super) type Gradient = (&'static str, char, &'static str);
const GRADIENTS: [Gradient; 21] = [
    ("plane", 'd', "0:ffffff 18:e8edf4 41:d2dbe4 69:b5c0ce 86:cbd4de 100:97a3b1"),
    ("rim", 'v', "0:ffffff 40:f0f6ff 71:a1adba 100:687789"),
    ("edge", 'h', "0:fdfefe 12:bccee0 16:788898 23:f5faff 48:a9b8c7 64:f7fbff 83:a5b7c7 95:8292a3 100:e8f3ff"),
    ("lip", 'v', "0:51606e 22:7d8a97 53:b9c8d5 90:f3f8ff 100:ffffff"),
    ("lcd", 'v', "0:101c2b 7:0c1724 49:060e18 86:091421 100:112438"),
    ("screen", 'v', "0:172333 13:0d1827 55:09121f 94:0c1725 100:111f2e"),
    ("shimmer", 'd', "0:ffffff:.18 48:bbd8fb:.045 75:a2cdff:.015 100:7ca6d8:0"),
    ("fade", 'h', "0:b5eaff:0 42:d6f6ff:.54 52:ffffff:.85 63:c6e5ff:.47 100:bce7ff:0"),
    ("key", 'v', "0:ffffff 15:f7fafc 51:e6edf4 84:ccd7e3 100:a5b2c0"),
    ("puck", 'v', "0:36495b 12:25384c 52:102336 90:0b1724 100:1a3248"),
    ("electric", 'v', "0:dafaff 19:8ae5ff 55:43c5fe 86:1aa8f6 100:087cc9"),
    ("lamp", 'r', "0:edffff 27:87ecff 64:4bceff 100:007cce"),
    ("aura", 'r', "0:5edfff:.62 40:27c5ff:.38 70:0c9bff:.17 100:2a9bff:0"),
    ("metalbar", 'v', "0:fffffe 12:edf6fa 32:c9d4e0 51:aab6c5 78:dbe5ef 100:f5feff"),
    ("cyanRim", 'v', "0:f0ffff 30:a0f2ff 79:2fc7ff 100:097fcf"),
    ("steel", 'd', "0:8393a7 15:ecf6ff 28:ffffff 60:9fabbb 83:cad4de 100:71849b"),
    ("orbital", 'v', "0:fdfefe 3:e8f0f9 15:b8c6d5 26:cad7e2 50:edf3f9 72:b4c1d0 77:f9fcff 94:bcc8d7 100:7f8da0"),
    ("deck", 'v', "0:050e1c 11:141f2e 48:263749 79:1c2c3d 100:0a131e"),
    ("plate", 'v', "0:edf4ff 7:ffffff 12:e7eff5 58:d1dbe6 86:b9c8d7 100:b9c8d7"),
    ("media", 'v', "0:b9c8d7 7:b9c8d7 14:eaf2fa 56:c5d0dc 80:b9c8d7 93:e1eaf5 100:768595"),
    ("slotTop", 'v', "0:65768b 36:889bae 100:ffffff"),
];

fn defs(gradients: &[Gradient]) -> String {
    let mut out = String::new();
    for (id, dir, stops) in gradients {
        let (tag, at) = match dir {
            'r' => ("radialGradient", r#"cx="50%" cy="50%" r="50%""#),
            'h' => ("linearGradient", r#"x1="0%" x2="100%" y1="0%" y2="0%""#),
            'd' => ("linearGradient", r#"x1="0%" x2="100%" y1="0%" y2="100%""#),
            _ => ("linearGradient", r#"x1="0%" x2="0%" y1="0%" y2="100%""#),
        };
        let _ = write!(out, r#"<{tag} id="{id}" {at}>"#);
        for stop in stops.split(' ') {
            let mut s = stop.split(':');
            let (at, c, o) = (s.next().unwrap_or("0"), s.next().unwrap_or("000000"), s.next().unwrap_or("1"));
            let _ = write!(out, r##"<stop offset="{at}%" stop-color="#{c}" stop-opacity="{o}"/>"##);
        }
        let _ = write!(out, "</{tag}>");
    }
    out
}

pub(super) type Box4 = [f32; 4];
/// Colour (a `#hex` or a gradient's id) and width of an outline.
pub(super) type Line<'a> = (&'a str, f32);
pub(super) const NO_LINE: Line<'_> = ("none", 0.0);

fn paint(c: &str) -> String {
    if c.starts_with('#') || c == "none" { c.to_string() } else { format!("url(#{c})") }
}

fn round(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    let (a, b) = (x + w, y + h);
    format!("M{} {y}H{}Q{a} {y} {a} {}V{}Q{a} {b} {} {b}H{}Q{x} {b} {x} {}V{}Q{x} {y} {} {y}Z", x + r, a - r, y + r, b - r, a - r, x + r, b - r, y + r, x + r)
}

#[derive(Default)]
pub(super) struct Svg(pub(super) String);

impl Svg {
    fn style(&mut self, fill: &str, (stroke, width): Line<'_>) {
        let _ = write!(self.0, r#" fill="{}""#, paint(fill));
        if stroke != "none" {
            let _ = write!(self.0, r#" stroke="{}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round""#, paint(stroke));
        }
        self.0.push_str("/>");
    }

    pub(super) fn path(&mut self, d: &str, fill: &str, stroke: Line<'_>) {
        let _ = write!(self.0, r#"<path fill-rule="evenodd" d="{d}""#);
        self.style(fill, stroke);
    }

    pub(super) fn rect(&mut self, [x, y, w, h]: Box4, r: f32, fill: &str, stroke: Line<'_>) {
        let _ = write!(self.0, r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}""#);
        self.style(fill, stroke);
    }

    fn oval(&mut self, [x, y, rx, ry]: Box4, fill: &str, stroke: Line<'_>) {
        let _ = write!(self.0, r#"<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}""#);
        self.style(fill, stroke);
    }

    pub(super) fn dot(&mut self, x: f32, y: f32, r: f32, fill: &str, stroke: Line<'_>) {
        self.oval([x, y, r, r], fill, stroke);
    }

    pub(super) fn line(&mut self, [x, y, a, b]: Box4, c: &str, w: f32) {
        self.path(&format!("M{x} {y}L{a} {b}"), "none", (c, w));
    }

    /// Draws `f` moved to `x`, `y` and scaled.
    pub(super) fn at(&mut self, x: f32, y: f32, (sx, sy): (f32, f32), opacity: f32, f: impl FnOnce(&mut Self)) {
        let _ = write!(self.0, r#"<g transform="translate({x} {y}) scale({sx} {sy})" opacity="{opacity}">"#);
        f(self);
        self.0.push_str("</g>");
    }

    pub(super) fn icon(&mut self, i: Icon, x: f32, y: f32, s: f32, c: &str) {
        self.at(x, y, (s, s), 1.0, |g| g.path(i.path(), c, (c, 0.13)));
    }

    fn shell(&mut self, [x, y, w, h]: Box4, r: f32, face: &str) {
        self.rect([x, y + 0.9, w, h], r, "#394656", ("#475363", 0.38));
        self.rect([x, y + 0.35, w, h], r, "steel", NO_LINE);
        self.rect([x, y, w, h], r, face, ("rim", 0.75));
        self.rect([x + 0.58, y + 0.54, w - 1.16, h - 1.16], (r - 0.5).max(0.0), "none", ("#f6fbff", 0.32));
    }

    /// A dark display let into the metal.
    fn glass(&mut self, [x, y, w, h]: Box4, r: f32, face: &str) {
        self.rect([x - 0.9, y - 0.88, w + 1.8, h + 2.0], r + 0.85, "lip", NO_LINE);
        self.rect([x - 0.36, y - 0.16, w + 0.72, h + 0.72], r + 0.3, "#050d17", ("#394756", 0.32));
        self.rect([x + 0.25, y + 0.3, w - 0.5, h - 0.55], r, face, ("#354961", 0.4));
        let (e, t) = (x + w - 1.0, y + 0.8);
        let shine = format!(
            "M{} {}Q{} {t} {} {t}H{}Q{e} {t} {e} {}Q{} {} {} {}Z",
            x + 1.1,
            y + r + 1.0,
            x + 1.1,
            x + r + 1.0,
            e - r,
            y + r,
            x + w * 0.25,
            y + h * 0.25,
            x + r * 0.57,
            y + h * 0.64
        );
        self.at(0.0, 0.0, (1.0, 1.0), 0.57, |g| g.path(&shine, "shimmer", NO_LINE));
        self.rect([x + r, y + 0.71, w - 2.0 * r, 0.46], 0.0, "fade", NO_LINE);
    }

    /// A round button in the deck.
    fn key(&mut self, x: f32, y: f32, size: f32, i: Option<Icon>, on: bool) {
        let r = size / 2.0;
        self.shell([x - r, y - r, size, size], r, "plane");
        let line = if on { (CYAN, 0.45) } else { ("#fcffff", 0.45) };
        self.rect([x - r + 0.7, y - r + 0.78, size - 1.4, size - 1.42], r - 0.68, if on { "puck" } else { "key" }, line);
        if on {
            self.at(0.0, 0.0, (1.0, 1.0), 0.48, |g| g.oval([x, y, size * 0.6, size * 0.7], "aura", NO_LINE));
        }
        if let Some(i) = i {
            self.icon(i, x, y, 0.92, if on { CYAN } else { INK });
        }
    }

    fn play_ring(&mut self) {
        self.shell([-13.0, -13.0, 26.0, 26.0], 13.0, "edge");
        self.dot(0.0, 0.17, 11.5, "#0d1825", NO_LINE);
        self.dot(0.0, 0.0, 10.7, "aura", NO_LINE);
        self.dot(0.0, 0.0, 10.05, "puck", ("cyanRim", 1.24));
        self.dot(0.0, 0.0, 8.87, "none", ("#4784a7", 0.38));
        self.at(0.0, 0.0, (1.0, 1.0), 0.55, |g| g.dot(0.0, 0.0, 9.0, "aura", NO_LINE));
    }

    /// The metal body with its slits and the dark parts let into it. `outline` continues from the top right corner.
    fn body(&mut self, outline: &str, slits: &[Box4]) {
        let mut d = format!("M1 17Q1 1 16 1H259Q274 1 274 17{outline}");
        const TOP: [Box4; 2] = [[39.0, 5.22, 61.0, 6.42], [175.0, 5.22, 61.0, 6.42]];
        for [x, y, w, h] in TOP.iter().chain(slits) {
            d.push_str(&round(*x, *y, *w, *h, w.min(*h) / 2.0));
        }
        self.at(0.0, 0.95, (1.0, 1.0), 1.0, |g| g.path(&d, "#475464", ("#313f4d", 0.4)));
        self.at(0.0, 0.47, (1.0, 1.0), 1.0, |g| g.path(&d, "steel", ("steel", 0.47)));
        self.path(&d, "orbital", ("rim", 0.75));
        for r in TOP {
            self.rect(r, 3.21, "none", ("lip", 0.68));
        }
    }

    fn pill(&mut self, r: Box4) {
        let [x, y, w, h] = r;
        self.rect(r, h / 2.0, "lip", NO_LINE);
        self.rect([x + 0.42, y + 0.41, w - 0.84, h - 0.95], h / 2.0 - 0.47, "deck", NO_LINE);
    }

    fn groove(&mut self, x: f32, w: f32, y: f32) {
        self.line([x, y + 0.52, x + w, y + 0.52], "#c4d5df", 3.28);
        self.line([x, y, x + w, y], "#3c5062", 2.8);
        self.line([x, y, x + w, y], "#0d1927", 1.73);
    }

    fn main(&mut self) {
        self.body(
            "V63C274 75 262 75 262 82C262 87 270 88 270 99C270 107 264 113 255 113H20C11 113 5 107 5 99C5 88 13 87 13 82C13 75 1 75 1 63Z",
            &[[24.0, 79.96, 227.0, 4.63]],
        );
        self.glass([8.0, 86.79, 259.0, 24.24], 12.12, "deck");
        for x in [133.0, 162.0, 238.0] {
            self.line([x, 94.0, x, 104.0], "#556576", 0.55);
        }
        self.glass([4.55, 16.6, 97.12, 50.9], 13.0, "lcd");
        self.glass([108.26, 16.6, 162.34, 37.5], 12.0, "lcd");
        self.line([21.0, 25.0, 21.0, 59.0], "#32526a", 0.47);
        for y in [29.0, 36.5, 43.5, 51.0, 58.5] {
            self.dot(14.0, y, 1.22, "#6986a0", ("#243646", 0.4));
        }
        self.icon(Icon::Volume, 104.84, 63.5, 0.62, INK);
        self.groove(114.0, 51.0, 63.5);
        self.groove(184.0, 24.0, 63.5);
        for x in [179.0, 213.0] {
            self.line([x, 61.94, x, 65.06], INK, 0.78);
        }
        let y = 74.88;
        self.line([17.64, y + 0.72, 262.29, y + 0.72], "#f2f7fa", 3.12);
        self.line([17.64, y, 262.29, y], "#374c60", 3.12);
        self.line([17.64, y, 262.29, y], "#101c28", 1.71);
        self.line([17.64, y, 262.29, y], "#2294cf", 0.74);
        let y = 98.48;
        for x in [26.0, 74.6, 96.5, 119.0] {
            self.key(x, y, 19.3, None, false);
        }
        self.at(50.5, y, (0.846, 0.846), 1.0, Self::play_ring);
        self.key(147.0, y, 19.9, None, false);
        for (i, x) in Icon::TRANSPORT.into_iter().zip(TRANSPORT_X) {
            let (s, c) = match i {
                Icon::Eject => (0.76, INK),
                Icon::Play => (0.97, "#c6f8ff"),
                _ => (0.9, INK),
            };
            self.icon(i, x, 98.4, s, c);
        }
        self.dot(253.18, y + 0.58, 10.8, "#47596e", NO_LINE);
        self.dot(253.18, y, 10.8, "steel", ("#f6fdff", 0.5));
        self.dot(253.18, y, 9.35, "puck", ("#192435", 0.45));
        self.icon(Icon::Bolt, 253.18, y, 0.99, CYAN);
        for (x, w) in [(187.5, 39.2), (224.0, 22.3)] {
            self.rect([x - w / 2.0 - 0.5, y - 7.1, w + 1.0, 15.1], 7.55, "lip", NO_LINE);
        }
    }

    /// Shuffle and repeat, around the origin.
    fn toggle(&mut self, i: Icon, w: f32, on: bool, down: bool) {
        let rim = if down {
            LIT
        } else if on {
            "cyanRim"
        } else {
            "rim"
        };
        self.rect([-w / 2.0, -6.78, w, 13.56], 6.78, if on { "puck" } else { "key" }, (rim, 0.8));
        if on {
            self.oval([0.0, 0.0, w / 2.0, 7.35], "aura", NO_LINE);
        }
        if down {
            self.at(0.0, 0.0, (1.0, 1.0), 0.4, |g| g.rect([-w / 2.0 + 0.53, -6.3, w - 1.06, 12.6], 6.3, "#061933", NO_LINE));
        }
        let (x, y) = (if i == Icon::Shuffle { -5.0 } else { 0.0 }, if down { 0.54 } else { 0.0 });
        self.icon(i, x, y, 0.87, if on || down { LIT } else { INK });
        if i == Icon::Shuffle {
            self.dot(8.0, 0.0, 1.85, "#0a1e2a", ("#627587", 0.4));
            self.dot(8.0, 0.0, 1.4, if on { "lamp" } else { "#5b7185" }, NO_LINE);
        }
    }

    fn eq(&mut self) {
        self.body(
            "V22C274 30 269 32 269 36C269 41 272.1 42 272.1 49V98.45C272.1 106 266.1 112 258.55 112H16.45C8.9 112 2.9 106 2.9 98.45V49\
             C2.9 42 6 41 6 36C6 32 1 30 1 22Z",
            &[[11.0, 35.25, 68.0, 4.25], [206.0, 35.25, 58.0, 4.25], [66.23, 47.2, 2.98, 55.5]],
        );
        self.pill([9.0, 16.54, 67.2, 16.19]);
        self.pill([211.2, 16.54, 54.6, 16.19]);
        self.glass([6.2, 42.0, 56.86, 66.3], 10.35, "screen");
        self.glass([72.3, 42.0, 196.6, 66.3], 10.35, "screen");
        self.glass([84.4, 16.38, 116.3, 20.55], 10.2, "lcd");
        for y in [48.0, 68.5, 89.0] {
            for x in [38.3, 58.1] {
                self.line([x - 1.2, y, x + 1.2, y], SUB, 0.6);
            }
        }
        for i in [-3.0, -2.0, -1.0, 1.0, 2.0, 3.0] {
            self.dot(48.2, 68.5 + i * 5.48, 0.58, "#60778d", NO_LINE);
        }
        // Grid of the response curve.
        for i in 0..=10u8 {
            let x = 92.0 + 10.13 * f32::from(i);
            self.line([x, 20.22, x, 32.8], "#304357", 0.33);
        }
        for y in [22.25, 30.75] {
            self.line([90.88, y, 194.12, y], "#243b51", 0.4);
        }
        self.line([87.55, 26.5, 197.45, 26.5], "#6a94bd", 0.66);
    }

    /// Top edge of a window that can be resized; `gaps` are parts of its slits: from, to, rounded start, rounded end.
    fn top(&mut self, w: f32, corner: Option<bool>, gaps: &[(f32, f32, bool, bool)]) {
        let outer = match corner {
            None => format!("M0 1H{w}V20H0Z"),
            Some(true) => "M0 1H11Q24 1 24 14V20H0Z".to_string(),
            Some(false) => "M1 20V14Q1 1 14 1H25V20Z".to_string(),
        };
        let (mut slits, mut edges) = (outer, String::new());
        for &(x0, x1, start, end) in gaps {
            let (a, b) = (x0 + if start { 3.0 } else { 0.0 }, x1 - if end { 3.0 } else { 0.0 });
            let cap = |on: bool, curve: &'static str, open: &'static str| if on { curve } else { open };
            let _ = write!(slits, "M{a} 5.55H{b}{}H{a}{}Z", cap(end, "c4 0 4 5.9 0 5.9", "v5.9"), cap(start, "c-4 0 -4 -5.9 0 -5.9", "v-5.9"));
            let _ = write!(edges, "M{a} 5.55H{b}{}H{a}{}", cap(end, "c4 0 4 5.9 0 5.9", "m0 5.9"), cap(start, "c-4 0 -4 -5.9 0 -5.9", ""));
        }
        self.path(&slits, "plate", NO_LINE);
        self.path(&edges, "none", ("slotTop", 0.64));
        let Some(right) = corner else {
            self.rect([0.0, 1.0, w, 1.0], 0.0, "#8092a4", NO_LINE);
            self.rect([0.0, 1.995, w, 0.65], 0.0, "#f3f8ff", NO_LINE);
            self.rect([0.0, 16.5, w, 0.5], 0.0, "#647589", NO_LINE);
            self.rect([0.0, 17.0, w, 3.0], 0.0, "#0a121d", NO_LINE);
            return;
        };
        self.mirror(w, right, |g| {
            let e = if right { 8.0 } else { 11.0 };
            g.path("M1.5 20V14Q1.5 1.5 14 1.5H25", "none", ("#8092a4", 1.0));
            g.path("M2.32 20V14Q2.32 2.32 14 2.32H25", "none", ("#f3f8ff", 0.65));
            g.path(&format!("M{0} 20V19.45Q{0} 16.5 {1} 16.5H25V20Z", e - 2.5, e + 2.5), "#647589", NO_LINE);
            g.path(&format!("M{0} 20V19.45Q{0} 17 {1} 17H25V20Z", e - 2.0, e + 2.5), "#0a121d", NO_LINE);
        });
    }

    fn mirror(&mut self, w: f32, flip: bool, f: impl FnOnce(&mut Self)) {
        if flip { self.at(w, 0.0, (-1.0, 1.0), 1.0, f) } else { f(self) }
    }

    /// Bottom edge of the playlist; `right` is `None` for the piece repeated between the two ends.
    fn foot(&mut self, right: Option<bool>) {
        let (w, join, cut, deck) = match right {
            Some(false) => {
                let join = "M1 0Q1 3 5 6Q7.8 8 5 12C-3 23 2 37 16 37H125V0Z";
                (125.0, join, "M125 4H26C23.6 4 23.6 7 26 7H125", "M125 9.1H16C-1 9.1 -1 35.2 16 35.2H125Z")
            }
            Some(true) => {
                let join = "M149 0Q149 3 145 6Q142.2 8 145 12C153 23 148 37 134 37H0V0Z";
                (150.0, join, "M0 4H119C121.4 4 121.4 7 119 7H0", "M0 9.1H134C151 9.1 151 35.2 134 35.2H0Z")
            }
            None => (25.0, "M0 0H25V37H0Z", "M0 4H25V7H0", "M0 9.1H25V35.2H0Z"),
        };
        self.path(&format!("{join}{cut}Z"), "media", NO_LINE);
        self.path(if right.is_some() { cut } else { "M0 4H25M0 7H25" }, "none", ("slotTop", 0.55));
        self.path(deck, "deck", NO_LINE);
        let Some(right) = right else {
            self.rect([0.0, 0.0, w, 2.0], 0.0, "#0a121d", NO_LINE);
            self.rect([0.0, 2.0, w, 0.57], 0.0, "#f3f9ff", NO_LINE);
            return;
        };
        self.mirror(w, right, |g| {
            g.path("M1 0H2L2.52 2L1.57 2Z", "#8092a4", NO_LINE);
            g.path("M2 0H2.65L3.2 2H2.52Z", "#f3f8ff", NO_LINE);
            let x = if right { 6.0 } else { 9.0 };
            g.path(&format!("M{0} 0Q{0} 2.57 14 2.57H{w}V0Z", x - 0.5), "#f3f9ff", NO_LINE);
            g.path(&format!("M{x} 0Q{x} 2 14 2H{w}V0Z"), "#0a121d", NO_LINE);
        });
        if !right {
            for (i, x) in Icon::MENUS.into_iter().zip([25.0, 54.0, 83.0, 112.0]) {
                self.key(x, FOOT_Y, 16.46, Some(i), false);
            }
            return;
        }
        self.glass([1.18, 10.55, 100.92, 23.0], 8.35, "lcd");
        for (i, x) in Icon::TRANSPORT.into_iter().zip(MINI_X) {
            self.icon(i, x, MINI_Y, 0.48, TEXT);
        }
        self.key(117.0, FOOT_Y, 16.46, Some(Icon::Folder), false);
        self.rect([134.5, 1.44, 9.0, 12.75], 4.5, "#152335", ("#768a9f", 0.48));
        self.path("M136.6 6.2h4.8l-2.4 -2.4ZM136.6 9.47h4.8l-2.4 2.4Z", TEXT, NO_LINE);
        for x in [129.0, 132.15, 135.3] {
            self.line([x, 30.8, x + 5.0, 25.8], SUB, 1.07);
        }
    }

    fn mark(&mut self, i: TitleIcon, c: &str) {
        match i {
            TitleIcon::Menu => [-1.85, 0.0, 1.85].into_iter().for_each(|y| self.line([-2.3, y, 2.3, y], c, 0.94)),
            TitleIcon::Minimize => self.line([-1.42, 0.65, 1.42, 0.65], c, 0.89),
            TitleIcon::Shade => self.rect([-1.47, -0.98, 2.94, 1.96], 0.41, "none", (c, 0.7)),
            TitleIcon::Close => [-1.26, 1.26].into_iter().for_each(|d| self.line([-1.26, d, 1.26, -d], c, 0.85)),
        }
    }
}

/// Centres of the transport buttons across the main window, and of the small ones in the playlist's last foot piece.
pub const TRANSPORT_X: [f32; 6] = [26.0, 50.3, 74.6, 96.5, 119.0, 147.0];
/// Middle of the playlist's round buttons and of its small transport, from the top of the foot.
pub const FOOT_Y: f32 = 22.0;
pub const MINI_Y: f32 = 27.5;
pub const MINI_X: [f32; 6] = [8.5, 17.5, 27.5, 37.5, 46.5, 55.5];

impl Sprite {
    /// Every picture the windows of `skin` use.
    pub fn all(skin: Skin) -> Vec<Self> {
        if skin == Skin::Cobalt {
            return Piece::all().into_iter().map(Self::Cobalt).collect();
        }
        const BOTH: [bool; 2] = [false, true];
        let mut out = vec![Self::Main, Self::Lamp, Self::Logo, Self::Eq, Self::EqTrack, Self::Corner];
        out.extend([Self::TopLeft, Self::TopTitle, Self::TopTile, Self::TopRight, Self::FootLeft, Self::FootTile, Self::FootRight]);
        out.extend(Icon::TRANSPORT.map(Self::Pressed));
        out.extend([Icon::Play, Icon::Pause, Icon::Stop].map(Self::Status));
        out.extend(Icon::MENUS.map(Self::MenuDown));
        for c in [INK, SLEEPY, PRESS, LIT] {
            out.extend([TitleIcon::Menu, TitleIcon::Minimize, TitleIcon::Shade, TitleIcon::Close].map(|i| Self::Mark(i, c)));
            out.extend(Icon::TRANSPORT.map(|i| Self::Small(i, c)));
        }
        for a in BOTH {
            out.extend([Self::Cap(a), Self::Seek(a), Self::EqGrip(a)]);
            for b in BOTH {
                out.extend([Self::Shuffle(a, b), Self::Repeat(a, b), Self::Badge(a, b)]);
                out.extend([ON_W, AUTO_W, PRESETS_W].map(|w| Self::Toggle(w, a, b)));
            }
        }
        out
    }

    /// Width and height in skin pixels.
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Main | Self::Eq => (275.0, 116.0),
            Self::Pressed(_) | Self::Corner => (14.0, 14.0),
            Self::Status(_) | Self::Small(..) => (10.0, 10.0),
            Self::Lamp | Self::Mark(..) => (8.0, 8.0),
            Self::Shuffle(..) => (42.0, 16.0),
            Self::Repeat(..) => (24.0, 16.0),
            Self::Badge(..) => (22.0, 12.0),
            Self::Cap(_) => (14.0, 11.0),
            Self::Seek(_) => (29.0, 10.0),
            Self::Logo => (8.0, 10.0),
            Self::EqTrack => (16.0, 63.0),
            Self::EqGrip(_) => (11.0, 11.0),
            Self::Toggle(w, ..) => (w as f32, 12.0),
            Self::TopLeft | Self::TopTile | Self::TopRight => (25.0, 20.0),
            Self::TopTitle => (100.0, 20.0),
            Self::FootLeft => (125.0, 38.0),
            Self::FootTile => (25.0, 38.0),
            Self::FootRight => (150.0, 38.0),
            Self::MenuDown(_) => (20.0, 20.0),
            Self::Cobalt(p) => p.size(),
        }
    }

    fn draw(self, g: &mut Svg) {
        let (w, h) = self.size();
        let centre = |g: &mut Svg, f: &dyn Fn(&mut Svg)| g.at(w / 2.0, h / 2.0, (1.0, 1.0), 1.0, f);
        match self {
            Self::Main => g.main(),
            Self::Pressed(i) => centre(g, &|g| {
                let play = i == Icon::Play;
                g.dot(0.0, 0.0, 6.36, if play { "electric" } else { "puck" }, (LIT, 0.45));
                g.icon(i, 0.0, 0.0, 0.75, if play { INK } else { LIT });
            }),
            Self::Status(i) => centre(g, &|g| g.icon(i, 0.0, 0.0, 0.75, LIT)),
            Self::Small(i, c) => centre(g, &|g| g.icon(i, 0.0, 0.0, if c == LIT { 0.48 } else { 0.53 }, c)),
            Self::Mark(i, c) => centre(g, &|g| g.mark(i, c)),
            Self::Lamp => centre(g, &|g| {
                g.dot(0.0, 0.0, 3.23, "aura", NO_LINE);
                g.dot(0.0, 0.0, 1.75, "lamp", NO_LINE);
            }),
            Self::Shuffle(on, down) => centre(g, &|g| g.toggle(Icon::Shuffle, 39.0, on, down)),
            Self::Repeat(on, down) => centre(g, &|g| g.toggle(Icon::Repeat, 22.0, on, down)),
            Self::Badge(on, down) => {
                let y = if down { 0.67 } else { 0.22 };
                g.rect([0.1, y, 21.75, 11.08], 5.54, "lip", NO_LINE);
                g.rect([0.55, y + 0.5, 20.85, 10.08], 5.1, if on { "#11689c" } else { "#7d8999" }, NO_LINE);
                let (face, rim) = if on { ("electric", "#e4ffff") } else { ("key", WHITE) };
                g.rect([1.05, y + 1.0, 19.85, 9.03], 4.5, face, (rim, 0.34));
                if down {
                    g.at(0.0, 0.0, (1.0, 1.0), 0.27, |g| g.rect([0.6, 1.0, 20.8, 9.92], 4.9, "#062747", NO_LINE));
                }
            }
            Self::Toggle(_, on, down) => {
                g.rect([0.1, 0.34, w - 0.2, 11.45], 5.72, "lip", NO_LINE);
                let face = if down {
                    "steel"
                } else if on {
                    "electric"
                } else {
                    "key"
                };
                let y = if down { 1.24 } else { 0.8 };
                g.rect([0.61, y, w - 1.22, 10.22], 5.11, face, (if on { "cyanRim" } else { "rim" }, 0.51));
            }
            Self::Cap(down) => {
                g.rect([1.3, 2.38, 11.4, 6.76], 3.38, "#253645", NO_LINE);
                g.rect([1.82, 2.79, 10.36, 5.57], 2.78, if down { "electric" } else { "metalbar" }, ("#e0f4ff", 0.33));
                for x in [5.38, 7.0, 8.62] {
                    g.line([x, 4.2, x, 6.8], if down { INK } else { "#516273" }, 0.62);
                }
            }
            Self::Seek(down) => {
                g.rect([4.0, 0.29, 21.0, 5.7], 2.82, if down { "electric" } else { "metalbar" }, ("#364758", 0.51));
                g.rect([4.58, 0.87, 19.84, 4.49], 2.25, "none", (WHITE, 0.45));
                for i in [-2.0, -1.0, 0.0, 1.0, 2.0] {
                    g.line([14.5 + i * 1.57, 1.86, 14.5 + i * 1.57, 4.38], "#394e63", 0.55);
                }
            }
            Self::Logo => centre(g, &|g| {
                for (x, h) in [(-3.0, 3.0), (-1.0, 6.0), (1.0, 8.0), (3.0, 4.0)] {
                    g.line([x * 0.77, -h * 0.385, x * 0.77, h * 0.385], "#036fa2", 0.86);
                }
            }),
            Self::Eq => g.eq(),
            Self::EqTrack => {
                for j in [-4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0f32] {
                    let (y, zero) = (30.5 + j * 5.55, j == 0.0);
                    g.line([1.0, y, if zero { 3.4 } else { 2.0 }, y], if zero { TEXT } else { "#617e96" }, if zero { 0.78 } else { 0.55 });
                }
                g.rect([5.25, 6.85, 4.5, 51.1], 2.25, "#0c141e", ("#475b70", 0.4));
                g.line([6.08, 8.8, 6.08, 56.1], "#05090d", 0.83);
            }
            Self::EqGrip(down) => {
                g.rect([0.24, 0.86, 10.52, 9.72], 1.12, "#131e2a", ("#526578", 0.43));
                let (face, rim) = if down { ("electric", "cyanRim") } else { ("metalbar", "rim") };
                g.rect([0.58, 1.16, 9.84, 8.46], 1.12, face, (rim, 0.54));
                for y in [3.16, 7.55] {
                    g.line([2.2, y + 0.32, 8.8, y + 0.32], WHITE, 0.45);
                    g.line([2.2, y, 8.8, y], "#718399", 0.46);
                }
                g.line([0.88, 5.5, 10.12, 5.5], "#243443", 1.36);
                g.line([1.8, 5.5, 9.2, 5.5], CYAN, 0.71);
            }
            Self::TopLeft => g.top(w, Some(false), &[(17.0, 25.0, true, false)]),
            Self::TopTitle => g.top(w, None, &[(0.0, 16.0, false, true), (84.0, 100.0, true, false)]),
            Self::TopTile => g.top(w, None, &[(0.0, 25.0, false, false)]),
            Self::TopRight => g.top(w, Some(true), &[(0.0, 3.0, false, true)]),
            Self::FootLeft => g.foot(Some(false)),
            Self::FootTile => g.foot(None),
            Self::FootRight => g.foot(Some(true)),
            Self::MenuDown(i) => g.key(w / 2.0, h / 2.0, 16.46, Some(i), true),
            Self::Corner => {
                for x in [1.5, 4.65, 7.8] {
                    g.line([x, 11.4, x + 5.0, 6.4], WHITE, 1.24);
                    g.line([x - 0.2, 11.0, x + 4.8, 6.0], "#4d647c", 0.77);
                }
            }
            Self::Cobalt(p) => p.draw(g),
        }
    }

    /// The picture as an SVG document of `scale` pixels per skin pixel.
    pub fn svg(self, scale: f32) -> String {
        let ((w, h), mut g) = (self.size(), Svg::default());
        self.draw(&mut g);
        let gradients: &[Gradient] = if matches!(self, Self::Cobalt(_)) { &super::cobalt_art::GRADIENTS } else { &GRADIENTS };
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {w} {h}"><defs>{}</defs>{}</svg>"#,
            w * scale,
            h * scale,
            defs(gradients),
            g.0
        )
    }
}
