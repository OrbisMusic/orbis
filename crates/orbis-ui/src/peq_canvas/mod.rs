mod drag;

use crate::state::OrbisApp;
use crate::theme::Palette;
use drag::plot_metrics;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, Styled, canvas, div, fill, point, px, size,
};
use orbis_dsp::magnitude_response_curve;
use orbis_types::PeqBand;

const GRID_FREQS: [f32; 9] = [
    62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];
const AXIS_LABELS: [&str; 6] = ["31 Hz", "125", "500", "2k", "8k", "16k"];

/// Interactive 120Hz 64-bit Parametric EQ canvas (drag any of up to 10 nodes to sweep freq & gain with 10ms slewing).
pub fn render_peq_canvas(
    bands: &[PeqBand],
    selected_idx: usize,
    sample_rate: u32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let curve = magnitude_response_curve(bands, sample_rate, 128);
    let band_pts: Vec<(f32, f32, bool)> = bands
        .iter()
        .map(|b| (b.freq_hz as f32, b.gain_db as f32, b.enabled))
        .collect();
    let view = cx.entity().downgrade();
    let z = p.m.zoom;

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
                cx.notify();
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = view.update(cx, |app, _| app.engine_ui.peq_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let (x0, y0, w, h, mid_y, max_f) = plot_metrics(bounds, sample_rate, z);
                    let log_span = (max_f / 20.0).ln().max(1e-3);
                    let line_w = (1.0 * z).max(1.0);

                    for &f in &GRID_FREQS {
                        if f <= max_f {
                            let gx = x0 + ((f / 20.0).ln() / log_span).clamp(0.0, 1.0) * w;
                            window.paint_quad(fill(
                                Bounds {
                                    origin: point(px(gx), px(y0)),
                                    size: size(px(line_w), px(h)),
                                },
                                p.row_border,
                            ));
                        }
                    }
                    for &db in &[-12.0_f32, -6.0, 0.0, 6.0, 12.0] {
                        let gy = mid_y - (db / 15.0) * (h * 0.46);
                        let col = if db == 0.0 {
                            p.badge_border
                        } else {
                            p.row_border
                        };
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(px(x0), px(gy)),
                                size: size(px(w), px(line_w)),
                            },
                            col,
                        ));
                    }

                    let cols = curve.len().max(1);
                    let step = w / cols as f32;
                    let fill_col = Rgba {
                        a: 0.22,
                        ..p.accent
                    };
                    for (i, &(_, db)) in curve.iter().enumerate() {
                        let clamped = db.clamp(-15.0, 15.0);
                        let cy = mid_y - (clamped / 15.0) * (h * 0.46);
                        let bx = x0 + i as f32 * step;
                        let top = cy.min(mid_y);
                        let bh = (cy - mid_y).abs().max(1.0 * z);
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(px(bx), px(top)),
                                size: size(px(step.max(1.5 * z)), px(bh)),
                            },
                            fill_col,
                        ));
                        window.paint_quad(
                            fill(
                                Bounds {
                                    origin: point(px(bx), px(cy - 1.2 * z)),
                                    size: size(px(step.max(2.0 * z)), px(2.4 * z)),
                                },
                                p.accent,
                            )
                            .corner_radii(p.r(1.0)),
                        );
                    }

                    for (i, &(freq, gain, enabled)) in band_pts.iter().enumerate() {
                        let t = ((freq.clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
                        let px_x = x0 + t * w;
                        let px_y = mid_y - (gain.clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
                        if i == selected_idx {
                            let halo = Rgba {
                                a: 0.35,
                                ..p.accent
                            };
                            window.paint_quad(
                                fill(
                                    Bounds {
                                        origin: point(px(px_x - 8.5 * z), px(px_y - 8.5 * z)),
                                        size: size(px(17.0 * z), px(17.0 * z)),
                                    },
                                    halo,
                                )
                                .corner_radii(p.r(999.0)),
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
                            fill(
                                Bounds {
                                    origin: point(px(px_x - 4.5 * z), px(px_y - 4.5 * z)),
                                    size: size(px(9.0 * z), px(9.0 * z)),
                                },
                                col,
                            )
                            .corner_radii(p.r(999.0)),
                        );
                    }
                },
            )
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
