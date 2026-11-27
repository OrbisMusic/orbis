use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Rgba, Styled, canvas, div, fill, point, px, size,
};
use orbis_dsp::magnitude_response_curve;
use orbis_types::PeqBand;

/// Interactive 120Hz 64-bit Parametric EQ canvas (drag any band node to sweep freq & gain with `10ms` slewing).
pub fn render_peq_canvas(
    bands: &[PeqBand],
    sample_rate: u32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let curve = magnitude_response_curve(bands, sample_rate, 96);
    let band_pts: Vec<(f32, f32, bool)> = bands.iter().map(|b| (b.freq_hz as f32, b.gain_db as f32, b.enabled)).collect();
    let max_f = (sample_rate as f32 * 0.48).min(20_000.0).max(2_000.0);
    let view = cx.entity().downgrade();

    div()
        .id("peq-interactive-canvas")
        .w_full().h(px(124.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.edge)
        .overflow_hidden().cursor_pointer()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, cx| {
            this.begin_peq_drag(ev.position);
            cx.notify();
        }))
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = view.update(cx, |app, _| app.engine_ui.peq_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let x0 = f32::from(bounds.origin.x) + 8.0;
                    let y0 = f32::from(bounds.origin.y) + 8.0;
                    let w = (f32::from(bounds.size.width) - 16.0).max(4.0);
                    let h = (f32::from(bounds.size.height) - 16.0).max(4.0);
                    let mid_y = y0 + h * 0.5;

                    for &db in &[-6.0_f32, 0.0, 6.0] {
                        let gy = mid_y - (db / 15.0) * (h * 0.46);
                        let col = if db == 0.0 { p.badge_border } else { p.edge };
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
                            fill(Bounds { origin: point(px(bx), px(cy - 1.2)), size: size(px(step.max(2.0)), px(2.4)) }, p.accent)
                                .corner_radii(px(1.0)),
                        );
                    }

                    let log_span = (max_f / 20.0).ln().max(1e-3);
                    for &(freq, gain, enabled) in &band_pts {
                        let t = ((freq.clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
                        let px_x = x0 + t * w;
                        let px_y = mid_y - (gain.clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
                        let col = if enabled { p.ink } else { p.muted };
                        window.paint_quad(
                            fill(Bounds { origin: point(px(px_x - 4.5), px(px_y - 4.5)), size: size(px(9.0), px(9.0)) }, col)
                                .corner_radii(px(999.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

impl OrbisApp {
    pub fn begin_peq_drag(&mut self, pos: Point<Pixels>) {
        let Some(bounds) = self.engine_ui.peq_bounds else { return };
        let x0 = f32::from(bounds.origin.x) + 8.0;
        let y0 = f32::from(bounds.origin.y) + 8.0;
        let w = (f32::from(bounds.size.width) - 16.0).max(4.0);
        let h = (f32::from(bounds.size.height) - 16.0).max(4.0);
        let mid_y = y0 + h * 0.5;
        let max_f = (self.audio.device_rate as f32 * 0.48).min(20_000.0).max(2_000.0);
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
            self.engine_ui.peq_dragging_band = Some(idx);
            self.drag_peq_band_at(pos);
        }
    }

    pub fn drag_peq_band_at(&mut self, pos: Point<Pixels>) {
        let Some(idx) = self.engine_ui.peq_dragging_band else { return };
        let Some(bounds) = self.engine_ui.peq_bounds else { return };
        let x0 = f32::from(bounds.origin.x) + 8.0;
        let y0 = f32::from(bounds.origin.y) + 8.0;
        let w = (f32::from(bounds.size.width) - 16.0).max(4.0);
        let h = (f32::from(bounds.size.height) - 16.0).max(4.0);
        let mid_y = y0 + h * 0.5;
        let max_f = (self.audio.device_rate as f32 * 0.48).min(20_000.0).max(2_000.0);

        let tx = ((f32::from(pos.x) - x0) / w).clamp(0.0, 1.0);
        let freq = 20.0 * (max_f / 20.0).powf(tx);
        let gain = (((mid_y - f32::from(pos.y)) / (h * 0.46)) * 15.0).clamp(-15.0, 15.0);

        if let Some(band) = self.session.dsp.bands.get_mut(idx) {
            band.enabled = true;
            band.freq_hz = f64::from(freq).round().clamp(20.0, 20_000.0);
            band.gain_db = (f64::from(gain) * 2.0).round() / 2.0;
            self.session.dsp.preset_name = "Custom Matrix".into();
            self.sync_audio_dsp();
        }
    }
}
