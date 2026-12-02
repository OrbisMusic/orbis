use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Rgba, Styled, canvas, div, fill,
    point, px, size,
};
use orbis_control::enforce_safe_headroom;
use orbis_control::dsp::magnitude_response_curve;
use orbis_types::{OrbisCommand, PeqBand};

const GRID_FREQS: [f32; 9] = [62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0];
const AXIS_LABELS: [&str; 6] = ["31 Hz", "125", "500", "2k", "8k", "16k"];

#[inline]
fn plot_metrics(bounds: Bounds<Pixels>, device_rate: u32) -> (f32, f32, f32, f32, f32, f32) {
    let x0 = f32::from(bounds.origin.x) + 10.0;
    let y0 = f32::from(bounds.origin.y) + 10.0;
    let w = (f32::from(bounds.size.width) - 20.0).max(4.0);
    let h = (f32::from(bounds.size.height) - 28.0).max(4.0);
    let mid_y = y0 + h * 0.5;
    let max_f = (device_rate as f32 * 0.48).clamp(2_000.0, 20_000.0);
    (x0, y0, w, h, mid_y, max_f)
}

/// Interactive 120Hz 64-bit Parametric EQ canvas (drag any of up to 10 nodes to sweep freq & gain with 10ms slewing).
pub fn render_peq_canvas(bands: &[PeqBand], selected_idx: usize, sample_rate: u32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let curve = magnitude_response_curve(bands, sample_rate, 128);
    let band_pts: Vec<(f32, f32, bool)> = bands.iter().map(|b| (b.freq_hz as f32, b.gain_db as f32, b.enabled)).collect();
    let view = cx.entity().downgrade();

    div()
        .id("peq-interactive-canvas")
        .relative()
        .w_full()
        .h(p.px(164.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .overflow_hidden()
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                this.begin_peq_drag(ev.position);
                this.invalidate_each(Dirty::peq(), cx);
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = view.update(cx, |app, _| app.engine_ui.peq_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let (x0, y0, w, h, mid_y, max_f) = plot_metrics(bounds, sample_rate);
                    let log_span = (max_f / 20.0).ln().max(1e-3);

                    for &f in &GRID_FREQS {
                        if f <= max_f {
                            let gx = x0 + ((f / 20.0).ln() / log_span).clamp(0.0, 1.0) * w;
                            window.paint_quad(fill(Bounds { origin: point(px(gx), px(y0)), size: size(px(1.0), px(h)) }, p.row_border));
                        }
                    }
                    for &db in &[-12.0_f32, -6.0, 0.0, 6.0, 12.0] {
                        let gy = mid_y - (db / 15.0) * (h * 0.46);
                        let col = if db == 0.0 { p.badge_border } else { p.row_border };
                        window.paint_quad(fill(Bounds { origin: point(px(x0), px(gy)), size: size(px(w), px(1.0)) }, col));
                    }

                    let cols = curve.len().max(1);
                    let step = w / cols as f32;
                    let fill_col = Rgba { a: 0.22, ..p.accent };
                    for (i, &(_, db)) in curve.iter().enumerate() {
                        let clamped = db.clamp(-15.0, 15.0);
                        let cy = mid_y - (clamped / 15.0) * (h * 0.46);
                        let bx = x0 + i as f32 * step;
                        let top = cy.min(mid_y);
                        let bh = (cy - mid_y).abs().max(1.0);
                        window.paint_quad(fill(Bounds { origin: point(px(bx), px(top)), size: size(px(step.max(1.5)), px(bh)) }, fill_col));
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx), px(cy - 1.2)), size: size(px(step.max(2.0)), px(2.4)) }, p.accent).corner_radii(p.px(1.0)),
                        );
                    }

                    for (i, &(freq, gain, enabled)) in band_pts.iter().enumerate() {
                        let t = ((freq.clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
                        let px_x = x0 + t * w;
                        let px_y = mid_y - (gain.clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
                        if i == selected_idx {
                            let halo = Rgba { a: 0.35, ..p.accent };
                            window.paint_quad(
                                fill(Bounds { origin: point(px(px_x - 8.5), px(px_y - 8.5)), size: size(px(17.0), px(17.0)) }, halo).corner_radii(p.px(999.0)),
                            );
                        }
                        let col = if i == selected_idx {
                            p.accent
                        } else if enabled {
                            p.ink
                        } else {
                            p.muted
                        };
                        window.paint_quad(
                            fill(Bounds { origin: point(px(px_x - 4.5), px(px_y - 4.5)), size: size(px(9.0), px(9.0)) }, col).corner_radii(p.px(999.0)),
                        );
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top(p.px(6.0))
                .left(p.px(8.0))
                .bottom(p.px(18.0))
                .flex()
                .flex_col()
                .justify_between()
                .text_size(p.text(9.5))
                .text_color(p.muted)
                .child("+12")
                .child("0 dB")
                .child("-12"),
        )
        .child(
            div()
                .absolute()
                .left(p.px(14.0))
                .right(p.px(12.0))
                .bottom(p.px(3.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(p.text(9.5))
                .text_color(p.muted)
                .children(AXIS_LABELS.into_iter().map(|lbl| div().child(lbl))),
        )
        .into_any_element()
}

impl OrbisApp {
    pub fn begin_peq_drag(&mut self, pos: Point<Pixels>) {
        let Some(bounds) = self.engine_ui.peq_bounds else { return };
        let (x0, _, w, h, mid_y, max_f) = plot_metrics(bounds, self.audio.device_rate);
        let log_span = (max_f / 20.0).ln().max(1e-3);
        let (mx, my) = (f32::from(pos.x), f32::from(pos.y));

        let mut best: Option<(usize, f32)> = None;
        for (i, b) in self.session.dsp.bands.iter().enumerate() {
            let t = (((b.freq_hz as f32).clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
            let bx = x0 + t * w;
            let by = mid_y - ((b.gain_db as f32).clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
            let dist = (mx - bx).hypot(my - by);
            if best.is_none_or(|(_, d)| dist < d) {
                best = Some((i, dist));
            }
        }
        if let Some((idx, _)) = best {
            self.engine_ui.peq_selected_band = idx;
            self.engine_ui.peq_dragging_band = Some(idx);
            self.drag_peq_band_at(pos);
        }
    }

    pub fn drag_peq_band_at(&mut self, pos: Point<Pixels>) {
        let Some(idx) = self.engine_ui.peq_dragging_band else { return };
        let Some(bounds) = self.engine_ui.peq_bounds else { return };
        let (x0, _, w, h, mid_y, max_f) = plot_metrics(bounds, self.audio.device_rate);
        let tx = ((f32::from(pos.x) - x0) / w).clamp(0.0, 1.0);
        let freq = 20.0 * (max_f / 20.0).powf(tx);
        let gain = (((mid_y - f32::from(pos.y)) / (h * 0.46)) * 15.0).clamp(-15.0, 15.0);

        let new_freq = f64::from(freq).round().clamp(20.0, 20_000.0);
        let new_gain = (f64::from(gain) * 2.0).round() / 2.0;
        if let Some(cur) = self.session.dsp.bands.get(idx)
            && cur.enabled
            && (cur.freq_hz - new_freq).abs() < 1e-6
            && (cur.gain_db - new_gain).abs() < 1e-6
        {
            return;
        }
        let mut cfg = self.session.dsp.clone();
        if let Some(band) = cfg.bands.get_mut(idx) {
            band.enabled = true;
            band.freq_hz = new_freq;
            band.gain_db = new_gain;
            cfg.preset_name = "Custom Matrix".into();
            enforce_safe_headroom(&mut cfg);
            if !cfg.is_identity() && self.is_dop_locked() {
                self.engine_ui.peq_dragging_band = None;
                self.toast_error(t(self.session.locale, "toast.dop_lock_dsp"));
                return;
            }
            self.session.dsp = cfg.clone();
            if self.remote_bridge.is_remote_client() {
                self.remote_bridge.send_async(OrbisCommand::ApplyDsp { config: cfg });
            } else {
                self.audio.apply_dsp_only(cfg);
            }
        }
    }
}
