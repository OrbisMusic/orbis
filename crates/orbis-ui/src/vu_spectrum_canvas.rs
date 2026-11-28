use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, FontWeight, IntoElement, ParentElement, Path, Rgba, Styled, canvas, div,
    fill, point, px, rgb, size,
};
use orbis_types::MeterTapSnapshot;
use std::f32::consts::PI;

/// 120Hz native GPUI Metal 64-bin Phosphor Spectrum canvas driven by lock-free `MeterTapSnapshot`.
pub fn render_spectrum_canvas(snap: MeterTapSnapshot, bins: usize, p: Palette) -> AnyElement {
    let show_bins = bins.clamp(8, 64);
    div()
        .w_full()
        .h(p.px(64.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let x0 = f32::from(bounds.origin.x) + 8.0;
                    let y0 = f32::from(bounds.origin.y) + 6.0;
                    let w = (f32::from(bounds.size.width) - 16.0).max(4.0);
                    let h = (f32::from(bounds.size.height) - 12.0).max(4.0);
                    let step = w / show_bins as f32;
                    let bar_w = (step * 0.65).max(2.0);
                    let src_len = snap.spectrum_64.len().max(1);
                    for i in 0..show_bins {
                        let idx = (i * src_len) / show_bins;
                        let val = f32::from(*snap.spectrum_64.get(idx).unwrap_or(&0)) / 255.0;
                        let bh = (val * h).max(2.0);
                        let bx = x0 + i as f32 * step + (step - bar_w) * 0.5;
                        let by = y0 + (h - bh);
                        let col = if val > 0.85 {
                            rgb(0xf87171)
                        } else if val > 0.55 {
                            p.accent
                        } else {
                            Rgba { a: 0.72, ..p.accent }
                        };
                        // Subtle phosphor halo behind active bar crest.
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx - 1.0), px(by - 2.0)), size: size(px(bar_w + 2.0), px(bh + 2.0)) }, Rgba { a: 0.14, ..col })
                                .corner_radii(p.px(3.0)),
                        );
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx), px(by)), size: size(px(bar_w), px(bh)) }, col)
                                .corner_radii(p.px(2.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// 120Hz Ballistic Analog VU Needle Meter Card (dual pivoted L/R needles + `-20..+3 dB` arc scale).
pub fn render_analog_vu_card(label: &str, snap: &MeterTapSnapshot, p: Palette) -> AnyElement {
    let needle_dial = |ch: &'static str, lin: f32, db: f32| {
        let norm = lin.sqrt().clamp(0.0, 1.0);
        div()
            .flex_1().h(p.px(86.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.edge).overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width).max(20.0);
                        let h = f32::from(bounds.size.height).max(20.0);
                        let cx = f32::from(bounds.origin.x) + w * 0.5;
                        let cy = f32::from(bounds.origin.y) + h * 0.94;
                        let radius = (w * 0.44).min(h * 0.82);

                        // Scale arc ticks (-20 dB .. +3 dB; last 4 ticks in red overload zone).
                        for i in 0..=16 {
                            let frac = i as f32 / 16.0;
                            let ang = -PI * 0.78 + frac * (PI * 0.56);
                            let r0 = radius * 0.82;
                            let r1 = radius * 0.96;
                            let tx = cx + ang.cos() * (r0 + r1) * 0.5;
                            let ty = cy + ang.sin() * (r0 + r1) * 0.5;
                            let col = if i >= 13 { rgb(0xf87171) } else { p.muted };
                            window.paint_quad(fill(Bounds { origin: point(px(tx - 1.2), px(ty - 1.2)), size: size(px(2.4), px(2.4)) }, col));
                        }

                        // Ballistic needle drawn as a tapered vector triangle from pivot to scale arc.
                        let ang = -PI * 0.78 + norm * (PI * 0.56);
                        let tip = point(px(cx + ang.cos() * radius * 0.92), px(cy + ang.sin() * radius * 0.92));
                        let perp_x = -ang.sin() * 1.8;
                        let perp_y = ang.cos() * 1.8;
                        let base_a = point(px(cx + perp_x), px(cy + perp_y));
                        let base_b = point(px(cx - perp_x), px(cy - perp_y));
                        let s = point(0.0, 1.0);
                        let mut needle = Path::new(base_a);
                        needle.push_triangle((base_a, base_b, tip), (s, s, s));
                        let needle_col = if norm > 0.86 { rgb(0xf87171) } else { p.accent };
                        window.paint_path(needle, needle_col);
                        window.paint_quad(
                            fill(Bounds { origin: point(px(cx - 4.0), px(cy - 4.0)), size: size(px(8.0), px(8.0)) }, p.ink)
                                .corner_radii(p.px(999.0)),
                        );
                    },
                )
                .size_full(),
            )
            .child(
                div()
                    .absolute().bottom(p.px(5.0)).left(p.px(10.0)).right(p.px(10.0))
                    .flex().items_center().justify_between()
                    .child(div().text_size(p.text(10.0)).font_weight(FontWeight::BOLD).text_color(p.muted).child(format!("VU {ch}")))
                    .child(div().text_size(p.text(10.0)).text_color(p.subtle).child(format!("{db:+.1} dB"))),
            )
    };

    div()
        .w_full().p(p.px(12.0)).rounded(p.r(12.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex().flex_col().gap(p.px(8.0))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(format!("{label} · BALLISTIC ANALOG VU")))
        .child(div().flex().gap(p.px(10.0)).child(needle_dial("L", snap.peak_linear[0], snap.peak_db[0])).child(needle_dial("R", snap.peak_linear[1], snap.peak_db[1])))
        .into_any_element()
}

/// Retro Phosphor LCD telemetry strip for `ShaderMode::RetroLcd` decks.
pub fn render_retro_lcd_strip(app: &OrbisApp, snap: &MeterTapSnapshot, p: Palette) -> AnyElement {
    let title = app.current_track().map(|t| t.title.as_str()).unwrap_or("IDLE");
    let rate = format!("{:.1}kHz", f64::from(app.audio.device_rate) / 1000.0);
    div()
        .w_full().px(p.px(14.0)).py(p.px(10.0)).rounded(p.r(8.0)).bg(p.canvas).border(p.bw()).border_color(p.accent)
        .flex().items_center().justify_between().gap(p.px(12.0))
        .child(div().text_size(p.text(12.0)).font_weight(FontWeight::BOLD).text_color(p.accent).truncate().child(format!("LCD // {title}")))
        .child(div().text_size(p.text(11.2)).text_color(p.ink).child(format!("{rate} · L {:+.1} / R {:+.1} dB", snap.peak_db[0], snap.peak_db[1])))
        .into_any_element()
}
