use crate::theme::Palette;
use gpui::{AnyElement, Bounds, FontWeight, IntoElement, ParentElement, Rgba, Styled, canvas, div, fill, point, px, rgb, size};
use orbis_types::MeterTapSnapshot;

/// 120Hz native GPUI Metal VU + 64-bin Phosphor Spectrum canvas driven by lock-free `MeterTapSnapshot`.
pub fn render_spectrum_canvas(snap: MeterTapSnapshot, bins: usize, p: Palette) -> AnyElement {
    let show_bins = bins.clamp(8, 64);
    div()
        .w_full()
        .h(px(64.0))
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
                            rgb(0xf87171).into()
                        } else if val > 0.55 {
                            p.accent
                        } else {
                            Rgba { a: 0.72, ..p.accent }
                        };
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx), px(by)), size: size(px(bar_w), px(bh)) }, col)
                                .corner_radii(px(2.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

pub fn render_analog_vu_card(label: &str, snap: &MeterTapSnapshot, p: Palette) -> AnyElement {
    let meter_bar = |ch: &'static str, lin: f32, db: f32| {
        let frac = lin.sqrt().clamp(0.02, 1.0);
        div()
            .flex().items_center().gap(px(8.0))
            .child(div().w(px(14.0)).text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(p.muted).child(ch))
            .child(
                div().flex_1().h(px(10.0)).rounded(px(999.0)).bg(p.canvas).border_1().border_color(p.edge).overflow_hidden()
                    .child(div().h_full().w(gpui::relative(frac)).rounded(px(999.0)).bg(if lin > 0.92 { rgb(0xf87171).into() } else { p.accent })),
            )
            .child(div().w(px(52.0)).text_size(px(10.8)).text_color(p.subtle).child(format!("{db:+.1} dB")))
    };
    div()
        .w_full().p(px(12.0)).rounded(px(12.0)).bg(p.card).border_1().border_color(p.edge)
        .flex().flex_col().gap(px(7.0))
        .child(div().text_size(px(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label.to_string()))
        .child(meter_bar("L", snap.peak_linear[0], snap.peak_db[0]))
        .child(meter_bar("R", snap.peak_linear[1], snap.peak_db[1]))
        .into_any_element()
}
