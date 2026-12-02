use super::edit_headspace;
use super::params::{HsParam, STAGE, TRACKS};
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba, Styled, canvas, div,
    fill, point, px, size,
};
use orbis_control::dsp::HeadModel;
use orbis_types::{HeadSpaceConfig, LocaleId};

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

pub(super) fn render_stage(cfg: HeadSpaceConfig, on: bool, model: HeadModel, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
                this.invalidate_each([Dirty::Fidelity, Dirty::Toast], cx);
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
