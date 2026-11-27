use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, canvas, div, fill, point, px, rgb,
    rgba, size,
};
use orbis_types::MeterTapSnapshot;

pub fn render_mini_waveform(
    wave_bars: Vec<u8>,
    progress: f32,
    cols: usize,
    height_px: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let entity_wave = cx.entity().downgrade();
    let idle_col = Rgba { a: 0.45, ..p.wave_idle };
    div()
        .id("mini-wave-hitbox")
        .flex_1().h(px(height_px)).cursor_pointer()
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
                    let _ = entity_wave.update(cx, |app, _| app.wave_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    if w <= 2.0 || wave_bars.is_empty() {
                        return;
                    }
                    let count = cols.max(16);
                    let max_v = f32::from(*wave_bars.iter().max().unwrap_or(&1).max(&1));
                    let step = w / count as f32;
                    let bar_w = (step * 0.54).clamp(1.6, 3.0);
                    let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));

                    for i in 0..count {
                        let sample_idx = (i * wave_bars.len()) / count;
                        let norm = f32::from(wave_bars[sample_idx]) / max_v;
                        let bar_h = (norm.powf(1.2) * (h - 4.0)).max(2.5);
                        let x = x0 + (i as f32 + 0.5) * step - bar_w * 0.5;
                        let y = y0 + (h - bar_h) * 0.5;
                        let played = (i as f32 + 0.5) / (count as f32) <= progress;
                        window.paint_quad(
                            fill(
                                Bounds { origin: point(px(x), px(y)), size: size(px(bar_w), px(bar_h)) },
                                if played { p.accent } else { idle_col },
                            )
                            .corner_radii(px(1.5)),
                        );
                    }

                    let head_x = (x0 + w * progress.clamp(0.0, 1.0) - 1.0).clamp(x0, x0 + w - 2.0);
                    window.paint_quad(
                        fill(
                            Bounds { origin: point(px(head_x), px(y0 + 1.0)), size: size(px(2.0), px(h - 2.0)) },
                            p.ink,
                        )
                        .corner_radii(px(1.0)),
                    );
                },
            )
            .size_full(),
        )
        .into_any_element()
}

pub fn render_mini_volume(eff_vol: u8, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let entity_vol = cx.entity().downgrade();
    div()
        .flex_1().min_w(px(0.0)).flex().items_center().gap(px(6.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .id("mini-mute-btn")
                .size(px(24.0)).rounded(px(999.0)).flex_shrink_0()
                .flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(if eff_vol == 0 { "volume-x" } else { "volume-2" }, 14.0, p.subtle))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_mute();
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("mini-vol-hitbox")
                .flex_1().min_w(px(56.0)).h(px(22.0)).cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.vol_dragging = true;
                        this.scrub_volume_at(ev.position.x);
                        cx.notify();
                    }),
                )
                .child(
                    canvas(
                        move |bounds, _, cx| {
                            let _ = entity_vol.update(cx, |app, _| app.vol_bounds = Some(bounds));
                        },
                        move |bounds, _, window, _| {
                            let w = f32::from(bounds.size.width);
                            if w <= 4.0 {
                                return;
                            }
                            let x = f32::from(bounds.origin.x);
                            let mid_y = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                            let ratio = (f32::from(eff_vol) / 100.0).clamp(0.0, 1.0);
                            let fill_w = w * ratio;

                            window.paint_quad(
                                fill(Bounds { origin: point(px(x), px(mid_y - 1.75)), size: size(px(w), px(3.5)) }, p.vol_track)
                                    .corner_radii(px(2.0)),
                            );
                            window.paint_quad(
                                fill(Bounds { origin: point(px(x), px(mid_y - 1.75)), size: size(px(fill_w), px(3.5)) }, p.accent)
                                    .corner_radii(px(2.0)),
                            );
                            let thumb_x = (x + fill_w - 4.5).clamp(x, x + w - 9.0);
                            window.paint_quad(
                                fill(Bounds { origin: point(px(thumb_x), px(mid_y - 4.5)), size: size(px(9.0), px(9.0)) }, p.ink)
                                    .corner_radii(px(999.0)),
                            );
                        },
                    )
                    .size_full(),
                ),
        )
        .into_any_element()
}

pub fn render_micro_spectrum(snap: MeterTapSnapshot, is_playing: bool, p: Palette) -> AnyElement {
    let bins = 10_usize;
    div()
        .h(px(22.0)).w(px(58.0)).px(px(6.0)).py(px(4.0)).rounded(px(999.0))
        .bg(rgba(0x0b0b11aa)).border_1().border_color(rgba(0xffffff22))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                    let step = w / bins as f32;
                    let bar_w = (step * 0.56).max(2.0);
                    let src_len = snap.spectrum_64.len().max(1);
                    for i in 0..bins {
                        let val = if is_playing {
                            f32::from(*snap.spectrum_64.get((i * src_len) / bins).unwrap_or(&0)) / 255.0
                        } else {
                            0.12
                        };
                        let bh = (val * h).clamp(2.2, h);
                        let bx = x0 + i as f32 * step + (step - bar_w) * 0.5;
                        let by = y0 + (h - bh);
                        let col = if !is_playing {
                            rgba(0xffffff66)
                        } else if val > 0.85 {
                            rgb(0xf87171).into()
                        } else {
                            p.accent
                        };
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx), px(by)), size: size(px(bar_w), px(bh)) }, col)
                                .corner_radii(px(1.5)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
