//! The main window: LCD, transport, sliders and toggles, and its shaded strip.

use super::art::{Art, EDGE, GLYPH, GREEN, GREEN_DIM, LABEL, LIGHT, Rect, SHADE, TitleIcon, clock, heat, inside, text_w};

pub const W: i32 = 275;
pub const H: i32 = 116;
pub const SHADE_H: i32 = 14;
pub const BARS: usize = 19;
/// Rows of the spectrum display.
pub const LEVELS: u8 = 16;
/// The song title's window in the display, and how many characters fit it.
pub const MARQUEE: Rect = [111, 24, 154, 12];
pub const MARQUEE_CHARS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Title,
    Menu,
    Minimize,
    Shade,
    Close,
    Options,
    OnTop,
    Info,
    Double,
    Visualizer,
    Time,
    Volume,
    Seek,
    Equalizer,
    Playlist,
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    Shuffle,
    Repeat,
    Library,
}

const TITLE_KEYS: [(Hit, Rect, TitleIcon); 4] = [
    (Hit::Menu, [6, 3, 9, 9], TitleIcon::Menu),
    (Hit::Minimize, [244, 3, 9, 9], TitleIcon::Minimize),
    (Hit::Shade, [254, 3, 9, 9], TitleIcon::Shade),
    (Hit::Close, [264, 3, 9, 9], TitleIcon::Close),
];
const CLUTTER: [(Hit, Rect, &str); 5] = [
    (Hit::Options, [10, 24, 8, 8], "O"),
    (Hit::OnTop, [10, 32, 8, 8], "A"),
    (Hit::Info, [10, 40, 8, 8], "I"),
    (Hit::Double, [10, 48, 8, 8], "D"),
    (Hit::Visualizer, [10, 56, 8, 8], "V"),
];
pub const TRANSPORT: [(Hit, Rect); 6] = [
    (Hit::Prev, [16, 88, 23, 18]),
    (Hit::Play, [39, 88, 23, 18]),
    (Hit::Pause, [62, 88, 23, 18]),
    (Hit::Stop, [85, 88, 23, 18]),
    (Hit::Next, [108, 88, 23, 18]),
    (Hit::Eject, [136, 89, 23, 16]),
];
pub const SHADE_TRANSPORT: [(Hit, Rect); 6] = [
    (Hit::Prev, [167, 2, 9, 10]),
    (Hit::Play, [176, 2, 9, 10]),
    (Hit::Pause, [186, 2, 9, 10]),
    (Hit::Stop, [196, 2, 9, 10]),
    (Hit::Next, [205, 2, 9, 10]),
    (Hit::Eject, [215, 2, 9, 10]),
];
const TIME: Rect = [36, 26, 63, 13];
pub const VIS: Rect = [24, 43, 76, 16];
const VOLUME: Rect = [107, 57, 68, 13];
const BALANCE: Rect = [177, 57, 38, 13];
pub const SEEK: Rect = [16, 72, 248, 10];
pub const SHADE_SEEK: Rect = [226, 4, 17, 7];
pub const SEEK_THUMB: i32 = 29;
pub const EQ: Rect = [219, 58, 23, 12];
pub const PL: Rect = [242, 58, 23, 12];
const SHUFFLE: Rect = [165, 90, 47, 14];
const REPEAT: Rect = [212, 90, 28, 14];
const BOLT: Rect = [251, 90, 15, 15];
/// A gold bolt (lit `y`, shaded `o`) outlined in black (`k`) over a grey plate (`p`, edge `q`).
const BOLT_ART: [&str; 15] = [
    ".......q....kkk",
    "......ppp..kyo.",
    ".....pppqkyyok.",
    "....pppkyyyok..",
    "...pppkyyyok...",
    "..pppkyyyookkk.",
    ".ppqkyyyoooook.",
    "qpkkyyyooookkpq",
    ".kyyyyooookqpp.",
    ".kkkyooookppp..",
    "...kooookppp...",
    "..kooookppp....",
    ".koookqppp.....",
    ".ook..ppp......",
    "kkk....q.......",
];
const PREV_ART: [&str; 9] = ["###......#", "###.....##", "###....###", "###...####", "###..#####", "###...####", "###....###", "###.....##", "###......#"];
const PLAY_ART: [&str; 9] = ["##", "####", "######", "########", "##########", "########", "######", "####", "##"];
const PAUSE_ART: [&str; 9] = ["####...####"; 9];
const STOP_ART: [&str; 9] = ["##########"; 9];
const NEXT_ART: [&str; 9] = ["#......###", "##.....###", "###....###", "####...###", "#####..###", "####...###", "###....###", "##.....###", "#......###"];
const EJECT_ART: [&str; 9] = [".....#", "....###", "...#####", "..#######", ".#########", "", "###########", "###########", "###########"];
/// Its own lettering: the pixel font's cells are too wide for this button.
const SHUFFLE_ART: [&str; 5] = [
    ".###.#..#.#..#.###.###.#...###",
    "#....#..#.#..#.#...#...#...#..",
    ".##..####.#..#.##..##..#...##.",
    "...#.#..#.#..#.#...#...#...#..",
    "###..#..#..##..#...#...###.###",
];
const LOOP_ART: [&str; 7] = ["..#######.", ".#.......#", "...#.....#", "..##.....#", ".########.", "..##......", "...#......"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transport {
    #[default]
    Stopped,
    Paused,
    Playing,
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub shade: bool,
    pub focused: bool,
    pub transport: Transport,
    /// Seconds on the clock, and whether they count down to the end.
    pub secs: f64,
    pub countdown: bool,
    /// The scrolled title when the pixel font can write it.
    pub title: String,
    /// The pixel font can write the whole title, not only the part in `title`.
    pub pixel: bool,
    pub kbps: Option<u32>,
    pub khz: Option<u32>,
    pub bars: [u8; BARS],
    pub peaks: [u8; BARS],
    pub volume: u8,
    /// Position 0..1; `None` hides the thumb.
    pub seek: Option<f32>,
    pub on_top: bool,
    pub double: bool,
    pub visualizer: bool,
    pub equalizer: bool,
    pub playlist: bool,
    pub shuffle: bool,
    pub repeat: bool,
    /// Repeats the one track; a `1` stands by the arrow.
    pub repeat_one: bool,
    pub down: Option<Hit>,
}

pub fn hit(x: i32, y: i32, shade: bool) -> Option<Hit> {
    if let Some((h, ..)) = TITLE_KEYS.iter().find(|(_, r, _)| inside(*r, x, y)) {
        return Some(*h);
    }
    let pick = |keys: &[(Hit, Rect)]| keys.iter().find(|(_, r)| inside(*r, x, y)).map(|(h, _)| *h);
    if shade {
        return pick(&SHADE_TRANSPORT).or_else(|| pick(&[(Hit::Seek, SHADE_SEEK), (Hit::Time, [127, 3, 34, 8])])).or(Some(Hit::Title));
    }
    if y < SHADE_H {
        return Some(Hit::Title);
    }
    CLUTTER.iter().find(|(_, r, _)| inside(*r, x, y)).map(|(h, ..)| *h).or_else(|| pick(&TRANSPORT)).or_else(|| {
        pick(&[
            (Hit::Time, TIME),
            (Hit::Visualizer, VIS),
            (Hit::Volume, VOLUME),
            (Hit::Seek, SEEK),
            (Hit::Equalizer, EQ),
            (Hit::Playlist, PL),
            (Hit::Shuffle, SHUFFLE),
            (Hit::Repeat, REPEAT),
            (Hit::Library, BOLT),
        ])
    })
}

/// Seek position 0..1 for the pointer at `x`, with the thumb centred under it.
pub fn seek_at(x: i32, shade: bool) -> f32 {
    let (r, thumb) = if shade { (SHADE_SEEK, 3) } else { (SEEK, SEEK_THUMB) };
    ((x - r[0] - thumb / 2) as f32 / (r[2] - thumb) as f32).clamp(0.0, 1.0)
}

/// Volume percent for the pointer at `x`.
pub fn volume_at(x: i32) -> u8 {
    ((x - VOLUME[0] - 7) as f32 / (VOLUME[2] - 14) as f32 * 100.0).round().clamp(0.0, 100.0) as u8
}

/// `text` scrolled left by `shift` characters, looping after a separator; short text stands still.
/// `room`: letters that fit on the display.
pub fn marquee(text: &str, shift: usize, room: usize) -> String {
    let n = text.chars().count();
    if n <= room {
        return text.to_string();
    }
    let gap = "  ***  ";
    let total = n + gap.chars().count();
    text.chars().chain(gap.chars()).cycle().skip(shift % total).take(room + 12).collect()
}

/// Folds the 64 meter bins (0..=255) into a display's `N` bars of up to `levels`.
pub fn bars<const N: usize>(spectrum: &[u8], levels: u8) -> [u8; N] {
    std::array::from_fn(|i| {
        let (a, b) = (i * spectrum.len() / N, (i + 1) * spectrum.len() / N);
        let top = spectrum.get(a..b.max(a + 1)).and_then(|s| s.iter().max()).copied().unwrap_or(0);
        (u16::from(top) * u16::from(levels) / 255) as u8
    })
}

/// The two pairs of digits on the clock.
/// shortcut: there are only four, so an hour shows as h:mm like the original; a fifth digit if long mixes matter.
pub fn digits(secs: f64) -> (u32, u32) {
    let s = secs.max(0.0) as u32;
    if s >= 6000 { (s / 3600, s / 60 % 60) } else { (s / 60, s % 60) }
}

fn transport_icon(a: &mut Art, h: Hit, x: i32, y: i32, c: u32) {
    let tri = |a: &mut Art, x: i32, right: bool| {
        for i in 0..4 {
            let w = if i < 3 { i * 2 + 1 } else { 7 };
            let (y0, len) = (y + 3 - i.min(3), w);
            a.fill(if right { x + 3 - i } else { x + i }, y0, 1, len, c);
        }
    };
    match h {
        Hit::Prev => {
            a.fill(x, y, 1, 7, c);
            tri(a, x + 2, false);
        }
        Hit::Next => {
            tri(a, x, true);
            a.fill(x + 5, y, 1, 7, c);
        }
        Hit::Play => tri(a, x + 1, true),
        Hit::Pause => {
            a.fill(x, y, 2, 7, c);
            a.fill(x + 4, y, 2, 7, c);
        }
        Hit::Stop => a.fill(x, y, 6, 7, c),
        _ => {
            for i in 0..4 {
                a.fill(x + 3 - i, y + i, i * 2 + 1, 1, c);
            }
            a.fill(x, y + 5, 7, 2, c);
        }
    }
}

pub fn draw(v: &View) -> Art {
    let mut a = Art::default();
    if v.shade {
        draw_shade(&mut a, v);
        return a;
    }
    a.body(W, H);
    a.panel(W, H);
    a.title(W, "ORBIS", 33, !v.focused);
    for (h, r, icon) in TITLE_KEYS {
        a.title_key(r, icon, v.down == Some(h));
    }
    // Display.
    a.well([9, 21, 93, 44]);
    for (h, [x, y, ..], s) in CLUTTER {
        let on = v.down == Some(h) || (h == Hit::OnTop && v.on_top) || (h == Hit::Double && v.double) || (h == Hit::Visualizer && v.visualizer);
        a.text(x + 2, y + 1, s, if on { GREEN } else { 0x5c_5c7a });
    }
    a.fill(20, 21, 1, 44, 0x23_2338);
    match v.transport {
        Transport::Playing => {
            a.fill(24, 29, 2, 2, GREEN);
            a.fill(24, 33, 2, 2, GREEN_DIM);
            for i in 0..5 {
                a.fill(28 + i, 28 + i, 1, 9 - i * 2, GREEN);
            }
        }
        Transport::Paused => {
            a.fill(26, 28, 3, 9, GREEN);
            a.fill(31, 28, 3, 9, GREEN);
        }
        Transport::Stopped => a.fill(26, 29, 7, 7, GREEN),
    }
    if v.transport != Transport::Stopped {
        let (hi, lo) = digits(v.secs);
        if v.countdown {
            a.fill(39, 32, 5, 1, GREEN);
        }
        for (x, n) in [(48, hi / 10), (60, hi), (78, lo / 10), (90, lo)] {
            a.digit(x, 26, n, GREEN, Some(0x00_2200));
        }
        a.fill(72, 29, 2, 2, GREEN);
        a.fill(72, 35, 2, 2, GREEN);
    }
    let [vx, vy, vw, vh] = VIS;
    for i in 0..vw / 4 + 1 {
        a.fill(vx + i * 4 + 1, vy + vh, 1, 1, 0x2a_2a44);
    }
    for (i, (&bar, &peak)) in v.bars.iter().zip(&v.peaks).enumerate() {
        let x = vx + i as i32 * 4;
        for row in 0..i32::from(bar.min(LEVELS)) {
            a.fill(x, vy + vh - 1 - row, 3, 1, heat(row as f32 / 15.0));
        }
        if peak > 0 {
            a.fill(x, vy + vh - i32::from(peak.min(LEVELS)), 3, 1, 0x96_96a8);
        }
    }
    // Song title and format.
    a.well(MARQUEE);
    clipped_text(&mut a, MARQUEE[0] + 2, MARQUEE[1] + 4, MARQUEE[2] - 4, &v.title);
    a.well([111, 42, 22, 9]);
    a.well([156, 42, 16, 9]);
    let right = |a: &mut Art, x1: i32, n: Option<u32>| {
        if let Some(s) = n.map(|n| n.to_string()) {
            a.text(x1 - text_w(&s), 44, &s, GREEN);
        }
    };
    right(&mut a, 133, v.kbps);
    right(&mut a, 171, v.khz);
    a.text(135, 44, "KBPS", LABEL);
    a.text(175, 44, "KHZ", LABEL);
    a.text(212, 44, "MONO", 0x5c_5c7a);
    a.text(236, 44, "STEREO", if v.transport == Transport::Stopped { 0x5c_5c7a } else { GREEN });
    // Sliders.
    let vol = i32::from(v.volume.min(100));
    a.slider(VOLUME, heat(vol as f32 / 100.0), vol * (VOLUME[2] - 14) / 100, v.down == Some(Hit::Volume));
    a.slider(BALANCE, heat(0.0), (BALANCE[2] - 14) / 2, false);
    a.label_key(EQ, "EQ", Some(v.equalizer), v.down == Some(Hit::Equalizer));
    a.label_key(PL, "PL", Some(v.playlist), v.down == Some(Hit::Playlist));
    let [sx, sy, sw, sh] = SEEK;
    a.fill(sx, sy, sw, sh, 0x2c_2c44);
    a.frame([sx, sy, sw, sh], SHADE, LIGHT);
    a.fill(sx + 1, sy + 1, sw - 2, 1, SHADE);
    if let Some(at) = v.seek {
        let x = sx + (at.clamp(0.0, 1.0) * (sw - SEEK_THUMB) as f32).round() as i32;
        let (lit, dark) = if v.down == Some(Hit::Seek) { (0xa0_8038, 0xf0_d890) } else { (0xe8_d0a0, 0x8c_7034) };
        // A gold bar with a groove cut into its face.
        a.fill(x, sy, SEEK_THUMB, sh, EDGE);
        a.fill(x, sy, SEEK_THUMB - 1, sh - 1, 0xc8_ac68);
        a.frame([x, sy, SEEK_THUMB - 1, sh - 1], lit, dark);
        a.frame([x + 1, sy + 1, SEEK_THUMB - 3, sh - 3], 0x78_5c24, lit);
        a.fill(x + 3, sy + 3, SEEK_THUMB - 7, 1, 0xff_ffff);
        a.fill(x + 3, sy + 4, SEEK_THUMB - 7, 1, 0x78_5c24);
        a.fill(x + 3, sy + 5, SEEK_THUMB - 7, 1, 0xf4_e4b8);
    }
    // Transport row.
    for ((h, r), art) in TRANSPORT.into_iter().zip([PREV_ART, PLAY_ART, PAUSE_ART, STOP_ART, NEXT_ART, EJECT_ART]) {
        let down = v.down == Some(h);
        a.key(r, down);
        let d = i32::from(down);
        a.engrave(r[0] + if matches!(h, Hit::Pause | Hit::Eject) { 5 } else { 6 } + d, r[1] + (r[3] - 10) / 2 + d, &art, down);
    }
    for (h, r, on, art) in [(Hit::Shuffle, SHUFFLE, v.shuffle, &SHUFFLE_ART[..]), (Hit::Repeat, REPEAT, v.repeat, &LOOP_ART[..])] {
        let down = v.down == Some(h);
        let (d, ink) = (i32::from(down), if down { EDGE } else { GLYPH });
        a.key(r, down);
        a.lamp(r, on, down);
        a.pixels(r[0] + if h == Hit::Repeat { 10 } else { 11 } + d, r[1] + (r[3] - art.len() as i32) / 2 + d, art, |c| (c == b'#').then_some(ink));
        if h == Hit::Repeat && v.repeat_one {
            a.text(r[0] + 20 + d, r[1] + 4 + d, "1", ink);
        }
    }
    let (lit, dark) = if v.down == Some(Hit::Library) { (0xff_d870, 0xf0_9830) } else { (0xe0_a83c, 0xb4_6a1c) };
    a.pixels(BOLT[0], BOLT[1], &BOLT_ART, |c| match c {
        b'y' => Some(lit),
        b'o' => Some(dark),
        b'k' => Some(0x24_1c1c),
        b'p' => Some(0xb2_b2ba),
        b'q' => Some(0x70_707e),
        _ => None,
    });
    a
}

/// Pixel text cut at `w`.
fn clipped_text(a: &mut Art, x: i32, y: i32, w: i32, text: &str) {
    let fits: String = text.chars().take((w / 5) as usize).collect();
    a.text(x, y, &fits, GREEN);
}

fn draw_shade(a: &mut Art, v: &View) {
    a.body(W, SHADE_H);
    a.text(20, 5, "ORBIS", if v.focused { LABEL } else { 0x8a_8a9c });
    a.fill(48, 4, 26, 1, 0xc9_ab5e);
    a.fill(48, 8, 26, 1, 0xc9_ab5e);
    a.fill(78, 3, 40, 8, 0);
    for (i, &bar) in v.bars.iter().enumerate() {
        let h = i32::from(bar.min(LEVELS)) * 6 / i32::from(LEVELS);
        a.fill(79 + i as i32 * 2, 10 - h, 1, h, heat(f32::from(bar) / 16.0));
    }
    a.fill(126, 3, 36, 8, 0);
    if v.transport != Transport::Stopped {
        let s = format!("{}{}", if v.countdown { "-" } else { "" }, clock(v.secs));
        a.text(161 - text_w(&s), 5, &s, GREEN);
    }
    for (h, r) in SHADE_TRANSPORT {
        transport_icon(a, h, r[0] + 1, r[1] + 2, if v.down == Some(h) { 0xff_ffff } else { 0xb0_b8c8 });
    }
    let [x, y, w, h] = SHADE_SEEK;
    a.fill(x, y, w, h, 0);
    if let Some(at) = v.seek {
        a.fill(x + (at.clamp(0.0, 1.0) * (w - 3) as f32) as i32, y, 3, h, 0xe8_d490);
    }
    for (h, r, icon) in TITLE_KEYS {
        a.title_key(r, icon, v.down == Some(h));
    }
}
