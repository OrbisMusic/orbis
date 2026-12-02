//! Live spectrum from the meter tap, or the track's static waveform with a moving playhead.

use super::WidgetCtx;
use crate::desktop_widgets::model::WidgetSkin;
use gpui::{
    AnyElement, Bounds, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, Styled, canvas, div, fill, point, px, rgb, size,
};

fn bar_color(skin: WidgetSkin, accent: Rgba, v: f32, x: f32) -> Rgba {
    match skin {
        WidgetSkin::Neon => {
            let (a, b) = (rgb(0x7ef0ff), rgb(0xff4fd8));
            Rgba { r: a.r + (b.r - a.r) * x, g: a.g + (b.g - a.g) * x, b: a.b + (b.b - a.b) * x, a: 1.0 }
        }
        WidgetSkin::Analog => {
            if v > 0.85 {
                rgb(0xc0392b)
            } else {
                rgb(0xe0a85a)
            }
        }
        WidgetSkin::Glass => Rgba { a: 0.55 + 0.45 * v, ..accent },
    }
}

fn render_spectrum(ctx: &WidgetCtx<'_>) -> AnyElement {
    let bins: Vec<u8> = ctx.meter.spectrum_64.clone();
    let (skin, accent) = (ctx.skin, ctx.ink.accent);
    let n = if ctx.w < 200.0 { 20 } else { 40 };
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let step = w / n as f32;
            let bw = (step * 0.62).max(2.0);
            let src = bins.len().max(1);
            for i in 0..n {
                let v = f32::from(*bins.get(i * src / n).unwrap_or(&0)) / 255.0;
                let bh = (v * h).max(3.0);
                let (bx, by) = (x0 + i as f32 * step + (step - bw) * 0.5, y0 + h - bh);
                let col = bar_color(skin, accent, v, i as f32 / n as f32);
                if skin == WidgetSkin::Neon {
                    window.paint_quad(
                        fill(Bounds { origin: point(px(bx - 2.0), px(by - 3.0)), size: size(px(bw + 4.0), px(bh + 3.0)) }, Rgba { a: 0.18, ..col })
                            .corner_radii(px(3.0)),
                    );
                }
                window.paint_quad(fill(Bounds { origin: point(px(bx), px(by)), size: size(px(bw), px(bh)) }, col).corner_radii(px(bw * 0.4)));
            }
        },
    )
    .size_full()
    .into_any_element()
}

pub fn render_waveform(ctx: &WidgetCtx<'_>) -> AnyElement {
    let Some(tr) = ctx.app.current_track() else { return div().into_any_element() };
    let wave = ctx.app.current_wave().to_vec();
    let dur = tr.duration;
    let progress = (ctx.app.audio.elapsed() / dur.max(0.1)).clamp(0.0, 1.0) as f32;
    let (played, idle) = (ctx.ink.accent, ctx.ink.track);
    let ink = ctx.ink.ink;
    let seek = ctx.handle.clone();
    div()
        .id("wf")
        .size_full()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
            let w = f32::from(window.viewport_size().width);
            let ratio = ((f32::from(ev.position.x) - 12.0) / (w - 24.0)).clamp(0.0, 1.0);
            seek.update(cx, |app, cx| {
                app.seek_to(f64::from(ratio) * dur);
                cx.notify();
            });
        })
        .child(
            canvas(
                |_, _, _| {},
                move |b, _, window, _| {
                    let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                    let n = wave.len().max(1);
                    let step = w / n as f32;
                    for (i, v) in wave.iter().enumerate() {
                        let bh = (f32::from(*v) / 255.0 * h).max(2.0);
                        let x = x0 + i as f32 * step;
                        let col = if (i as f32 / n as f32) < progress { played } else { idle };
                        window.paint_quad(fill(Bounds { origin: point(px(x), px(y0 + (h - bh) * 0.5)), size: size(px((step * 0.7).max(1.0)), px(bh)) }, col));
                    }
                    let hx = x0 + w * progress;
                    window.paint_quad(fill(Bounds { origin: point(px(hx - 1.0), px(y0)), size: size(px(2.0), px(h)) }, ink).corner_radii(px(1.0)));
                },
            )
            .size_full(),
        )
        .into_any_element()
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let waveform = ctx.opt("mode") == Some("waveform");
    div().size_full().p(px(12.0)).child(if waveform { render_waveform(ctx) } else { render_spectrum(ctx) }).into_any_element()
}
