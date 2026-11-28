use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Styled, canvas, div, fill, point, px, size,
};

pub fn render_waveform_seekbar(
    wave_bars: Vec<u8>,
    progress: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let entity_wave = cx.entity().downgrade();
    let z = p.m.zoom;
    div()
        .id("wave-seek-hitbox")
        .flex_1()
        .h(p.px(21.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if let Some(b) = this.wave_bounds
                    && b.size.width > px(0.0)
                {
                    let ratio = (ev.position.x - b.origin.x) / b.size.width;
                    if ratio.is_finite() {
                        let rel_x = ratio.clamp(0.0, 1.0);
                        let dur = this.current_track().map(|t| t.duration).unwrap_or(0.0);
                        this.seek_to(f64::from(rel_x) * dur);
                        cx.notify();
                    }
                }
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = entity_wave.update(cx, |app, _| app.wave_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let cols = 96_usize;
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 2.0 || wave_bars.is_empty() {
                        return;
                    }
                    let max_v = f32::from(*wave_bars.iter().max().unwrap_or(&1).max(&1));
                    let step = w / cols as f32;
                    let bar_w = (step * 0.52).max(1.5 * z);
                    for i in 0..cols {
                        let sample_idx = (i * wave_bars.len()) / cols;
                        let norm = f32::from(wave_bars[sample_idx]) / max_v;
                        let bar_h = (norm.powf(1.25) * (h - 2.0 * z)).max(2.5 * z);
                        let x = f32::from(bounds.origin.x) + (i as f32 + 0.5) * step - bar_w * 0.5;
                        let y = f32::from(bounds.origin.y) + (h - bar_h) * 0.5;
                        let played = (i as f32 + 0.5) / (cols as f32) <= progress;
                        window.paint_quad(
                            fill(
                                Bounds {
                                    origin: point(px(x), px(y)),
                                    size: size(px(bar_w), px(bar_h)),
                                },
                                if played { p.accent } else { p.wave_idle },
                            )
                            .corner_radii(p.r(2.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

pub fn render_volume_bar(eff_vol: u8, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let entity_vol = cx.entity().downgrade();
    let z = p.m.zoom;
    div()
        .id("vol-hitbox")
        .w(p.px(78.0))
        .h(p.px(22.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if let Some(b) = this.vol_bounds
                    && b.size.width > px(0.0)
                {
                    let ratio = (ev.position.x - b.origin.x) / b.size.width;
                    if ratio.is_finite() {
                        let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u8;
                        this.set_volume(pct);
                        cx.notify();
                    }
                }
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = entity_vol.update(cx, |app, _| app.vol_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    let bar_h = 3.0 * z;
                    let y = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5
                        - bar_h * 0.5;
                    let x = f32::from(bounds.origin.x);
                    let fill_w = w * (f32::from(eff_vol) / 100.0);
                    window.paint_quad(
                        fill(
                            Bounds {
                                origin: point(px(x), px(y)),
                                size: size(px(w), px(bar_h)),
                            },
                            p.vol_track,
                        )
                        .corner_radii(p.r(2.0)),
                    );
                    window.paint_quad(
                        fill(
                            Bounds {
                                origin: point(px(x), px(y)),
                                size: size(px(fill_w), px(bar_h)),
                            },
                            p.accent,
                        )
                        .corner_radii(p.r(2.0)),
                    );
                },
            )
            .size_full(),
        )
        .into_any_element()
}
