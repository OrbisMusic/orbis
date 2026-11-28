pub use super::titlebar::render_mini_titlebar;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, Styled, canvas, div, fill, point, px, rgba, size,
};
use orbis_types::MeterTapSnapshot;

/// Subtle 4-bar live audio pulse tucked cleanly onto the bottom-right corner of the mini cover.
pub fn render_cover_pulse(snap: MeterTapSnapshot, p: Palette) -> AnyElement {
    let z = p.m.zoom;
    let bins = [2_usize, 8, 18, 32];
    div()
        .h(p.px(14.0))
        .w(p.px(22.0))
        .px(p.px(3.5))
        .py(p.px(3.0))
        .rounded(p.r(5.0))
        .bg(rgba(0x0a0a10c4))
        .border(p.bw())
        .border_color(rgba(0xffffff22))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                    let step = w / bins.len() as f32;
                    let bar_w = (step * 0.56).max(1.8 * z);
                    for (i, &idx) in bins.iter().enumerate() {
                        let val = f32::from(*snap.spectrum_64.get(idx).unwrap_or(&0)) / 255.0;
                        let bh = (val.sqrt() * h).clamp(2.0 * z, h);
                        let bx = x0 + i as f32 * step + (step - bar_w) * 0.5;
                        let by = y0 + (h - bh);
                        window.paint_quad(
                            fill(
                                Bounds {
                                    origin: point(px(bx), px(by)),
                                    size: size(px(bar_w), px(bh)),
                                },
                                p.accent,
                            )
                            .corner_radii(p.r(1.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Razor-thin edge-to-edge bottom progress filament with a 12px click+drag scrub hitbox.
pub fn render_progress_filament(
    progress: f32,
    dragging: bool,
    is_light: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let entity = cx.entity().downgrade();
    let track_bg = if is_light {
        rgba(0x00000012)
    } else {
        rgba(0xffffff14)
    };
    let glow_col = Rgba {
        a: if dragging { 0.55 } else { 0.34 },
        ..p.accent
    };
    div()
        .id("mini-edge-scrub")
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(p.px(12.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.wave_dragging = true;
                this.scrub_waveform_at(ev.position.x);
                cx.notify();
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = entity.update(cx, |app, _| app.wave_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    if w <= 2.0 {
                        return;
                    }
                    let x0 = f32::from(bounds.origin.x);
                    let bottom = f32::from(bounds.origin.y) + f32::from(bounds.size.height);
                    let bar_h = (if dragging { 5.0 } else { 3.0 }) * z;
                    let y = bottom - bar_h;
                    let fill_w = (w * progress.clamp(0.0, 1.0)).clamp(0.0, w);

                    window.paint_quad(fill(
                        Bounds {
                            origin: point(px(x0), px(y)),
                            size: size(px(w), px(bar_h)),
                        },
                        track_bg,
                    ));
                    if fill_w > 0.5 {
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(px(x0), px(y)),
                                size: size(px(fill_w), px(bar_h)),
                            },
                            p.accent,
                        ));
                        let tip_w = (if dragging { 14.0 } else { 10.0 }) * z;
                        let tip_x = (x0 + fill_w - tip_w * 0.5).clamp(x0, x0 + w - tip_w);
                        window.paint_quad(
                            fill(
                                Bounds {
                                    origin: point(px(tip_x), px(y - 1.5 * z)),
                                    size: size(px(tip_w), px(bar_h + 1.5 * z)),
                                },
                                glow_col,
                            )
                            .corner_radii(p.r(3.0)),
                        );
                        let dot_x = (x0 + fill_w - 2.0 * z).clamp(x0, x0 + w - 4.0 * z);
                        window.paint_quad(
                            fill(
                                Bounds {
                                    origin: point(px(dot_x), px(y - 0.5 * z)),
                                    size: size(px(4.0 * z), px(bar_h + 0.5 * z)),
                                },
                                p.ink,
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
