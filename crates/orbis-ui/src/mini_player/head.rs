//! Head Amp: a green head with a screen in its forehead and speakers for ears. Pulling an ear opens a drawer on each side, the
//! equalizer on the left and the queue on the right; the window grows evenly, so the head stays where it is. Places are in
//! window points: the head's own from its left edge, a drawer's from the window's edge on its side.

use super::Look;
use super::boombox::{Area, Grab, Held, Spot, around, settle_cones, spot};
use super::window_ctl::Anchor;
use crate::LayerKind;
use crate::amp::eq_win::{BANDS, RANGE_DB};
use crate::amp::host::song_name;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Bounds, Context, Div, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, ScrollWheelEvent,
    StatefulInteractiveElement, Styled, Transformation, Window, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, radians, rgb, rgba, size,
    svg,
};
use orbis_types::format_clock;
use std::cell::Cell;
use std::time::Instant;

/// The head with its ears, and how far each drawer comes out.
pub const W: f32 = 342.0;
pub const H: f32 = 394.0;
pub const DRAWER: f32 = 218.0;

// On the head.
const SCREEN: Area = [66.0, 60.0, 210.0, 150.0];
const TIME: Area = [218.0, 191.0, 40.0, 15.0];
const SEEK: Area = [93.0, 221.0, 163.0, 12.0];
const SEEK_THUMB: f32 = 18.0;
// In the drawers. The case ends under the head.
const CASE: Area = [74.0, 86.0, 202.0, 160.0];
const WELL: Area = [84.0, 98.0, 171.0, 140.0];
const PREAMP: Area = [95.0, 107.0, 66.0, 12.0];
const VOLUME: Area = [178.0, 107.0, 66.0, 12.0];
const FADERS: Area = [90.5, 143.0, 156.0, 68.0];
const FADER_STEP: f32 = 15.6;
/// Radius of the balls on the sliders.
const BALL: f32 = 4.5;
/// The right drawer's well holds the list and nothing else.
const LIST_WELL: Area = [88.0, 98.0, 176.0, 140.0];
const HEADING: Area = [88.0, 98.0, 176.0, 21.0];
const ROW_H: f32 = 14.0;
const ROWS: u64 = 8;
const LIST: Area = [104.0, 120.0, 160.0, 118.0];
/// Between the two arrows of the scroll bar.
const TRACK: Area = [88.0, 136.0, 16.0, 86.0];
const THUMB: f32 = 22.0;
/// Speakers of each ear: the middle from the window's edge on its side, and the size against the pictures of one alone.
const SPEAKERS: [[(Spot, f32, f32); 3]; 2] = [
    [((34.4, 124.6), 1.0, 1.0), ((52.5, 178.7), 0.94, 0.89), ((50.3, 225.5), 0.91, 0.81)],
    [((33.8, 124.6), 1.0, 1.0), ((51.6, 178.7), 0.93, 0.89), ((49.1, 225.4), 0.89, 0.81)],
];
/// Side of the pictures of a speaker and of its cone.
const SPEAKER: f32 = 60.0;

/// The equalizer takes a preamp from this far down up to 0 dB.
const PREAMP_DB: f64 = 24.0;

const INK: u32 = 0x5f_e01f;
const PURPLE: u32 = 0x8c_0f96;

#[derive(Debug, Clone, Default)]
pub struct HeadState {
    pub open: bool,
    /// Left edge of the window before the drawers opened, until it is moved: near the edge of the screen they push the head aside.
    pub(super) shut_x: Option<f64>,
    /// First row of the queue shown, and the playing row it last followed.
    list: Cell<(u64, Option<u64>)>,
    wheel: f32,
    /// What each channel's bass was lately, which a beat stands out from.
    level: Cell<[f32; 2]>,
}

/// What the pointer holds in the drawers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Volume,
    Preamp,
    Band(usize),
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Prev,
    Play,
    Stop,
    Next,
    Settings,
    Minimize,
    Close,
    Layout,
    Time,
    // What opens and closes the drawers.
    Equalizer,
    Queue,
    LeftEar,
    RightEar,
    ShutLeft,
    ShutRight,
    Flat,
    Playing,
    Up,
    Down,
}

fn at([x, y, w, h]: Area) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
}

fn moved([x, y, w, h]: Area, dx: f32) -> Area {
    [x + dx, y, w, h]
}

/// The place in the right drawer of a window `w` wide that is as far from the edge as `area` is in the left one.
fn mirrored([x, y, aw, h]: Area, w: f32) -> Area {
    [w - x - aw, y, aw, h]
}

fn on([ax, ay, w, h]: Area, (x, y): Spot) -> bool {
    x >= ax && x < ax + w && y >= ay && y < ay + h
}

fn band(i: usize) -> Area {
    [FADERS[0] + i as f32 * FADER_STEP, FADERS[1], FADER_STEP, FADERS[3]]
}

/// How far along a slider of length `len` the middle of a grip `grip` long is when held at `x`, 0..=1.
fn part(x: f32, len: f32, grip: f32) -> f32 {
    ((x - grip / 2.0) / (len - grip)).clamp(0.0, 1.0)
}

/// Gain for a slider's place, 0..=1, in half decibels.
fn gain(part: f32) -> f64 {
    ((f64::from(part) * 2.0 - 1.0) * RANGE_DB * 2.0).round() / 2.0
}

/// The same for the preamp, which only cuts.
fn preamp(part: f32) -> f64 {
    ((f64::from(part) - 1.0) * PREAMP_DB * 2.0).round() / 2.0
}

fn part_of(db: f64) -> f32 {
    ((db / RANGE_DB + 1.0) / 2.0).clamp(0.0, 1.0) as f32
}

/// How hard a beat hits, 0..=1, and the level it stood out from. Loud music is loud all the time, so what counts is the rise over
/// the last moments, not the level.
fn beat(now: f32, level: f32) -> (f32, f32) {
    let hit = ((now / level.max(0.05) - 0.85) / 0.35).clamp(0.0, 1.0) * now.sqrt();
    (hit, level + (now - level) * 0.08)
}

/// The window as it is now: it glides between its two widths, and the ears with it.
fn width(app: &OrbisApp) -> f32 {
    app.shell.viewport.0.clamp(W, W + 2.0 * DRAWER)
}

pub(super) fn render(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let w = width(app);
    let x0 = (w - W) / 2.0;
    let meter = if app.is_playing() { app.audio.meter_snapshot() } else { Default::default() };
    let (bass, level) = (super::cone_push(meter.peak_linear, &meter.spectrum_64), app.mini_player.head.level.get());
    let beats: [(f32, f32); 2] = std::array::from_fn(|i| beat(bass[i], level[i]));
    app.mini_player.head.level.set(beats.map(|b| b.1));
    let push = settle_cones(app, beats.map(|b| b.0));
    // A cone trembles while it is out.
    let tremble = (app.audio.elapsed() * 23.0 * std::f64::consts::TAU).sin() as f32;
    let open = app.mini_player.head.open;
    let ear = |left: bool| {
        let area = [0.0, 84.0, 84.0, 174.0];
        // The arrow points where the drawer goes next. The ear with the other arrow goes on top: a picture takes a moment to load
        // when it is first shown, and there must be an ear meanwhile.
        let (shut, turned) = if left { ("head/ear.png", "head/ear-open.png") } else { ("head/ear-right.png", "head/ear-right-open.png") };
        let ear = at(if left { area } else { mirrored(area, w) }).child(img(shut).size_full());
        let ear = ear.when(open, |el| el.child(img(turned).absolute().inset_0().size_full()));
        let k = push[usize::from(!left)];
        // The whole speaker jumps and its cone comes further out; at rest the ear's own picture shows.
        let jump = [
            (if left { "head/speaker.png" } else { "head/speaker-right.png" }, 1.0 + 0.05 * k),
            (if left { "head/cone.png" } else { "head/cone-right.png" }, 1.0 + (0.17 + 0.05 * tremble) * k),
        ];
        let speakers = SPEAKERS[usize::from(!left)].into_iter().filter(move |_| k > 0.02).flat_map(move |((x, y), sx, sy)| {
            let x = if left { x } else { w - x };
            jump.map(|(file, grow)| {
                let (sw, sh) = (SPEAKER * sx * grow, SPEAKER * sy * grow);
                at([x - sw / 2.0, y - sh / 2.0, sw, sh]).child(img(file).size_full())
            })
        });
        std::iter::once(ear).chain(speakers)
    };
    div()
        .id("orbis-head")
        .relative()
        .w(px(w))
        .h(px(H))
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.head_scroll(ev, cx)))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev, window, cx| this.head_press(ev, window, cx)))
        // While the window glides shut the drawers go in with the ears.
        .when(w > W, |el| el.children(equalizer(app, p, cx)).children(queue(app, w, p, cx)))
        .children(ear(true))
        .children(ear(false))
        .child(at([x0 + 56.0, 0.0, 231.0, H]).child(img("head/head.png").size_full()))
        .children(screen(app, x0, push, now))
        .children(face(app, x0, w, p, cx))
        .into_any_element()
}

/// The forehead's screen, dark blue without a track: a violet vortex that turns with the track and swells with the bass.
fn screen(app: &OrbisApp, x0: f32, push: [f32; 2], now: Instant) -> Vec<AnyElement> {
    let hud = app.mini_player.active_hud(now).map(str::to_string);
    let Some(track) = app.current_track() else { return Vec::new() };
    let elapsed = if app.audio.is_playing() { app.audio.elapsed() } else { app.session.elapsed };
    let (kick, turn) = (push[0].max(push[1]), (elapsed % 3600.0) as f32);
    let [.., w, h] = SCREEN;
    let vortex = [(1.0, 0.5, PURPLE, 0xff), (0.86, -0.8, 0xb8_2ac8, 0x50)].map(|(d, speed, color, alpha)| {
        // One size of picture, scaled as it swells, or every frame would draw it anew.
        const D: f32 = 190.0;
        let d = d * (0.84 + 0.16 * kick);
        let place = svg().path("head/swirl.svg").absolute().left(px((w - D) / 2.0)).top(px((h - D) / 2.0)).size(px(D));
        place.text_color(rgba(color << 8 | alpha)).with_transformation(Transformation::rotate(radians(turn * speed)).with_scaling(size(d, d)))
    });
    let time = if app.mini_player.knob_label_alpha(now) > 0.0 {
        // The volume for a moment after it changed.
        format!("{}%", if app.session.muted { 0 } else { app.session.volume })
    } else if app.mini_player.count_up {
        format_clock(elapsed)
    } else {
        format!("-{}", format_clock((track.duration - elapsed).max(0.0)))
    };
    let line = |area: Area| at(moved(area, x0)).text_size(px(10.0)).line_height(px(area[3])).text_color(rgb(0xe9_d2ff));
    let title = [84.0, TIME[1], TIME[0] - 88.0, TIME[3]];
    vec![
        at([x0 + 60.0, 56.0, 222.0, 163.0]).child(img("head/screen.png").size_full()).into_any_element(),
        at(moved(SCREEN, x0))
            .overflow_hidden()
            .child(svg().path("head/rays.svg").absolute().size_full().text_color(rgba(0xb020_c0a0)))
            .children(vortex)
            .into_any_element(),
        line(title).truncate().child(hud.unwrap_or_else(|| song_name(track))).into_any_element(),
        line(TIME).text_right().child(time).into_any_element(),
    ]
}

/// Buttons and the seek bar. The picture shows them as they are without a track.
fn face(app: &OrbisApp, x0: f32, w: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let (playing, track) = (app.is_playing(), app.current_track());
    let mut out = Vec::new();
    for (key, x, file, tip) in [
        (Key::Prev, 114.3, "head/key-prev.svg", "tip.previous"),
        (Key::Play, 139.5, if playing { "head/key-pause.svg" } else { "head/key-play.svg" }, if playing { "hero.pause" } else { "track.play" }),
        (Key::Stop, 165.3, "head/key-stop.svg", "radio.stop"),
        (Key::Next, 190.3, "head/key-next.svg", "tip.next"),
    ] {
        let el = button(app, key, around((x0 + x, 43.3), 11.0), 11.0, Some(tip), p, cx);
        out.push(el.when(track.is_some(), |el| el.child(img(file).size_full())).into_any_element());
    }
    for (key, area, radius, tip) in [
        (Key::Settings, around((232.3, 43.3), 11.0), 11.0, Some("shortcut.settings")),
        (Key::Minimize, [154.0, 3.0, 14.0, 15.0], 2.0, Some("menu.bar.minimize")),
        (Key::Close, [169.0, 3.0, 14.0, 15.0], 2.0, Some("tip.close")),
        (Key::Equalizer, [70.0, 215.0, 18.0, 18.0], 3.0, Some("settings.peq_bands")),
        (Key::Queue, [259.0, 214.0, 17.0, 19.0], 3.0, Some("nav.queue")),
        (Key::Layout, [160.0, 234.0, 24.0, 25.0], 3.0, Some("menu.layout_next")),
        (Key::Time, TIME, 2.0, None),
    ] {
        out.push(button(app, key, moved(area, x0), radius, tip, p, cx).into_any_element());
    }
    let ear = [7.0, 156.0, 18.0, 58.0];
    out.push(button(app, Key::LeftEar, ear, 9.0, None, p, cx).into_any_element());
    out.push(button(app, Key::RightEar, mirrored(ear, w), 9.0, None, p, cx).into_any_element());
    let duration = track.map_or(0.0, |t| t.duration);
    let elapsed = if app.audio.is_playing() { app.audio.elapsed() } else { app.session.elapsed };
    let played = if duration > 0.0 { (elapsed / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let x = x0 + SEEK[0] + played * (SEEK[2] - SEEK_THUMB);
    out.push(at([x - 1.0, 221.0, 20.0, 12.0]).child(img("head/thumb.png").size_full()).into_any_element());
    out
}

/// A place that takes clicks; the picture or a child shows it.
fn button(app: &OrbisApp, key: Key, area: Area, radius: f32, tip: Option<&'static str>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Stateful<Div> {
    at(area)
        .id(ElementId::from(("head-key", key as usize)))
        .rounded(px(radius))
        .cursor_pointer()
        .hover(|s| s.bg(rgba(0xffff_ff30)))
        .active(|s| s.bg(rgba(0x0000_0030)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| this.head_key(key, cx)))
        .when_some(tip, |el, tip| el.icon_tip(t(app.session.locale, tip), p))
}

/// The green case of a drawer and its dark well.
fn case(well: Area, place: impl Fn(Area) -> Area) -> [AnyElement; 2] {
    let green = linear_gradient(180.0, linear_color_stop(rgb(0x7d_d60c), 0.0), linear_color_stop(rgb(0x24_7a02), 1.0));
    let dark = linear_gradient(180.0, linear_color_stop(rgb(0x1c_5203), 0.0), linear_color_stop(rgb(0x27_6a04), 1.0));
    [
        at(place(CASE)).border_t_2().border_b_1().border_color(rgba(0xd4ff_90a0)).bg(green).into_any_element(),
        at(place(well)).border_1().border_color(rgb(0x14_3d02)).bg(dark).into_any_element(),
    ]
}

/// The mark in a drawer's corner that shuts both.
fn shut(app: &OrbisApp, key: Key, place: impl Fn(Area) -> Area, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    button(app, key, place([71.0, 92.0, 12.0, 12.0]), 2.0, Some("tip.close"), p, cx).child(icon_svg("x", 12.0, rgb(0x0a_2400))).into_any_element()
}

fn ball(x: f32, y: f32) -> Div {
    let shine = linear_gradient(145.0, linear_color_stop(rgb(0xee_eeee), 0.1), linear_color_stop(rgb(0x55_5a55), 0.9));
    at(around((x, y), BALL)).rounded_full().bg(shine)
}

fn equalizer(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    const LINE: u32 = 0x8f_c86a;
    let (dsp, loc) = (&app.session.dsp, app.session.locale);
    let mut out: Vec<AnyElement> = case(WELL, |a| a).into();
    let volume = if app.session.muted { 0.0 } else { f32::from(app.session.volume) / 100.0 };
    for ([x, y, w, h], at_, name) in
        [(PREAMP, (1.0 + dsp.preamp_db / PREAMP_DB).clamp(0.0, 1.0) as f32, "signal.preamp_short"), (VOLUME, volume, "mini.volume")]
    {
        let mid = y + h / 2.0;
        out.push(at([x, mid - 0.5, w, 1.0]).bg(rgb(LINE)).into_any_element());
        out.extend([x, x + w - 1.0].map(|x| at([x, mid - 3.0, 1.0, 6.0]).bg(rgb(LINE)).into_any_element()));
        out.push(ball(x + BALL + at_ * (w - 2.0 * BALL), mid).into_any_element());
        let label = at([x - 8.0, y + 13.0, w + 16.0, 11.0]).text_center().truncate().text_size(px(9.0)).line_height(px(11.0));
        out.push(label.text_color(rgb(INK)).child(t(loc, name)).into_any_element());
    }
    for (i, b) in dsp.bands.iter().take(BANDS).enumerate() {
        let [x, y, w, h] = band(i);
        let mid = x + w / 2.0;
        out.push(at([mid - 0.5, y, 1.0, h]).bg(rgb(LINE)).into_any_element());
        out.extend([y, y + h - 1.0].map(|y| at([mid - 3.0, y, 6.0, 1.0]).bg(rgb(LINE)).into_any_element()));
        let up = part_of(if b.enabled { b.gain_db } else { 0.0 });
        out.push(ball(mid, y + BALL + (1.0 - up) * (h - 2.0 * BALL)).into_any_element());
    }
    let flat = button(app, Key::Flat, [196.0, 221.0, 54.0, 14.0], 2.0, None, p, cx).text_right().pr(px(4.0)).truncate();
    out.push(flat.text_size(px(9.0)).line_height(px(14.0)).text_color(rgb(0xff_ffff)).child(t(loc, "hs.reset")).into_any_element());
    out.push(shut(app, Key::ShutLeft, |a| a, p, cx));
    out
}

fn queue(app: &OrbisApp, w: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let place = |a: Area| mirrored(a, w);
    let mut out: Vec<AnyElement> = case(LIST_WELL, place).into();
    let (slot, len) = (app.queue.slot, app.queue.len);
    let max = len.saturating_sub(ROWS);
    let (mut top, followed) = app.mini_player.head.list.get();
    // Follow the playing row when it changes, not while the user looks elsewhere.
    if followed != Some(slot) && !(top..top + ROWS).contains(&slot) {
        top = slot.saturating_sub(ROWS / 2);
    }
    top = top.min(max);
    app.mini_player.head.list.set((top, Some(slot)));
    let line = |h: f32| div().h(px(h)).flex_shrink_0().flex().items_center().px(px(4.0)).gap(px(4.0)).line_height(px(h));
    let heading = button(app, Key::Playing, place(HEADING), 0.0, None, p, cx).bg(rgb(0xff_ffff)).text_size(px(11.0)).text_color(rgb(0x10_1010));
    let name = div().flex_1().truncate().child(t(app.session.locale, "widgets.kind_now_playing"));
    let heading =
        heading.child(line(HEADING[3]).child(icon_svg("play-fill", 9.0, rgb(0x2e_9a10))).child(name).child(icon_svg("chevron-down", 11.0, rgb(0x2b_4a8c))));
    out.push(heading.into_any_element());
    // One row more than fits whole, cut by the edge.
    let rows = (top..(top + ROWS + 1).min(len)).map(|n| {
        let track = app.queue.get(n).and_then(|id| app.track_by_id(&id));
        let (name, time) = track.map_or_else(|| ("…".to_string(), String::new()), |t| (song_name(t), format_clock(t.duration)));
        let row = line(ROW_H).when(n == slot, |el| el.bg(rgb(0x2b_2b2b)).text_color(rgb(INK)));
        row.child(div().flex_1().min_w(px(0.0)).truncate().child(format!("{:02} {name}", n + 1))).child(time)
    });
    let list = at(place(LIST)).overflow_hidden().flex().flex_col().text_size(px(10.0)).text_color(rgb(0xff_ffff));
    out.push(list.children(rows).into_any_element());
    let bar = [TRACK[0], LIST[1], TRACK[2], LIST[3]];
    out.push(at(place(bar)).bg(rgb(0xf0_f3fc)).into_any_element());
    for (key, y, icon) in [(Key::Up, LIST[1], "chevron-up"), (Key::Down, TRACK[1] + TRACK[3], "chevron-down")] {
        let el = button(app, key, place([TRACK[0], y, TRACK[2], 16.0]), 2.0, None, p, cx).flex().items_center().justify_center();
        out.push(el.child(icon_svg(icon, 11.0, rgb(0x2b_4a8c))).into_any_element());
    }
    if max > 0 {
        let y = TRACK[1] + (top as f64 / max as f64) as f32 * (TRACK[3] - THUMB);
        let thumb = at(place([TRACK[0] + 1.0, y, TRACK[2] - 2.0, THUMB])).rounded(px(2.0)).border_1().border_color(rgb(0x98_b0e8));
        out.push(thumb.bg(rgb(0xc4_d5fc)).into_any_element());
    }
    out.push(shut(app, Key::ShutRight, place, p, cx));
    if app.queue.has_wanted() {
        let _ = app.wake_tx.try_send(());
    }
    out
}

impl OrbisApp {
    /// A press outside the buttons: takes hold of the control there, or of the case.
    fn head_press(&mut self, ev: &MouseDownEvent, window: &Window, cx: &mut Context<'_, Self>) {
        let (w, to) = (width(self), spot(Look::Head, ev.position));
        let seek = moved(SEEK, (w - W) / 2.0);
        if on(seek, to) {
            let left = px(seek[0] + SEEK_THUMB / 2.0);
            self.wave_bounds = Some(Bounds::new(point(left, px(0.0)), size(px(SEEK[2] - SEEK_THUMB), px(1.0))));
            self.wave_dragging = true;
            self.scrub_waveform_at(ev.position.x);
            return self.invalidate(Dirty::ClockSecond, cx);
        }
        let open = self.mini_player.head.open;
        let held = match () {
            () if !open => None,
            () if on(PREAMP, to) => Some(Part::Preamp),
            () if on(VOLUME, to) => Some(Part::Volume),
            () if on(FADERS, to) => Some(Part::Band(((to.0 - FADERS[0]) / FADER_STEP) as usize)),
            () if on(mirrored(TRACK, w), to) => Some(Part::Scroll),
            () => None,
        };
        if let Some(part) = held {
            self.mini_player.grab = Some(Grab(Held::Head(part)));
            return self.head_hold(part, to, cx);
        }
        if open && on(mirrored(LIST, w), to) {
            if ev.click_count == 2
                && let Some((n, id)) = self.head_row(to)
            {
                self.jump_to_queue_row(n as usize, id);
                self.invalidate(Dirty::Queue, cx);
            }
            return;
        }
        self.grab_window(window);
    }

    /// The place in the queue and the track of the row at `to`, which is on the list.
    fn head_row(&self, to: Spot) -> Option<(u64, String)> {
        let n = self.mini_player.head.list.get().0 + ((to.1 - LIST[1]) / ROW_H) as u64;
        self.queue.get(n).map(|id| (n, id))
    }

    /// Moves what the pointer holds in a drawer.
    pub(super) fn head_hold(&mut self, held: Part, (x, y): Spot, cx: &mut Context<'_, Self>) {
        match held {
            Part::Volume => {
                self.mini_player.dim_restore = None;
                self.set_volume((part(x - VOLUME[0], VOLUME[2], 2.0 * BALL) * 100.0).round() as u8);
                self.mini_player.flash_knob_value(Instant::now());
                self.invalidate(Dirty::Volume, cx);
            }
            Part::Preamp => {
                self.edit_eq(|cfg| cfg.preamp_db = preamp(part(x - PREAMP[0], PREAMP[2], 2.0 * BALL)));
                self.invalidate(Dirty::Fidelity, cx);
            }
            Part::Band(i) => {
                self.set_eq_band(i, gain(1.0 - part(y - FADERS[1], FADERS[3], 2.0 * BALL)));
                self.invalidate(Dirty::Fidelity, cx);
            }
            Part::Scroll => {
                let to = f64::from(part(y - TRACK[1], TRACK[3], THUMB));
                self.head_list_to((to * self.queue.len.saturating_sub(ROWS) as f64).round() as u64, cx);
            }
        }
    }

    fn head_list_to(&mut self, top: u64, cx: &mut Context<'_, Self>) {
        let list = &self.mini_player.head.list;
        list.set((top.min(self.queue.len.saturating_sub(ROWS)), list.get().1));
        self.invalidate(Dirty::Layer(LayerKind::MiniPlayer), cx);
    }

    /// The wheel moves the queue over its list, and the volume elsewhere.
    fn head_scroll(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<'_, Self>) {
        if self.mini_player.head.open && on(mirrored(LIST_WELL, width(self)), spot(Look::Head, ev.position)) {
            let head = &mut self.mini_player.head;
            head.wheel -= f32::from(ev.delta.pixel_delta(px(ROW_H * 3.0)).y) / ROW_H;
            let rows = head.wheel.trunc();
            head.wheel -= rows;
            let top = head.list.get().0.saturating_add_signed(rows as i64);
            return self.head_list_to(top, cx);
        }
        self.handle_mini_scroll(ev);
        self.invalidate(Dirty::Volume, cx);
    }

    fn head_key(&mut self, key: Key, cx: &mut Context<'_, Self>) {
        let top = self.mini_player.head.list.get().0;
        match key {
            Key::Play => self.toggle_play(),
            Key::Stop => self.stop_playback(),
            Key::Next => self.move_track(1, false),
            Key::Prev => self.move_track(-1, false),
            Key::Layout => self.switch_layout_from_menu(None, cx),
            Key::Settings => return self.run_shortcut("nav.settings", cx),
            Key::Time => self.mini_player.count_up ^= true,
            Key::Minimize => return cx.hide(),
            Key::Close => return cx.quit(),
            Key::Equalizer | Key::Queue | Key::LeftEar | Key::RightEar | Key::ShutLeft | Key::ShutRight => {
                let head = &mut self.mini_player.head;
                head.open ^= true;
                if head.open {
                    self.mini_player.head.shut_x = self.fit_mini_window(Anchor::Middle).map(|before| before.frame.x);
                } else {
                    let back = head.shut_x.take().map_or(Anchor::Middle, Anchor::At);
                    self.fit_mini_window(back);
                }
            }
            Key::Flat => self.edit_eq(|cfg| {
                cfg.preamp_db = 0.0;
                cfg.bands.iter_mut().for_each(|b| b.gain_db = 0.0);
            }),
            Key::Playing => return self.head_list_to(self.queue.slot.saturating_sub(ROWS / 2), cx),
            Key::Up => return self.head_list_to(top.saturating_sub(1), cx),
            Key::Down => return self.head_list_to(top + 1, cx),
        }
        self.invalidate(Dirty::All, cx);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::state::test_boot::{headless, settle, synthetic_track};
    use gpui::{AssetSource, Modifiers, TestAppContext, VisualTestContext};

    #[test]
    fn sliders_reach_both_ends_and_rest_in_the_middle() {
        assert_eq!([0.0, 0.5, 1.0].map(gain), [-RANGE_DB, 0.0, RANGE_DB]);
        assert_eq!([-20.0, 0.0, RANGE_DB].map(part_of), [0.0, 0.5, 1.0]);
        assert_eq!([0.0, 0.5, 1.0].map(preamp), [-PREAMP_DB, -12.0, 0.0]);
        assert_eq!([-5.0, 33.0, 99.0].map(|x| part(x, 66.0, 9.0)), [0.0, 0.5, 1.0]);
        let [x, _, w, _] = band(BANDS - 1);
        assert!(x + w <= FADERS[0] + FADERS[2] + 0.01, "every band is inside the area that takes the press");
    }

    #[test]
    fn speakers_jump_on_the_beat_even_when_the_music_is_always_loud() {
        // Loud all through, with a kick every 30 frames.
        let (mut level, mut kicks, mut rests) = (0.0, Vec::new(), Vec::new());
        for i in 0..300 {
            let (hit, next) = beat(if i % 30 < 3 { 1.0 } else { 0.7 }, level);
            level = next;
            if i >= 150 {
                if i % 30 < 3 { kicks.push(hit) } else { rests.push(hit) }
            }
        }
        let min = kicks.iter().copied().fold(1.0, f32::min);
        let max = rests.iter().copied().fold(0.0, f32::max);
        assert!(min > 0.7 && max < 0.4, "kicks from {min}, rests to {max}");
        assert_eq!(beat(0.0, 0.0).0, 0.0);
    }

    #[test]
    fn every_picture_is_there() {
        for file in [
            "head.png",
            "ear.png",
            "ear-open.png",
            "ear-right.png",
            "ear-right-open.png",
            "speaker.png",
            "speaker-right.png",
            "cone.png",
            "cone-right.png",
            "screen.png",
            "thumb.png",
            "swirl.svg",
            "rays.svg",
        ] {
            assert!(crate::assets::OrbisAssets.load(&format!("head/{file}")).unwrap().is_some(), "{file}");
        }
        for key in ["prev", "play", "pause", "stop", "next"] {
            assert!(crate::assets::OrbisAssets.load(&format!("head/key-{key}.svg")).unwrap().is_some(), "{key}");
        }
    }

    #[gpui::test]
    fn an_ear_opens_the_drawers_and_their_controls_work(cx: &mut TestAppContext) {
        let (window, core) = headless(cx);
        window
            .update(cx, |app, _, cx| {
                app.shell.workspace.layout = serde_json::from_slice(orbis_deck::shipped_bytes("layouts/head-amp.json").unwrap()).unwrap();
                app.invalidate(Dirty::All, cx);
            })
            .unwrap();
        settle(cx, &core);
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        let mut drag = |(x, y): Spot, to: Spot| {
            vcx.simulate_mouse_down(point(px(x), px(y)), MouseButton::Left, Modifiers::default());
            vcx.simulate_mouse_move(point(px(to.0), px(to.1)), MouseButton::Left, Modifiers::default());
            vcx.simulate_mouse_up(point(px(to.0), px(to.1)), MouseButton::Left, Modifiers::default());
        };
        window.update(cx, |app, _, _| assert_eq!((app.mini_player.look, app.mini_player.fitted), (Look::Head, (W, H)))).unwrap();
        drag((16.0, 185.0), (16.0, 185.0));
        settle(cx, &core);
        window.update(cx, |app, _, _| assert_eq!((app.mini_player.head.open, app.mini_player.fitted), (true, (W + 2.0 * DRAWER, H)))).unwrap();
        drag((PREAMP[0] + PREAMP[2] - BALL, PREAMP[1] + 6.0), (PREAMP[0] + PREAMP[2] / 2.0, PREAMP[1] + 6.0));
        settle(cx, &core);
        window.update(cx, |app, _, _| assert_eq!(app.session.dsp.preamp_db, -12.0)).unwrap();
        let [x, y, w, h] = band(2);
        drag((x + w / 2.0, y + h / 2.0), (x + w / 2.0, y));
        drag((VOLUME[0] + 5.0, VOLUME[1] + 6.0), (VOLUME[0] + VOLUME[2] / 2.0, VOLUME[1] + 6.0));
        settle(cx, &core);
        window
            .update(cx, |app, _, _| {
                assert_eq!((app.session.dsp.bands[2].gain_db, app.session.volume, app.mini_player.grab), (RANGE_DB, 50, None));
            })
            .unwrap();
        drag((220.0, 228.0), (220.0, 228.0));
        drag((16.0, 185.0), (16.0, 185.0));
        settle(cx, &core);
        window
            .update(cx, |app, _, _| assert_eq!((app.session.dsp.bands[2].gain_db, app.mini_player.head.open, app.mini_player.fitted), (0.0, false, (W, H))))
            .unwrap();
    }

    #[gpui::test]
    fn the_queue_drawer_scrolls_follows_and_finds_the_row_under_the_pointer(cx: &mut TestAppContext) {
        let (window, core) = headless(cx);
        let play = |slot: usize| {
            core.update(|s| {
                (s.queue_len, s.slot, s.current_track) = (30, slot, Some(synthetic_track(slot)));
                s.upcoming = (slot + 1..30).map(|i| format!("t{i:03}")).collect();
                s.queue_rev += 1;
            });
        };
        play(0);
        window
            .update(cx, |app, _, cx| {
                app.shell.workspace.layout = serde_json::from_slice(orbis_deck::shipped_bytes("layouts/head-amp.json").unwrap()).unwrap();
                app.mini_player.head.open = true;
                app.invalidate(Dirty::All, cx);
            })
            .unwrap();
        settle(cx, &core);
        let w = window.update(cx, |app, _, _| width(app)).unwrap();
        let top = |cx: &mut TestAppContext| window.update(cx, |app, _, _| app.mini_player.head.list.get().0).unwrap();
        window.update(cx, |app, _, cx| [Key::Down, Key::Down].into_iter().for_each(|k| app.head_key(k, cx))).unwrap();
        settle(cx, &core);
        assert_eq!(top(cx), 2);
        // The fourth row from the top; past the end of the queue there is none.
        let [x, y, ..] = mirrored(LIST, w);
        let row = |n: f32| (x + 20.0, y + n * ROW_H + 2.0);
        window
            .update(cx, |app, _, cx| {
                assert_eq!(app.head_row(row(3.0)), Some((5, "t005".into())));
                app.head_hold(Part::Scroll, (0.0, 999.0), cx);
                assert_eq!((app.head_row(row(7.0)), app.head_row(row(8.0))), (Some((29, "t029".into())), None));
            })
            .unwrap();
        settle(cx, &core);
        assert_eq!(top(cx), 22, "the list ends with the queue");
        play(15);
        settle(cx, &core);
        assert_eq!(top(cx), 11, "a new track brings its row into view");
    }
}
