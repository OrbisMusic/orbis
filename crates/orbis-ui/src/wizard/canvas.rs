//! GPUI canvas background: Orbital Acoustic Field (radial glow, tilted orbital rings, harmonic ribbons).

use crate::theme::Palette;
use gpui::{AnyElement, Hsla, IntoElement, ParentElement, PathBuilder, Styled, canvas, div, fill, point, px, size};

fn with_alpha(c: gpui::Rgba, a: f32) -> Hsla {
    let mut h: Hsla = c.into();
    h.a = (h.a * a).clamp(0.0, 1.0);
    h
}

fn paint_glow_disc(cx: f32, cy: f32, r: f32, color: gpui::Rgba, peak_alpha: f32, window: &mut gpui::Window) {
    for (scale, mult) in [(1.0, 0.22), (0.68, 0.45), (0.38, 1.0)] {
        let rad = r * scale;
        let mut b = PathBuilder::fill();
        let steps = 36;
        for i in 0..=steps {
            let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
            let pt = point(px(cx + rad * ang.cos()), px(cy + rad * ang.sin()));
            if i == 0 {
                b.move_to(pt);
            } else {
                b.line_to(pt);
            }
        }
        b.close();
        if let Ok(path) = b.build() {
            window.paint_path(path, with_alpha(color, peak_alpha * mult));
        }
    }
}

fn paint_orbit_ring((cx, cy): (f32, f32), (rx, ry): (f32, f32), tilt: f32, phase: f32, color: gpui::Rgba, alpha: f32, window: &mut gpui::Window) {
    let (st, ct) = tilt.sin_cos();
    let mut b = PathBuilder::stroke(px(1.25));
    let steps = 72;
    for i in 0..=steps {
        let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let (lx, ly) = (rx * a.cos(), ry * a.sin());
        let pt = point(px(cx + lx * ct - ly * st), px(cy + lx * st + ly * ct));
        if i == 0 {
            b.move_to(pt);
        } else {
            b.line_to(pt);
        }
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, with_alpha(color, alpha));
    }
    let (lx, ly) = (rx * phase.cos(), ry * phase.sin());
    let (nx, ny) = (cx + lx * ct - ly * st, cy + lx * st + ly * ct);
    paint_glow_disc(nx, ny, 9.0, color, alpha * 1.4, window);
    window.paint_quad(fill(gpui::Bounds { origin: point(px(nx - 2.5), px(ny - 2.5)), size: size(px(5.0), px(5.0)) }, with_alpha(color, 0.92)));
}

fn paint_wave_ribbon(w: f32, base_y: f32, (amp, freq, phase): (f32, f32, f32), color: gpui::Rgba, alpha: f32, window: &mut gpui::Window) {
    let mut b = PathBuilder::stroke(px(1.5));
    let steps = 64;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = t * w;
        let env = (t * std::f32::consts::PI).sin().max(0.0).powf(0.75);
        let y = base_y + env * amp * (t * freq * std::f32::consts::TAU + phase).sin();
        let pt = point(px(x), px(y));
        if i == 0 {
            b.move_to(pt);
        } else {
            b.line_to(pt);
        }
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, with_alpha(color, alpha));
    }
}

pub fn render_orbital_canvas(anim_t: f32, step_idx: usize, p: Palette) -> AnyElement {
    let bg = p.canvas;
    let accent = p.accent;
    let accent2 = p.primary_btn;
    let ring_tint = p.edge;
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    window.paint_quad(fill(bounds, bg));
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    if !w.is_finite() || !h.is_finite() || w <= 1.0 || h <= 1.0 {
                        return;
                    }
                    let drift_x = (anim_t * 0.28 + step_idx as f32 * 0.7).sin() * w * 0.05;
                    let drift_y = (anim_t * 0.21).cos() * h * 0.04;
                    paint_glow_disc(w * 0.24 + drift_x, h * 0.22 + drift_y, w.min(h) * 0.46, accent, 0.14, window);
                    paint_glow_disc(w * 0.78 - drift_x, h * 0.72 - drift_y, w.min(h) * 0.42, accent2, 0.12, window);

                    let (ox, oy) = (w * 0.5, h * 0.48);
                    let r_base = w.min(h) * 0.36;
                    paint_orbit_ring((ox, oy), (r_base * 1.15, r_base * 0.48), -0.32, anim_t * 0.38, accent, 0.24, window);
                    paint_orbit_ring((ox, oy), (r_base * 0.88, r_base * 0.36), 0.28, -anim_t * 0.52 + 1.8, accent2, 0.20, window);
                    paint_orbit_ring((ox, oy), (r_base * 1.38, r_base * 0.62), -0.14, anim_t * 0.24 + 3.4, ring_tint, 0.32, window);

                    let wave_y = h * 0.84;
                    paint_wave_ribbon(w, wave_y, (18.0, 2.2, anim_t * 0.9), accent, 0.24, window);
                    paint_wave_ribbon(w, wave_y + 10.0, (14.0, 3.1, -anim_t * 0.65 + 1.2), accent2, 0.18, window);
                    paint_wave_ribbon(w, wave_y + 20.0, (10.0, 4.0, anim_t * 0.45 + 2.4), accent, 0.12, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}
