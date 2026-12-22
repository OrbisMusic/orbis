//! Boombox Amp and Pocket Amp: small players whose window has the outline of its picture (`assets/boombox`). The picture holds
//! what stands still; the display, knobs, grips and speaker cones are drawn over it. Places are in picture units.

use super::actions::{knob_turn, pointer_deg};
use super::{Look, head};
use crate::amp::art::{self, Art};
use crate::amp::host::{MARQUEE_STEP, song_name};
use crate::amp::{main_win, paint};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Bounds, Context, Div, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, PathBuilder, Pixels, Point,
    ScrollWheelEvent, StatefulInteractiveElement, Styled, Window, canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size,
};
use orbis_types::DspConfig;
use std::time::Instant;

/// Screen points per picture unit.
const SCALE: f32 = 1.5;
const INK: u32 = 0x3a_3a3a;
const UNLIT: u32 = 0xb2_b2b2;
/// Lettering on the case.
const PRINT: u32 = 0x59_5959;
const BARS: usize = 21;
const LEVELS: u8 = 8;
/// The most a tone control boosts or cuts.
const TONE_DB: f64 = 12.0;

/// x, y, width, height.
pub(super) type Area = [f32; 4];
pub(super) type Spot = (f32, f32);

const VOLUME_KNOB: Spot = (154.0, 171.0);
const TREBLE_KNOB: Spot = (193.5, 165.0);
const BASS_KNOB: Spot = (223.8, 165.0);
const SEEK_BAR: Area = [196.0, 189.0, 91.0, 9.0];
const WEDGE: Area = [45.0, 99.0, 28.0, 18.0];
const SEEK_DIAL: Spot = (116.3, 142.3);
const BASS_BAR: Area = [45.0, 166.5, 44.0, 9.0];
const TREBLE_BAR: Area = [93.0, 166.5, 44.0, 9.0];
const SPEAKERS: [Spot; 2] = [(75.0, 128.5), (368.0, 128.5)];
/// Room at each end of a groove, so that the grip stays inside.
const GRIP: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Bass,
    Treble,
}

impl Tone {
    fn covers(self, hz: f64) -> bool {
        if self == Self::Bass { hz <= 160.0 } else { hz >= 3500.0 }
    }

    /// The mean gain of its bands.
    fn db(self, cfg: &DspConfig) -> f64 {
        let (sum, n) = cfg.bands.iter().filter(|b| self.covers(b.freq_hz)).fold((0.0, 0), |(s, n), b| (s + if b.enabled { b.gain_db } else { 0.0 }, n + 1));
        sum / f64::from(n.max(1))
    }

    /// Moves its bands together, so that a curve set band by band keeps its shape.
    /// shortcut: turns nothing when an imported equalizer has no band in its range; add a shelf then if that is missed.
    fn set(self, cfg: &mut DspConfig, db: f64) {
        let by = db - self.db(cfg);
        for b in cfg.bands.iter_mut().filter(|b| self.covers(b.freq_hz)) {
            let now = if b.enabled { b.gain_db } else { 0.0 };
            (b.gain_db, b.enabled) = ((now + by).clamp(-TONE_DB, TONE_DB), true);
        }
    }

    fn percent(self, cfg: &DspConfig) -> f32 {
        ((self.db(cfg) / TONE_DB + 1.0) * 50.0) as f32
    }
}

/// What the pointer holds, besides the volume knob and the seek bar, which work as in Steel Amp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab(pub(super) Held);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Held {
    /// The case: the window moves.
    Case,
    /// Last pointer angle and the turn so far, 0..=100.
    Knob(Tone, f32, f32),
    Bar(Tone),
    Wedge,
    /// Fraction of the track pointed at last.
    Dial(f32),
    Head(head::Part),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Play,
    Stop,
    Eject,
    Next,
    Prev,
    Layout,
    Settings,
    Eq,
    Time,
    Unshade,
    Minimize,
    Close,
}

/// Every button with its corner radius.
fn keys(look: Look) -> &'static [(Key, Area, f32)] {
    match look {
        Look::Pocket => &[
            (Key::Play, [50.5, 126.5, 22.5, 17.5], 2.5),
            (Key::Stop, [50.5, 146.5, 22.5, 17.5], 2.5),
            (Key::Eject, [77.0, 126.5, 19.5, 12.3], 2.0),
            (Key::Next, [77.0, 138.8, 19.5, 12.2], 0.0),
            (Key::Prev, [77.0, 151.0, 19.5, 13.0], 2.0),
            (Key::Layout, [72.2, 99.2, 16.6, 16.6], 8.3),
            (Key::Eq, [92.2, 99.2, 16.6, 16.6], 8.3),
            (Key::Settings, [112.5, 99.2, 20.5, 16.6], 8.3),
            (Key::Time, [46.0, 74.5, 61.0, 15.0], 1.0),
            (Key::Unshade, [44.0, 10.5, 17.0, 12.5], 6.0),
            (Key::Minimize, [100.5, 10.5, 17.0, 12.5], 6.0),
            (Key::Close, [121.0, 10.5, 17.0, 12.5], 6.0),
        ],
        _ => &[
            (Key::Play, [242.5, 149.5, 22.0, 17.5], 2.0),
            (Key::Stop, [242.5, 170.0, 22.0, 17.5], 2.0),
            (Key::Eject, [269.5, 149.5, 18.5, 12.7], 2.0),
            (Key::Next, [269.5, 162.2, 18.5, 12.6], 0.0),
            (Key::Prev, [269.5, 174.8, 18.5, 12.7], 2.0),
            (Key::Layout, [163.0, 113.5, 19.0, 14.5], 1.0),
            (Key::Settings, [260.0, 113.5, 19.0, 14.5], 1.0),
            (Key::Eq, [293.2, 170.2, 23.6, 23.6], 11.8),
            (Key::Time, [189.0, 111.5, 61.0, 16.0], 1.0),
        ],
    }
}

/// The picture's top-left corner.
fn origin(look: Look) -> Spot {
    if look == Look::Pocket { (3.0, 3.0) } else { (3.0, 8.0) }
}

/// A box at a place on the picture.
fn at(look: Look, [x, y, w, h]: Area) -> Div {
    let (ox, oy) = origin(look);
    div().absolute().left(px((x - ox) * SCALE)).top(px((y - oy) * SCALE)).w(px(w * SCALE)).h(px(h * SCALE))
}

pub(super) fn around((x, y): Spot, r: f32) -> Area {
    [x - r, y - r, r * 2.0, r * 2.0]
}

/// The pointer in picture units; the picture fills the window. Head Amp's are the window's own points.
pub(super) fn spot(look: Look, p: Point<Pixels>) -> Spot {
    let (x, y) = (f32::from(p.x), f32::from(p.y));
    if look == Look::Head {
        return (x, y);
    }
    let (ox, oy) = origin(look);
    (x / SCALE + ox, y / SCALE + oy)
}

/// How far along a bar's groove `x` is, 0..=1.
fn along([left, _, w, _]: Area, x: f32) -> f32 {
    ((x - left - GRIP) / (w - GRIP * 2.0)).clamp(0.0, 1.0)
}

struct Display {
    look: Look,
    bars: [u8; BARS],
    /// 0..=100.
    volume: u8,
    /// Seconds on the clock, and whether they count down.
    clock: Option<(f64, bool)>,
    /// Which of pause, play and stop is lit.
    state: usize,
    /// Empty when the pixel font cannot write it.
    title: String,
    eq: bool,
}

/// Where the title goes and how many letters fit.
fn title_place(look: Look) -> (i32, i32, usize) {
    if look == Look::Pocket { (47, 92, 17) } else { (164, 106, 23) }
}

/// Everything on the display and the lettering on the case, in whole picture units.
fn draw(v: &Display) -> Art {
    let mut a = Art::default();
    let pocket = v.look == Look::Pocket;
    let (bars_x, bars_y) = if pocket { (48, 69) } else { (180, 98) };
    for (i, bar) in v.bars.into_iter().enumerate() {
        for level in 0..i32::from(bar.max(1)) {
            a.fill(bars_x + i as i32 * 4, bars_y - level * 4, 3, 3, INK);
        }
    }
    // The wedge is loud at its wide end: on the left, or at the top.
    let steps = if pocket { 9 } else { 10 };
    for i in 0..steps {
        let c = if i32::from(v.volume) * steps > i * 100 { INK } else { UNLIT };
        if pocket {
            let h = 2 + i * 14 / 8;
            a.fill(69 - i * 3, 116 - h, 2, h, c);
        } else {
            let w = 1 + i * 13 / 9;
            a.fill(174 - w, 100 - i * 3, w, 2, c);
        }
    }
    let (x, y) = if pocket { (57, 75) } else { (201, 113) };
    let (minutes, secs) = v.clock.map_or((0, 0), |c| main_win::digits(c.0));
    if v.clock.is_some_and(|c| c.1) {
        a.fill(x - 9, y + 6, 6, 1, INK);
    }
    for (dx, n) in [(0, minutes / 10), (12, minutes % 10), (27, secs / 10), (39, secs % 10)] {
        // Twice, one off the other, for bold segments.
        let c = if v.clock.is_some() { INK } else { 0xc0_c0c0 };
        a.digit(x + dx, y, n, c, Some(0xc0_c0c0));
        a.digit(x + dx + 1, y + 1, n, c, None);
    }
    a.fill(x + 23, y + 3, 2, 2, INK);
    a.fill(x + 23, y + 8, 2, 2, INK);
    for i in 0..3 {
        let (x, y) = if pocket { (110 + i * 9, 78) } else { (273, 71 + i * 9) };
        let c = if i as usize == v.state { INK } else { UNLIT };
        match i {
            0 => [0, 4].into_iter().for_each(|dx| a.fill(x + dx, y, 2, 7, c)),
            1 => (0..4).for_each(|d| a.fill(x + d * 2, y + d, 2, 7 - d * 2, c)),
            _ => a.fill(x, y + 1, 6, 6, c),
        }
    }
    let (x, y, _) = title_place(v.look);
    a.text(x, y, &v.title, INK);
    let eq = if v.eq { INK } else { 0x7c_7c7c };
    let labels: &[(i32, i32, &str, u32)] = if pocket {
        &[(75, 105, "TH", INK), (96, 105, "EQ", eq), (115, 105, "SET", INK), (107, 157, "SEEK", INK), (57, 178, "BASS", PRINT), (105, 178, "TREB", PRINT)]
    } else {
        &[
            (158, 66, "VOL", 0x8c_8c8c),
            (168, 118, "TH", INK),
            (262, 118, "SET", INK),
            (117, 190, "MIN", PRINT),
            (177, 190, "MAX", PRINT),
            (184, 181, "TREB", PRINT),
            (214, 181, "BASS", PRINT),
            (300, 180, "EQ", eq),
        ]
    };
    for (x, y, s, c) in labels {
        a.text(*x, *y, s, *c);
    }
    a
}

/// How far each speaker's cone is out: its own channel's level, and more of it the more bass there is.
pub(crate) fn cone_push(peak: [f32; 2], spectrum: &[u8]) -> [f32; 2] {
    let bass = f32::from(spectrum.iter().take(8).copied().max().unwrap_or(0)) / 255.0;
    peak.map(|p| if p.is_finite() { (p.clamp(0.0, 1.0) * (0.35 + 0.65 * bass)).min(1.0) } else { 0.0 })
}

pub(super) fn render(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let look = app.mini_player.look;
    let pocket = look == Look::Pocket;
    let playing = app.is_playing();
    let meter = if playing { app.audio.meter_snapshot() } else { Default::default() };
    let track = app.current_track();
    let duration = track.map_or(0.0, |t| t.duration);
    let elapsed = if app.audio.is_playing() { app.audio.elapsed() } else { app.session.elapsed };
    let played = if duration > 0.0 { (elapsed / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let hud = app.mini_player.active_hud(now).map(str::to_string);
    let line = hud.unwrap_or_else(|| track.map_or_else(|| "Orbis Music".to_string(), song_name));
    let shift = app.mini_player.marquee_t0.filter(|_| playing).map_or(0, |t| (now.saturating_duration_since(t).as_secs_f64() / MARQUEE_STEP) as usize);
    let (tx, ty, room) = title_place(look);
    let pixel = art::has_glyphs(&line);
    let title = main_win::marquee(&line, shift, room);
    let dsp = &app.session.dsp;
    let eq = dsp.bands.iter().any(|b| b.enabled);
    let display = draw(&Display {
        look,
        bars: main_win::bars(&meter.spectrum_64, LEVELS),
        volume: if app.session.muted { 0 } else { app.session.volume },
        clock: track.map(|_| if app.mini_player.count_up { (elapsed, false) } else { (duration - elapsed, true) }),
        state: if playing { 1 } else { usize::from(track.is_none() || elapsed <= 0.0) * 2 },
        title: if pixel { title.chars().take(room).collect() } else { String::new() },
        eq,
    });
    let (ox, oy) = origin(look);
    let (w, h) = look.window_size();
    div()
        .id("orbis-boombox")
        .relative()
        .size_full()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
            this.handle_mini_scroll(ev);
            this.invalidate(Dirty::Volume, cx);
        }))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev, window, cx| this.boombox_press(ev, window, cx)))
        .child(img(if pocket { "boombox/pocket.svg" } else { "boombox/boombox.svg" }).absolute().left_0().top_0().w(px(w)).h(px(h)))
        .when(!pocket, |el| el.children(speakers(app, cone_push(meter.peak_linear, &meter.spectrum_64))))
        .child(div().absolute().left(px(-ox * SCALE)).top(px(-oy * SCALE)).size_full().child(paint(display, SCALE)))
        // Titles the pixel font cannot write (Vietnamese, CJK…) use the system one.
        .when(!pixel, |el| {
            let cell = at(look, [tx as f32, ty as f32 - 3.0, room as f32 * 5.0, 11.0]);
            el.child(cell.overflow_hidden().whitespace_nowrap().text_size(px(12.0)).line_height(px(11.0 * SCALE)).text_color(rgb(INK)).child(title))
        })
        .children(if pocket {
            vec![dial(played), grip(look, BASS_BAR, Tone::Bass.percent(dsp)), grip(look, TREBLE_BAR, Tone::Treble.percent(dsp))]
        } else {
            vec![
                mark(VOLUME_KNOB, 12.5, 1.6, app.mini_player.knob_vis),
                mark(TREBLE_KNOB, 8.4, 1.2, Tone::Treble.percent(dsp)),
                mark(BASS_KNOB, 8.4, 1.2, Tone::Bass.percent(dsp)),
                grip(look, SEEK_BAR, played * 100.0),
                at(look, around((297.5, 161.0), 3.5)).rounded_full().when(!eq, |el| el.bg(rgba(0x3030_30b0))).into_any_element(),
            ]
        })
        .children(keys(look).iter().map(|k| button(app, look, *k, p, cx)))
        .into_any_element()
}

/// One button: the picture shows it, this darkens it under the pointer.
fn button(app: &OrbisApp, look: Look, (key, area, radius): (Key, Area, f32), p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let tip = match key {
        Key::Play => Some(if app.is_playing() { "hero.pause" } else { "track.play" }),
        Key::Stop => Some("radio.stop"),
        Key::Eject => Some("settings.add_folder"),
        Key::Next => Some("tip.next"),
        Key::Prev => Some("tip.previous"),
        Key::Layout => Some("menu.layout_next"),
        Key::Settings => Some("shortcut.settings"),
        Key::Eq => Some("settings.peq_bands"),
        Key::Minimize => Some("menu.bar.minimize"),
        Key::Close => Some("tip.close"),
        Key::Time | Key::Unshade => None,
    };
    at(look, area)
        .id(("boombox-key", key as usize))
        .rounded(px(radius * SCALE))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffff_ff24)))
        .active(|s| s.bg(rgba(0x0000_0030)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| this.boombox_key(key, cx)))
        .when_some(tip, |el, tip| el.icon_tip(t(app.session.locale, tip), p))
        .into_any_element()
}

/// The dot on a knob, which turns 270° for 0..=100.
fn mark((x, y): Spot, reach: f32, r: f32, percent: f32) -> AnyElement {
    let turn = (-135.0 + 2.7 * percent).to_radians();
    at(Look::Boombox, around((x + reach * turn.sin(), y - reach * turn.cos()), r)).rounded_full().bg(rgb(0x4e_4e4e)).into_any_element()
}

fn grip(look: Look, [x, y, w, h]: Area, percent: f32) -> AnyElement {
    let left = x + (w - GRIP * 2.0) * (percent / 100.0).clamp(0.0, 1.0);
    let ridge = || div().w(px(1.0)).h(px(5.0)).bg(rgb(0x8a_8a8a));
    at(look, [left, y + h / 2.0 - 3.2, GRIP * 2.0, 6.4])
        .rounded(px(3.0 * SCALE))
        .border_1()
        .border_color(rgb(0x7a_7a7a))
        .bg(linear_gradient(180.0, linear_color_stop(rgb(0xff_ffff), 0.0), linear_color_stop(rgb(0xad_adad), 1.0)))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .children([ridge(), ridge(), ridge()])
        .into_any_element()
}

/// The pocket player's seek dial: the played part of the track as a slice from 12 o'clock.
fn dial(played: f32) -> AnyElement {
    const R: f32 = 10.0;
    let slice = canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (c, r) = (b.center(), b.size.width / 2.0);
            let mut path = PathBuilder::fill();
            path.move_to(c);
            for i in 0..=48 {
                let turn = std::f32::consts::TAU * played * i as f32 / 48.0;
                path.line_to(point(c.x + r * turn.sin(), c.y - r * turn.cos()));
            }
            path.close();
            if let Some(path) = (played > 0.0).then(|| path.build().ok()).flatten() {
                window.paint_path(path, rgba(0x0000_003c));
            }
        },
    );
    at(Look::Pocket, around(SEEK_DIAL, R)).child(slice.size_full()).child(at_center(1.2)).into_any_element()
}

fn at_center(r: f32) -> Div {
    let d = px(r * 2.0 * SCALE);
    div().absolute().left(px((10.0 - r) * SCALE)).top(px((10.0 - r) * SCALE)).size(d).rounded_full().bg(rgb(INK))
}

/// How far the cones are drawn out for a push of `push`: out at once, back over a few frames, like a cone on its spring; at rest
/// as soon as the music stops.
pub(super) fn settle_cones(app: &OrbisApp, push: [f32; 2]) -> [f32; 2] {
    let last = app.mini_player.cones.get();
    let push = std::array::from_fn(|i| if app.is_playing() { push[i].max(last[i] * 0.86) } else { 0.0 });
    app.mini_player.cones.set(push);
    push
}

/// Both speakers: the cone comes forward with the sound, its cap further, and a ring of light runs out over the grille.
fn speakers(app: &OrbisApp, push: [f32; 2]) -> Vec<AnyElement> {
    let push = settle_cones(app, push);
    let mut out = Vec::new();
    for (at_, k) in SPEAKERS.into_iter().zip(push) {
        let ring = (k * 90.0) as u32;
        out.push(at(Look::Boombox, around(at_, 42.0 + 9.0 * k)).rounded_full().border_2().border_color(rgba(0xffff_ff00 | ring)).into_any_element());
        for (file, r, grow) in [("boombox/cone.svg", 43.0, 0.06), ("boombox/cap.svg", 14.0, 0.28)] {
            let area = around(at_, r * (1.0 + grow * k));
            out.push(at(Look::Boombox, area).child(img(file).size_full()).into_any_element());
        }
    }
    out
}

impl OrbisApp {
    /// A press outside the buttons: takes hold of the control there, or of the case.
    fn boombox_press(&mut self, ev: &MouseDownEvent, window: &Window, cx: &mut Context<'_, Self>) {
        let look = self.mini_player.look;
        let (x, y) = spot(look, ev.position);
        let near = |(cx, cy): Spot, r: f32| (x - cx).hypot(y - cy) <= r;
        let on = |[ax, ay, w, h]: Area| x >= ax && x < ax + w && y >= ay && y < ay + h;
        let knob = |tone: Tone, (cx, cy): Spot| Held::Knob(tone, pointer_deg(x - cx, y - cy), tone.percent(&self.session.dsp));
        let held = if look == Look::Pocket {
            match () {
                () if on(BASS_BAR) => Held::Bar(Tone::Bass),
                () if on(TREBLE_BAR) => Held::Bar(Tone::Treble),
                () if on(WEDGE) => Held::Wedge,
                () if near(SEEK_DIAL, 11.5) => Held::Dial(dial_at(x, y)),
                () => Held::Case,
            }
        } else if near(VOLUME_KNOB, 20.0) {
            let (ox, oy) = origin(look);
            self.mini_player.knob_center = Some(((VOLUME_KNOB.0 - ox) * SCALE, (VOLUME_KNOB.1 - oy) * SCALE));
            self.begin_mini_knob(f32::from(ev.position.x), f32::from(ev.position.y));
            return;
        } else if on(SEEK_BAR) {
            let [bx, .., bw, _] = SEEK_BAR;
            let left = px((bx + GRIP - origin(look).0) * SCALE);
            self.wave_bounds = Some(Bounds::new(point(left, px(0.0)), size(px((bw - GRIP * 2.0) * SCALE), px(1.0))));
            self.wave_dragging = true;
            self.scrub_waveform_at(ev.position.x);
            return self.invalidate(Dirty::ClockSecond, cx);
        } else if near(TREBLE_KNOB, 14.0) {
            knob(Tone::Treble, TREBLE_KNOB)
        } else if near(BASS_KNOB, 14.0) {
            knob(Tone::Bass, BASS_KNOB)
        } else {
            Held::Case
        };
        if held == Held::Case {
            if ev.click_count == 2 {
                return self.boombox_flip(cx);
            }
            self.amp_drag_window(window);
        }
        self.mini_player.grab = Some(Grab(held));
        // A bar, the wedge and the dial jump to the pointer; a knob turns from where it is.
        if let Held::Dial(to) = held {
            self.seek_to(f64::from(to) * self.current_track().map_or(0.0, |t| t.duration));
            self.invalidate(Dirty::ClockSecond, cx);
        } else {
            self.boombox_hold((x, y), cx);
        }
    }

    /// The window follows the pointer until the button is let go.
    pub(crate) fn grab_window(&mut self, window: &Window) {
        self.amp_drag_window(window);
        self.mini_player.grab = Some(Grab(Held::Case));
    }

    /// Moves what the pointer holds.
    pub(crate) fn boombox_drag(&mut self, ev: &MouseMoveEvent, cx: &mut Context<'_, Self>) {
        // A child can swallow the mouse-up; nothing follows a released mouse.
        if ev.pressed_button == Some(MouseButton::Left) {
            self.boombox_hold(spot(self.mini_player.look, ev.position), cx);
        } else {
            self.mini_player.grab = None;
            self.amp_drag_end();
        }
    }

    fn boombox_hold(&mut self, (x, y): Spot, cx: &mut Context<'_, Self>) {
        let Some(Grab(held)) = self.mini_player.grab else { return };
        match held {
            Held::Case => {
                // Head Amp shuts where it is now, not where it was opened.
                self.mini_player.head.shut_x = None;
                self.amp_drag_move(cx);
            }
            Held::Head(part) => self.head_hold(part, (x, y), cx),
            Held::Knob(tone, last, turned) => {
                let (cx0, cy0) = if tone == Tone::Bass { BASS_KNOB } else { TREBLE_KNOB };
                if (x - cx0).hypot(y - cy0) < 3.0 {
                    return; // the angle means nothing right at the centre
                }
                let (last, turned) = knob_turn(last, turned, pointer_deg(x - cx0, y - cy0));
                self.mini_player.grab = Some(Grab(Held::Knob(tone, last, turned)));
                self.boombox_tone(tone, turned, cx);
            }
            Held::Bar(tone) => {
                let bar = if tone == Tone::Bass { BASS_BAR } else { TREBLE_BAR };
                self.boombox_tone(tone, along(bar, x) * 100.0, cx);
            }
            Held::Wedge => {
                self.mini_player.dim_restore = None;
                self.set_volume(((WEDGE[0] + WEDGE[2] - x) / WEDGE[2] * 100.0).clamp(0.0, 100.0) as u8);
                self.invalidate(Dirty::Volume, cx);
            }
            Held::Dial(last) => {
                let to = dial_at(x, y);
                // Past 12 o'clock the dial stops, as at both ends of a track.
                if (to - last).abs() < 0.5 {
                    self.mini_player.grab = Some(Grab(Held::Dial(to)));
                    self.seek_to(f64::from(to) * self.current_track().map_or(0.0, |t| t.duration));
                    self.invalidate(Dirty::ClockSecond, cx);
                }
            }
        }
    }

    /// Sets bass or treble, 0..=100 with flat in the middle, in half decibels.
    fn boombox_tone(&mut self, tone: Tone, percent: f32, cx: &mut Context<'_, Self>) {
        let db = ((f64::from(percent) / 50.0 - 1.0) * TONE_DB * 2.0).round() / 2.0;
        // Every apply is also saved, so not for a move within the same step.
        if (db - tone.db(&self.session.dsp)).abs() < 0.25 {
            return;
        }
        let mut cfg = self.session.dsp.clone();
        tone.set(&mut cfg, db);
        if cfg != self.session.dsp && self.apply_dsp_silent(cfg) {
            self.mini_player.show_hud(format!("{} {db:+.1} dB", if tone == Tone::Bass { "Bass" } else { "Treble" }), Instant::now());
        }
        self.invalidate(Dirty::Fidelity, cx);
    }

    /// From one of the two players to the other.
    fn boombox_flip(&mut self, cx: &mut Context<'_, Self>) {
        let id = if self.mini_player.look == Look::Pocket { "boombox-amp" } else { "pocket-amp" };
        self.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx);
        self.invalidate(Dirty::All, cx);
    }

    fn boombox_key(&mut self, key: Key, cx: &mut Context<'_, Self>) {
        match key {
            Key::Play => self.toggle_play(),
            Key::Stop => self.stop_playback(),
            Key::Next => self.move_track(1, false),
            Key::Prev => self.move_track(-1, false),
            Key::Eject => self.add_library_folders(cx),
            Key::Layout => self.switch_layout_from_menu(None, cx),
            Key::Settings => return self.run_shortcut("nav.settings", cx),
            Key::Eq => self.toggle_eq(),
            Key::Time => self.mini_player.count_up ^= true,
            Key::Unshade => return self.boombox_flip(cx),
            Key::Minimize => return cx.hide(),
            Key::Close => return cx.quit(),
        }
        self.invalidate(Dirty::All, cx);
    }
}

/// The fraction of a turn from 12 o'clock at which a place is on the seek dial.
fn dial_at(x: f32, y: f32) -> f32 {
    pointer_deg(x - SEEK_DIAL.0, y - SEEK_DIAL.1).rem_euclid(360.0) / 360.0
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::state::test_boot::{headless, settle};
    use gpui::{AssetSource, Modifiers, TestAppContext, VisualTestContext};

    fn show(app: &mut OrbisApp, look: &str, cx: &mut Context<'_, OrbisApp>) {
        app.shell.workspace.layout = serde_json::from_slice(orbis_deck::shipped_bytes(&format!("layouts/{look}-amp.json")).unwrap()).unwrap();
        app.invalidate(Dirty::All, cx);
    }

    #[test]
    fn a_tone_control_moves_its_own_bands_and_keeps_their_shape() {
        let mut cfg = DspConfig::default();
        (cfg.bands[0].gain_db, cfg.bands[1].gain_db) = (3.0, -3.0);
        Tone::Bass.set(&mut cfg, 4.0);
        assert_eq!(cfg.bands.iter().map(|b| b.gain_db).collect::<Vec<_>>(), [7.0, 1.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        Tone::Treble.set(&mut cfg, -6.0);
        assert_eq!((Tone::Bass.db(&cfg), Tone::Treble.db(&cfg), cfg.bands[7].gain_db, cfg.bands[6].gain_db), (4.0, -6.0, -6.0, 0.0));
        cfg.bands.clear();
        Tone::Bass.set(&mut cfg, 4.0);
        assert_eq!(Tone::Bass.percent(&cfg), 50.0, "no band to turn: flat, not NaN");
    }

    #[test]
    fn speakers_follow_their_own_channel_and_the_bass() {
        let bass = |v: u8| (0..64).map(|i| if i < 8 { v } else { 0 }).collect::<Vec<u8>>();
        let [l, r] = cone_push([1.0, 0.25], &bass(255));
        assert_eq!((l, r), (1.0, 0.25));
        assert!(cone_push([1.0, 1.0], &bass(0))[0] < 0.5);
        assert_eq!(cone_push([f32::NAN, 0.0], &[]), [0.0, 0.0]);
    }

    #[test]
    fn everything_drawn_lands_inside_the_picture() {
        for look in [Look::Boombox, Look::Pocket] {
            let ((ox, oy), (w, h)) = (origin(look), look.window_size());
            let inside = |[x, y, aw, ah]: Area| x >= ox && y >= oy && x + aw <= ox + w / SCALE && y + ah <= oy + h / SCALE;
            assert!(keys(look).iter().all(|k| inside(k.1)));
            let (_, _, room) = title_place(look);
            let full = Display { look, bars: [LEVELS; BARS], volume: 100, clock: Some((5999.0, true)), state: 1, title: "W".repeat(room), eq: true };
            assert!(draw(&full).0.iter().all(|q| inside([q.x, q.y, q.w, q.h].map(|v| v as f32))));
            let name = if look == Look::Pocket { "pocket" } else { "boombox" };
            let svg = crate::assets::OrbisAssets.load(&format!("boombox/{name}.svg")).unwrap().unwrap();
            assert!(std::str::from_utf8(&svg).unwrap().contains(&format!(r#"width="{w}" height="{h}""#)), "the window is as large as {name}.svg");
        }
    }

    /// `ORBIS_LCD_OUT=<dir>` writes what `draw` puts over the pictures, to look at it without the app.
    #[test]
    fn the_display_can_be_written_as_svg() {
        let Some(dir) = std::env::var_os("ORBIS_LCD_OUT") else { return };
        for look in [Look::Boombox, Look::Pocket] {
            let bars = std::array::from_fn(|i| [2, 6, 4, 4, 6, 7, 4, 5, 6, 4, 6, 3, 2, 3, 5, 6, 8, 6, 5, 6, 3][i]);
            let title = "THE HIVES - HATE TO SAY".chars().take(title_place(look).2).collect();
            let art = draw(&Display { look, bars, volume: 70, clock: Some((175.0, true)), state: 1, title, eq: true });
            let quads: String =
                art.0.iter().map(|q| format!(r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#{:06x}"/>"##, q.x, q.y, q.w, q.h, q.c)).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{look:?}.svg.part")), quads).unwrap();
        }
    }

    #[gpui::test]
    fn the_players_take_the_window_and_their_controls_work(cx: &mut TestAppContext) {
        let (window, core) = headless(cx);
        let press = |look: Look, (x, y): Spot, to: Spot, cx: &mut VisualTestContext| {
            let (ox, oy) = origin(look);
            let p = |(x, y): Spot| point(px((x - ox) * SCALE), px((y - oy) * SCALE));
            cx.simulate_mouse_down(p((x, y)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(p(to), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(p(to), MouseButton::Left, Modifiers::default());
        };
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        for (name, look) in [("boombox", Look::Boombox), ("pocket", Look::Pocket)] {
            window.update(cx, |app, _, cx| show(app, name, cx)).unwrap();
            settle(cx, &core);
            window.update(cx, |app, _, _| assert_eq!((app.mini_player.look, app.mini_player.is_shaped()), (look, true))).unwrap();
            if look == Look::Boombox {
                press(look, (BASS_KNOB.0, BASS_KNOB.1 - 8.0), (BASS_KNOB.0 + 8.0, BASS_KNOB.1), &mut vcx);
            } else {
                press(look, (60.0, 171.0), (130.0, 171.0), &mut vcx);
                press(look, (WEDGE[0] + 1.0, 110.0), (WEDGE[0] + WEDGE[2] / 2.0, 110.0), &mut vcx);
            }
            settle(cx, &core);
            window
                .update(cx, |app, _, _| {
                    assert!(Tone::Bass.db(&app.session.dsp) > 6.0, "{look:?}: {:?}", app.session.dsp.bands);
                    assert_eq!((app.mini_player.grab, Tone::Treble.db(&app.session.dsp)), (None, 0.0));
                    if look == Look::Pocket {
                        assert_eq!(app.session.volume, 50);
                    }
                    app.session.dsp = DspConfig::default();
                })
                .unwrap();
        }
        // The clock is a button, over the case.
        press(Look::Pocket, (70.0, 80.0), (70.0, 80.0), &mut vcx);
        window.update(cx, |app, _, _| assert!(app.mini_player.count_up)).unwrap();
        window.update(cx, |app, _, cx| show(app, "steel", cx)).unwrap();
        settle(cx, &core);
        window.update(cx, |app, _, _| assert_eq!((app.mini_player.active, app.mini_player.is_shaped()), (true, false))).unwrap();
    }
}
