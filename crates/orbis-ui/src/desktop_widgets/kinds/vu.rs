//! Analog L/R VU: needle faces (Analog/Glass) or neon ladders (Neon).

use super::WidgetCtx;
use crate::desktop_widgets::skin::{MeterStyle, skin_tokens};
use gpui::{AnyElement, Bounds, FontWeight, IntoElement, ParentElement, Rgba, Styled, canvas, div, fill, point, px, rgb, size};

const MIN_DB: f32 = -60.0;
const MAX_DB: f32 = 3.0;
const SWING: f32 = 48.0;

/// Needle angle in degrees from vertical for a level in dB (clamped to the dial).
pub fn needle_deg(db: f32) -> f32 {
    let n = ((db.clamp(MIN_DB, MAX_DB) - MIN_DB) / (MAX_DB - MIN_DB)).powf(1.8);
    -SWING + 2.0 * SWING * n
}

/// One VU dial; `face` is the dial color, `needle` the pointer color.
pub fn dial(db: f32, label: &'static str, face: Rgba, ink: Rgba, needle: Rgba) -> AnyElement {
    div()
        .flex_1()
        .h_full()
        .relative()
        .rounded(px(8.0))
        .bg(face)
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |b, _, window, app| {
                    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                    let cx = f32::from(b.origin.x) + w * 0.5;
                    let cy = f32::from(b.origin.y) + h * 1.02;
                    let r = (h * 0.86).min(w * 0.62);
                    for i in 0..=12 {
                        let deg = -SWING + 2.0 * SWING * i as f32 / 12.0;
                        let a = (deg - 90.0).to_radians();
                        let (r0, r1) = (r * 0.86, r * if i % 3 == 0 { 0.97 } else { 0.93 });
                        let col = if i >= 10 { rgb(0xc0392b) } else { Rgba { a: 0.7, ..ink } };
                        for k in 0..3 {
                            let rr = r0 + (r1 - r0) * k as f32 / 2.0;
                            let (x, y) = (cx + a.cos() * rr, cy + a.sin() * rr);
                            window.paint_quad(fill(Bounds { origin: point(px(x - 0.8), px(y - 0.8)), size: size(px(1.6), px(1.6)) }, col));
                        }
                    }
                    let a = (needle_deg(db) - 90.0).to_radians();
                    crate::assets::paint_needle(window, app, point(px(cx), px(cy)), r * 0.98, a, needle);
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .bottom(px(5.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .text_size(px(9.0))
                .font_weight(FontWeight::BOLD)
                .text_color(Rgba { a: 0.75, ..ink })
                .child(label),
        )
        .into_any_element()
}

fn ladder(db: f32, label: &'static str, ink: Rgba) -> AnyElement {
    let lit = (((db.clamp(MIN_DB, MAX_DB) - MIN_DB) / (MAX_DB - MIN_DB)) * 16.0).round() as usize;
    div()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .child(div().flex_1().w_full().flex().flex_col_reverse().gap(px(2.0)).children((0..16).map(|i| {
            let col = match i {
                14.. => rgb(0xff4fd8),
                10.. => rgb(0x7b5cff),
                _ => rgb(0x7ef0ff),
            };
            div().flex_1().w_full().rounded(px(2.0)).bg(if i < lit { col } else { Rgba { a: 0.10, ..col } })
        })))
        .child(div().text_size(px(9.0)).text_color(ink).child(label))
        .into_any_element()
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let [l, r] = ctx.vu_db;
    let k = ctx.ink;
    let body = match skin_tokens(ctx.skin).meter {
        MeterStyle::NeonBars => div().size_full().flex().gap(px(10.0)).child(ladder(l, "L", k.subtle)).child(ladder(r, "R", k.subtle)),
        MeterStyle::Needle => div().size_full().flex().gap(px(6.0)).child(dial(l, "VU L", rgb(0xf4e7c5), rgb(0x2b2118), rgb(0x1a130d))).child(dial(
            r,
            "VU R",
            rgb(0xf4e7c5),
            rgb(0x2b2118),
            rgb(0x1a130d),
        )),
        MeterStyle::Bars => {
            let face = Rgba { a: if ctx.light { 0.55 } else { 0.10 }, ..rgb(0xffffff) };
            div().size_full().flex().gap(px(6.0)).child(dial(l, "L", face, k.ink, k.accent)).child(dial(r, "R", face, k.ink, k.accent))
        }
    };
    let vertical = ctx.h > ctx.w * 0.8;
    div()
        .size_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .when(vertical, |el| el.child(div().text_size(px(10.0)).text_color(k.subtle).font_weight(FontWeight::SEMIBOLD).child("VU")))
        .child(div().flex_1().min_h(px(0.0)).child(body))
        .into_any_element()
}

use gpui::prelude::FluentBuilder;
