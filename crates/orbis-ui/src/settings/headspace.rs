//! HeadSpace card: interactive speaker stage + precision sliders for the binaural crossfeed.

use super::{segment_btn, segment_group, toggle_switch};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba, SharedString,
    StatefulInteractiveElement, Styled, canvas, div, fill, point, prelude::*, px, size,
};
use orbis_control::enforce_safe_headroom;
use orbis_dsp::HeadModel;
use orbis_types::{DitherBits, DspConfig, HeadSpaceConfig, LocaleId, NoiseShaping, OrbisCommand};
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HsParam {
    Angle,
    Amount,
    Reflector,
    Treble,
    TrebleHz,
    Bass,
    BassHz,
    Low,
    Mid,
    High,
}

const PARAMS: usize = 10;

thread_local! {
    /// Last painted track bounds per slider, and the stage; written at prepaint, read by drags.
    static TRACKS: RefCell<[Option<Bounds<Pixels>>; PARAMS]> = const { RefCell::new([None; PARAMS]) };
    static STAGE: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
}

impl HsParam {
    fn idx(self) -> usize {
        self as usize
    }

    fn range(self) -> (f64, f64) {
        match self {
            Self::Angle => HeadSpaceConfig::ANGLE_RANGE,
            Self::Amount | Self::Reflector => (0.0, 1.0),
            Self::Low | Self::Mid | Self::High => (0.0, HeadSpaceConfig::BAND_MAX),
            Self::Treble | Self::Bass => (-HeadSpaceConfig::SHELF_DB, HeadSpaceConfig::SHELF_DB),
            Self::TrebleHz => (2_000.0, 16_000.0),
            Self::BassHz => (30.0, 300.0),
        }
    }

    fn is_log(self) -> bool {
        matches!(self, Self::TrebleHz | Self::BassHz)
    }
    fn is_bipolar(self) -> bool {
        matches!(self, Self::Treble | Self::Bass)
    }

    fn get(self, c: &HeadSpaceConfig) -> f64 {
        match self {
            Self::Angle => c.angle_deg,
            Self::Amount => c.amount,
            Self::Reflector => c.reflector,
            Self::Treble => c.treble_db,
            Self::TrebleHz => c.treble_hz,
            Self::Bass => c.bass_db,
            Self::BassHz => c.bass_hz,
            Self::Low => c.band_low,
            Self::Mid => c.band_mid,
            Self::High => c.band_high,
        }
    }

    fn set(self, c: &mut HeadSpaceConfig, v: f64) {
        let (lo, hi) = self.range();
        let v = v.clamp(lo, hi);
        let snapped = match self {
            Self::Angle => v.round(),
            Self::Treble | Self::Bass => (v * 10.0).round() / 10.0,
            Self::TrebleHz => (v / 100.0).round() * 100.0,
            Self::BassHz => v.round(),
            _ => (v * 100.0).round() / 100.0,
        };
        let slot = match self {
            Self::Angle => &mut c.angle_deg,
            Self::Amount => &mut c.amount,
            Self::Reflector => &mut c.reflector,
            Self::Treble => &mut c.treble_db,
            Self::TrebleHz => &mut c.treble_hz,
            Self::Bass => &mut c.bass_db,
            Self::BassHz => &mut c.bass_hz,
            Self::Low => &mut c.band_low,
            Self::Mid => &mut c.band_mid,
            Self::High => &mut c.band_high,
        };
        *slot = snapped;
    }

    fn label(self, loc: LocaleId) -> &'static str {
        t(
            loc,
            match self {
                Self::Angle => "hs.angle",
                Self::Amount => "hs.amount",
                Self::Reflector => "hs.reflector",
                Self::Treble => "hs.treble",
                Self::TrebleHz => "hs.freq",
                Self::Bass => "hs.bass",
                Self::BassHz => "hs.freq",
                Self::Low => "hs.low",
                Self::Mid => "hs.mid",
                Self::High => "hs.high",
            },
        )
    }

    fn format(self, v: f64) -> String {
        match self {
            Self::Angle => format!("{v:.0}°"),
            Self::Treble | Self::Bass => format!("{v:+.1} dB"),
            Self::TrebleHz => format!("{:.1} kHz", v / 1000.0),
            Self::BassHz => format!("{v:.0} Hz"),
            _ => format!("{:.0}%", v * 100.0),
        }
    }

    fn to_unit(self, v: f64) -> f32 {
        let (lo, hi) = self.range();
        let t = if self.is_log() { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
        t.clamp(0.0, 1.0) as f32
    }

    fn value_at(self, t: f32) -> f64 {
        let (lo, hi) = self.range();
        let t = f64::from(t.clamp(0.0, 1.0));
        if self.is_log() { lo * (hi / lo).powf(t) } else { lo + t * (hi - lo) }
    }
}

const PRESETS: [(&str, f64, f64, f64); 3] = [("hs.preset_near", 40.0, 0.6, 0.1), ("hs.preset_studio", 60.0, 0.7, 0.25), ("hs.preset_room", 90.0, 0.8, 0.5)];

/// Applies a HeadSpace edit live. `persist` is false mid-drag; the drag end persists once.
fn edit_headspace(app: &mut OrbisApp, persist: bool, f: impl FnOnce(&mut HeadSpaceConfig)) {
    let mut cfg: DspConfig = app.session.dsp.clone();
    f(&mut cfg.headspace);
    cfg.headspace = cfg.headspace.sanitized();
    if cfg.headspace == app.session.dsp.headspace {
        return;
    }
    if persist {
        app.apply_dsp_silent(cfg);
        return;
    }
    enforce_safe_headroom(&mut cfg);
    app.session.dsp = cfg.clone();
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge.send_async(OrbisCommand::ApplyDsp { config: cfg });
    } else {
        app.audio.apply_dsp_only(cfg);
    }
}

/// Stage geometry: (centre x, head centre y, head radius, speaker radius).
fn stage_geom(b: Bounds<Pixels>) -> (f32, f32, f32, f32) {
    let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
    let hy = y0 + h * 0.66;
    (x0 + w * 0.5, hy, (h * 0.10).clamp(14.0, 24.0), (h * 0.50).min(w * 0.36))
}

impl OrbisApp {
    pub fn drag_headspace_at(&mut self, pos: gpui::Point<Pixels>) {
        let Some((param, on_stage)) = self.engine_ui.hs_drag else { return };
        let (x, y) = (f32::from(pos.x), f32::from(pos.y));
        let value = if on_stage {
            let Some(b) = STAGE.with(|s| *s.borrow()) else { return };
            let (cx, hy, _, _) = stage_geom(b);
            // Speakers sit symmetrically: the pointer's azimuth from the head is half the spread.
            f64::from(2.0 * (x - cx).abs().atan2((hy - y).max(1.0)).to_degrees())
        } else {
            let Some(b) = TRACKS.with(|t| t.borrow()[param.idx()]) else { return };
            let tx = (x - f32::from(b.origin.x)) / f32::from(b.size.width).max(1.0);
            param.value_at(tx)
        };
        edit_headspace(self, false, |c| param.set(c, value));
    }
}

fn paint_dots(window: &mut gpui::Window, a: (f32, f32), b: (f32, f32), gap: f32, dot: f32, col: Rgba) {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let n = (len / gap).floor().max(1.0) as usize;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        window.paint_quad(fill(Bounds { origin: point(px(x - dot / 2.0), px(y - dot / 2.0)), size: size(px(dot), px(dot)) }, col).corner_radii(px(dot)));
    }
}

fn disc(window: &mut gpui::Window, c: (f32, f32), r: f32, col: Rgba) {
    window.paint_quad(fill(Bounds { origin: point(px(c.0 - r), px(c.1 - r)), size: size(px(2.0 * r), px(2.0 * r)) }, col).corner_radii(px(r)));
}

fn render_stage(cfg: HeadSpaceConfig, on: bool, model: HeadModel, loc: LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let accent = if on { p.accent } else { p.muted };
    let chip = |label: &str, value: String| {
        div()
            .px(p.px(8.0))
            .py(p.px(3.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .child(div().text_size(p.text(9.8)).text_color(p.muted).child(label.to_string()))
            .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(value))
    };
    let refl_db = if cfg.reflector > 0.005 { format!("{:.0} dB", 20.0 * (cfg.reflector * 0.5).log10()) } else { "off".into() };
    div()
        .id("hs-stage")
        .relative()
        .w_full()
        .h(p.px(236.0))
        .rounded(p.r(12.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .overflow_hidden()
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    edit_headspace(this, true, |c| c.angle_deg = HeadSpaceConfig::default().angle_deg);
                } else {
                    this.engine_ui.hs_drag = Some((HsParam::Angle, true));
                    this.drag_headspace_at(ev.position);
                }
                cx.notify();
            }),
        )
        .child(
            canvas(
                |bounds, _, _| STAGE.with(|s| *s.borrow_mut() = Some(bounds)),
                move |bounds, _, window, _| {
                    let (cxp, hy, hr, sr) = stage_geom(bounds);
                    let az = (cfg.angle_deg / 2.0).to_radians() as f32;
                    let spk = [(cxp - sr * az.sin(), hy - sr * az.cos()), (cxp + sr * az.sin(), hy - sr * az.cos())];
                    let ears = [(cxp - hr, hy), (cxp + hr, hy)];
                    // The "room": side walls a little outside the speakers.
                    let walls = [cxp - sr * 1.45, cxp + sr * 1.45];

                    // Room walls and the listening arc.
                    let wall_col = Rgba { a: 0.10 + 0.35 * cfg.reflector as f32, ..p.edge };
                    for &wx in &walls {
                        paint_dots(window, (wx, hy - sr * 1.05), (wx, hy + hr * 1.6), 7.0, 2.0, wall_col);
                    }
                    let arc_col = Rgba { a: 0.35, ..p.row_border };
                    for i in 0..=48 {
                        let a = (-90.0 + 180.0 * i as f32 / 48.0).to_radians();
                        disc(window, (cxp + sr * a.sin(), hy - sr * a.cos()), 0.9, arc_col);
                    }
                    // Angle wedge near the head.
                    let wedge = Rgba { a: 0.55, ..accent };
                    for i in 0..=24 {
                        let a = -az + 2.0 * az * i as f32 / 24.0;
                        disc(window, (cxp + hr * 2.1 * a.sin(), hy - hr * 2.1 * a.cos()), 1.1, wedge);
                    }

                    // Reflection paths: speaker -> side wall -> same-side ear.
                    if cfg.reflector > 0.005 {
                        let rc = Rgba { a: 0.12 + 0.45 * cfg.reflector as f32, ..p.warning };
                        for side in 0..2 {
                            let bounce = (walls[side], (spk[side].1 + hy) * 0.5);
                            paint_dots(window, spk[side], bounce, 9.0, 2.2, rc);
                            paint_dots(window, bounce, ears[side], 9.0, 2.2, rc);
                        }
                    }
                    // Crossfeed (far ear) then direct (near ear) paths.
                    let cross = Rgba { a: 0.10 + 0.75 * cfg.amount as f32, ..accent };
                    paint_dots(window, spk[0], ears[1], 6.0, 2.6, cross);
                    paint_dots(window, spk[1], ears[0], 6.0, 2.6, cross);
                    let direct = Rgba { a: 0.95, ..accent };
                    paint_dots(window, spk[0], ears[0], 4.0, 3.0, direct);
                    paint_dots(window, spk[1], ears[1], 4.0, 3.0, direct);

                    // Listener: head, nose, ears.
                    disc(window, (cxp, hy), hr + 1.5, p.edge);
                    disc(window, (cxp, hy), hr, p.raised);
                    disc(window, (cxp, hy - hr - 2.0), 3.2, p.edge);
                    for e in ears {
                        disc(window, e, 4.2, if on { p.ink } else { p.subtle });
                    }

                    // Speakers: halo + cabinet + cone.
                    for s in spk {
                        disc(window, s, 17.0, Rgba { a: 0.16, ..accent });
                        disc(window, s, 11.5, p.edge);
                        disc(window, s, 10.0, p.card);
                        disc(window, s, 4.5, accent);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top(p.px(10.0))
                .left(p.px(12.0))
                .flex()
                .flex_wrap()
                .gap(p.px(6.0))
                .child(chip(t(loc, "hs.itd"), format!("{:.0} µs", model.itd_us)))
                .child(chip(t(loc, "hs.shadow"), format!("{:.1} dB", model.shadow_db)))
                .child(chip(t(loc, "hs.refl"), refl_db)),
        )
        .child(div().absolute().top(p.px(10.0)).right(p.px(12.0)).text_size(p.text(10.0)).text_color(p.muted).child(t(loc, "hs.zero_latency")))
        .child(
            div().absolute().bottom(p.px(8.0)).left_0().right_0().flex().justify_center().child(
                div()
                    .px(p.px(10.0))
                    .py(p.px(3.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(if on { p.accent } else { p.edge })
                    .text_size(p.text(11.4))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { p.accent } else { p.subtle })
                    .child(tf(loc, "hs.spread", &[("deg", &format!("{:.0}", cfg.angle_deg))])),
            ),
        )
        .into_any_element()
}

fn slider(param: HsParam, cfg: &HeadSpaceConfig, loc: LocaleId, active: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let v = param.get(cfg);
    let u = param.to_unit(v);
    let origin: f32 = if param.is_bipolar() { 0.5 } else { 0.0 };
    let (lo, hi) = (origin.min(u), origin.max(u));
    let group: SharedString = format!("hs-sl-{}", param.idx()).into();
    let accent = if active { p.accent } else { p.subtle };
    let track = div()
        .id(("hs-track", param.idx()))
        .group(group.clone())
        .relative()
        .flex_1()
        .min_w(p.px(120.0))
        .h(p.px(24.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    let d = param.get(&HeadSpaceConfig::default());
                    edit_headspace(this, true, |c| param.set(c, d));
                } else {
                    this.engine_ui.hs_drag = Some((param, false));
                    this.drag_headspace_at(ev.position);
                }
                cx.notify();
            }),
        )
        .child(canvas(move |b, _, _| TRACKS.with(|t| t.borrow_mut()[param.idx()] = Some(b)), |_, _, _, _| {}).absolute().size_full())
        // Rail, fill, centre tick, thumb.
        .child(div().absolute().left_0().right_0().top(p.px(10.0)).h(p.px(4.0)).rounded(p.r(999.0)).bg(p.vol_track))
        .child(div().absolute().top(p.px(10.0)).h(p.px(4.0)).rounded(p.r(999.0)).bg(accent).left(gpui::relative(lo)).w(gpui::relative(hi - lo)))
        .when(param.is_bipolar(), |el| el.child(div().absolute().top(p.px(7.0)).h(p.px(10.0)).w(p.px(1.0)).left(gpui::relative(0.5)).bg(p.muted)))
        .child(
            div()
                .absolute()
                .top(p.px(5.0))
                .left(gpui::relative(u))
                .ml(p.px(-7.0))
                .size(p.px(14.0))
                .rounded(p.r(999.0))
                .bg(p.ink)
                .border(p.px(2.0))
                .border_color(accent)
                .group_hover(group, |s| s.border_color(p.ink).bg(accent)),
        );
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .py(p.px(3.0))
        .child(div().w(p.px(132.0)).flex_shrink_0().text_size(p.text(12.6)).text_color(p.ink).child(param.label(loc)))
        .child(track)
        .child(
            div()
                .w(p.px(72.0))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .text_size(p.text(12.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { p.ink } else { p.subtle })
                .child(param.format(v)),
        )
        .into_any_element()
}

fn group_title(title: &str, p: Palette) -> AnyElement {
    div().pt(p.px(6.0)).text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title.to_uppercase()).into_any_element()
}

pub(super) fn render_headspace_card(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let on = dsp.crossfeed_enabled;
    let cfg = dsp.headspace.sanitized();
    let model = HeadModel::from_config(&cfg);

    let toggle = toggle_switch(
        "hs-enable",
        on,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.crossfeed_enabled = !cfg.crossfeed_enabled;
            a.apply_dsp_silent(cfg);
        },
        cx,
    );

    let header = div()
        .w_full()
        .flex()
        .items_start()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "hs.title")))
                .child(div().mt(p.px(3.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "hs.desc"))),
        )
        .child(div().flex_shrink_0().child(toggle));

    let mut presets: Vec<AnyElement> = Vec::with_capacity(PRESETS.len() + 1);
    for (i, &(key, angle, amount, refl)) in PRESETS.iter().enumerate() {
        let active = (cfg.angle_deg - angle).abs() < 0.5 && (cfg.amount - amount).abs() < 0.005 && (cfg.reflector - refl).abs() < 0.005;
        presets.push(segment_btn(
            format!("hs-preset-{i}"),
            t(loc, key),
            active,
            p,
            move |a, _| {
                edit_headspace(a, true, |c| {
                    c.angle_deg = angle;
                    c.amount = amount;
                    c.reflector = refl;
                });
            },
            cx,
        ));
    }
    presets.push(segment_btn(
        "hs-reset",
        t(loc, "hs.reset"),
        false,
        p,
        |a, _| {
            edit_headspace(a, true, |c| *c = HeadSpaceConfig::default());
        },
        cx,
    ));

    let bands_open = app.engine_ui.hs_bands_open;
    let bands_toggle = div()
        .id("hs-bands-toggle")
        .pt(p.px(6.0))
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(10.6))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .hover(|s| s.text_color(p.ink))
        .child(if bands_open { "▾" } else { "▸" })
        .child(t(loc, "hs.sec_bands").to_uppercase())
        .on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.hs_bands_open = !this.engine_ui.hs_bands_open;
            cx.notify();
        }));

    let mut body = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(header)
        .child(render_stage(cfg, on, model, loc, p, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(segment_group(presets, p))
                .child(div().text_size(p.text(10.8)).text_color(p.muted).child(t(loc, "hs.hint"))),
        )
        .child(group_title(t(loc, "hs.sec_space"), p))
        .child(slider(HsParam::Angle, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Amount, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Reflector, &cfg, loc, on, p, cx))
        .child(group_title(t(loc, "hs.sec_tone"), p))
        .child(slider(HsParam::Treble, &cfg, loc, on, p, cx))
        .child(slider(HsParam::TrebleHz, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Bass, &cfg, loc, on, p, cx))
        .child(slider(HsParam::BassHz, &cfg, loc, on, p, cx))
        .child(bands_toggle);
    if bands_open {
        body = body
            .child(slider(HsParam::Low, &cfg, loc, on, p, cx))
            .child(slider(HsParam::Mid, &cfg, loc, on, p, cx))
            .child(slider(HsParam::High, &cfg, loc, on, p, cx))
            .child(div().text_size(p.text(10.8)).text_color(p.muted).child(t(loc, "hs.bands_hint")));
    }
    super::section_card(t(loc, "settings.sec.headspace"), vec![body.into_any_element()], p)
}

/// Pro Dither: (description, control). The description explains a high-rate shaping fallback.
pub(super) fn render_dither_control(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let d = dsp.dither;
    let set = |f: fn(&mut orbis_types::DitherConfig)| {
        move |a: &mut OrbisApp, _: &mut Context<OrbisApp>| {
            let mut cfg = a.session.dsp.clone();
            f(&mut cfg.dither);
            cfg.dither_24bit = true;
            a.apply_dsp_silent(cfg);
        }
    };
    let on = dsp.dither_24bit;
    let bits = segment_group(
        vec![
            segment_btn("dz-16", "16", on && d.bits == DitherBits::Bits16, p, set(|c| c.bits = DitherBits::Bits16), cx),
            segment_btn("dz-20", "20", on && d.bits == DitherBits::Bits20, p, set(|c| c.bits = DitherBits::Bits20), cx),
            segment_btn("dz-24", "24", on && d.bits == DitherBits::Bits24, p, set(|c| c.bits = DitherBits::Bits24), cx),
        ],
        p,
    );
    let shaping = segment_group(
        vec![
            segment_btn("dz-flat", t(loc, "dither.flat"), on && d.shaping == NoiseShaping::Off, p, set(|c| c.shaping = NoiseShaping::Off), cx),
            segment_btn("dz-light", t(loc, "dither.light"), on && d.shaping == NoiseShaping::Light, p, set(|c| c.shaping = NoiseShaping::Light), cx),
            segment_btn(
                "dz-psy",
                t(loc, "dither.psycho"),
                on && d.shaping == NoiseShaping::Psychoacoustic,
                p,
                set(|c| c.shaping = NoiseShaping::Psychoacoustic),
                cx,
            ),
        ],
        p,
    );
    let toggle = toggle_switch(
        "set-dither",
        on,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.dither_24bit = !cfg.dither_24bit;
            a.apply_dsp_silent(cfg);
        },
        cx,
    );
    let fallback = on && d.shaping == NoiseShaping::Psychoacoustic && app.audio.device_rate > 50_000;
    let desc =
        if fallback { format!("{} · {}", t(loc, "settings.dither_desc"), t(loc, "dither.fallback")) } else { t(loc, "settings.dither_desc").to_string() };
    let ctrl = div().flex().items_center().gap(p.px(8.0)).child(bits).child(shaping).child(toggle).into_any_element();
    (desc, ctrl)
}
