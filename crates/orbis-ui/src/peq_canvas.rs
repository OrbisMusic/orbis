use crate::theme::Palette;
use gpui::{AnyElement, Bounds, IntoElement, ParentElement, Rgba, Styled, canvas, div, fill, point, px, size};
use orbis_dsp::magnitude_response_curve;
use orbis_types::PeqBand;

/// Renders the real 64-bit Parametric EQ magnitude response curve (20 Hz -> 20 kHz, -15..+15 dB).
pub fn render_peq_canvas(bands: &[PeqBand], sample_rate: u32, p: Palette) -> AnyElement {
    let curve = magnitude_response_curve(bands, sample_rate, 96);
    let band_pts: Vec<(f32, f32, bool)> = bands
        .iter()
        .map(|b| (b.freq_hz as f32, b.gain_db as f32, b.enabled))
        .collect();
    let max_f = (sample_rate as f32 * 0.48).min(20_000.0).max(2_000.0);

    div()
        .w_full()
        .h(px(116.0))
        .rounded(px(10.0))
        .bg(p.canvas)
        .border_1()
        .border_color(p.edge)
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let x0 = f32::from(bounds.origin.x) + 8.0;
                    let y0 = f32::from(bounds.origin.y) + 8.0;
                    let w = (f32::from(bounds.size.width) - 16.0).max(4.0);
                    let h = (f32::from(bounds.size.height) - 16.0).max(4.0);
                    let mid_y = y0 + h * 0.5;

                    // 0 dB reference line + +/- 6 dB guides.
                    for &db in &[-6.0_f32, 0.0, 6.0] {
                        let gy = mid_y - (db / 15.0) * (h * 0.46);
                        let col = if db == 0.0 { p.badge_border } else { p.edge };
                        window.paint_quad(fill(
                            Bounds { origin: point(px(x0), px(gy)), size: size(px(w), px(1.0)) },
                            col,
                        ));
                    }

                    // Frequency response bars & glowing top crest.
                    let cols = curve.len().max(1);
                    let step = w / cols as f32;
                    let fill_col = Rgba { a: 0.22, ..p.accent };
                    for (i, &(_, db)) in curve.iter().enumerate() {
                        let clamped = db.clamp(-15.0, 15.0);
                        let cy = mid_y - (clamped / 15.0) * (h * 0.46);
                        let bx = x0 + i as f32 * step;
                        let top = cy.min(mid_y);
                        let bh = (cy - mid_y).abs().max(1.0);
                        window.paint_quad(fill(
                            Bounds { origin: point(px(bx), px(top)), size: size(px(step.max(1.5)), px(bh)) },
                            fill_col,
                        ));
                        window.paint_quad(
                            fill(
                                Bounds { origin: point(px(bx), px(cy - 1.2)), size: size(px(step.max(2.0)), px(2.4)) },
                                p.accent,
                            )
                            .corner_radii(px(1.0)),
                        );
                    }

                    // Active band markers positioned logarithmically.
                    let log_span = (max_f / 20.0).ln().max(1e-3);
                    for &(freq, gain, enabled) in &band_pts {
                        let t = ((freq.clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
                        let px_x = x0 + t * w;
                        let px_y = mid_y - (gain.clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
                        let col = if enabled { p.ink } else { p.muted };
                        window.paint_quad(
                            fill(
                                Bounds { origin: point(px(px_x - 3.5), px(px_y - 3.5)), size: size(px(7.0), px(7.0)) },
                                col,
                            )
                            .corner_radii(px(999.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
