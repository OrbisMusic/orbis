use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Rgba, StatefulInteractiveElement, Styled, WindowControlArea,
    canvas, div, fill, point, prelude::*, px, rgba, size,
};
use orbis_types::MeterTapSnapshot;

pub fn render_mini_titlebar(
    app: &OrbisApp,
    hud_label: Option<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let sticky = app.mini_player.sticky;
    let is_muted = app.session.muted || app.session.volume == 0;
    let sticky_border = if sticky { Rgba { a: 0.65, ..p.accent } } else { p.hairline };

    div()
        .id("mini-titlebar")
        .w_full().h(p.px(28.0)).pt(p.px(6.0)).pb(p.px(2.0)).pl(p.px(74.0)).pr(p.px(10.0)).flex_shrink_0()
        .flex().items_center().justify_between().gap(p.px(6.0))
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.exit_mini_player();
                    cx.stop_propagation();
                    cx.notify();
                }
            }),
        )
        // Center-left: calm drag zone that morphs into a crisp micro HUD when scrubbing/scrolling/pinning
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).h(p.px(20.0)).flex().items_center().gap(p.px(5.0))
                .when_some(hud_label, |el, text| {
                    el.child(
                        div()
                            .h(p.px(18.0)).px(p.px(7.0)).rounded(p.r(999.0))
                            .bg(p.active_glass).border(p.bw()).border_color(p.badge_border)
                            .flex().items_center()
                            .child(div().text_size(p.text(9.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).truncate().child(text)),
                    )
                })
                .when(is_muted, |el| {
                    el.child(
                        div()
                            .id("mini-muted-badge")
                            .h(p.px(18.0)).px(p.px(5.5)).rounded(p.r(999.0))
                            .bg(p.card_glass).border(p.bw()).border_color(p.hairline)
                            .flex().items_center().cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(icon_svg("volume-x", 10.5 * p.m.zoom, p.subtle))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_mini_mute();
                                cx.notify();
                            })),
                    )
                }),
        )
        // Right: Sticky Pin + Expand Full (exact vertical centerline with macOS traffic lights)
        .child(
            div()
                .flex_shrink_0().flex().items_center().gap(p.px(4.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("mini-sticky-btn")
                        .h(p.px(20.0)).px(p.px(7.5)).rounded(p.r(999.0))
                        .bg(if sticky { p.active_glass } else { rgba(0x00000000) })
                        .border(p.bw()).border_color(sticky_border)
                        .flex().items_center().gap(p.px(4.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.badge_border))
                        .child(icon_svg(if sticky { "pin-fill" } else { "pin" }, 10.5 * p.m.zoom, if sticky { p.accent } else { p.subtle }))
                        .child(
                            div()
                                .text_size(p.text(9.8))
                                .font_weight(if sticky { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                .text_color(if sticky { p.accent } else { p.subtle })
                                .child(t(loc, if sticky { "mini.pinned" } else { "mini.pin" })),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_mini_sticky();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("mini-expand-btn")
                        .size(p.px(20.0)).rounded(p.r(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("maximize-2", 11.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.exit_mini_player();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

/// Subtle 4-bar live audio pulse tucked cleanly onto the bottom-right corner of the mini cover.
pub fn render_cover_pulse(snap: MeterTapSnapshot, p: Palette) -> AnyElement {
    let bins = [2_usize, 8, 18, 32];
    div()
        .h(p.px(14.0)).w(p.px(22.0)).px(p.px(3.5)).py(p.px(3.0)).rounded(p.r(5.0))
        .bg(rgba(0x0a0a10c4)).border(p.bw()).border_color(rgba(0xffffff22))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                    let step = w / bins.len() as f32;
                    let bar_w = (step * 0.56).max(1.8);
                    for (i, &idx) in bins.iter().enumerate() {
                        let val = f32::from(*snap.spectrum_64.get(idx).unwrap_or(&0)) / 255.0;
                        let bh = (val.sqrt() * h).clamp(2.0, h);
                        let bx = x0 + i as f32 * step + (step - bar_w) * 0.5;
                        let by = y0 + (h - bh);
                        window.paint_quad(
                            fill(Bounds { origin: point(px(bx), px(by)), size: size(px(bar_w), px(bh)) }, p.accent)
                                .corner_radii(p.px(1.0)),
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
    let entity = cx.entity().downgrade();
    let track_bg = if is_light { rgba(0x00000012) } else { rgba(0xffffff14) };
    let glow_col = Rgba { a: if dragging { 0.55 } else { 0.34 }, ..p.accent };
    div()
        .id("mini-edge-scrub")
        .absolute().left_0().right_0().bottom_0().h(p.px(12.0))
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
                    if !w.is_finite() || w <= 14.0 { return; }
                    let x0 = f32::from(bounds.origin.x);
                    let bottom = f32::from(bounds.origin.y) + f32::from(bounds.size.height);
                    let bar_h = if dragging { 5.0 } else { 3.0 };
                    let y = bottom - bar_h;
                    let norm = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
                    let fill_w = (w * norm).clamp(0.0, w);

                    window.paint_quad(fill(Bounds { origin: point(px(x0), px(y)), size: size(px(w), px(bar_h)) }, track_bg));
                    if fill_w > 0.5 {
                        window.paint_quad(fill(Bounds { origin: point(px(x0), px(y)), size: size(px(fill_w), px(bar_h)) }, p.accent));
                        let tip_w = if dragging { 14.0 } else { 10.0 };
                        let tip_x = (x0 + fill_w - tip_w * 0.5).clamp(x0, (x0 + w - tip_w).max(x0));
                        window.paint_quad(
                            fill(Bounds { origin: point(px(tip_x), px(y - 1.5)), size: size(px(tip_w), px(bar_h + 1.5)) }, glow_col)
                                .corner_radii(p.px(3.0)),
                        );
                        let dot_x = (x0 + fill_w - 2.0).clamp(x0, (x0 + w - 4.0).max(x0));
                        window.paint_quad(
                            fill(Bounds { origin: point(px(dot_x), px(y - 0.5)), size: size(px(4.0), px(bar_h + 0.5)) }, p.ink)
                                .corner_radii(p.px(2.0)),
                        );
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
