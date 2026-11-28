mod toolbar;
use super::popover::render_play_menu_popover;
use super::state::TracksPopover;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Rgba, StatefulInteractiveElement, Styled, div, prelude::*,
};
pub use toolbar::render_tracks_toolbar;

pub fn render_tracks_header(
    app: &OrbisApp,
    visible_count: usize,
    total_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let (vis_s, tot_s) = (visible_count.to_string(), total_count.to_string());
    let count_label = if visible_count == total_count {
        tf(loc, "modal.tracks_count", &[("n", &tot_s)])
    } else {
        tf(
            loc,
            "tracks.filtered_count",
            &[("shown", &vis_s), ("total", &tot_s)],
        )
    };
    let menu_open = app.tracks_view.popover == Some(TracksPopover::PlayMenu);

    let z = p.m.zoom;
    let split_play = div()
        .relative()
        .child(
            div()
                .h(p.px(38.0))
                .rounded(p.r(999.0))
                .overflow_hidden()
                .bg(p.primary_btn)
                .opacity(if visible_count > 0 { 1.0 } else { 0.45 })
                .flex()
                .items_center()
                .child(
                    div()
                        .id("tracks-play-now")
                        .h_full()
                        .pl(p.px(18.0))
                        .pr(p.px(14.0))
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .child(icon_svg("play-fill", 13.0 * z, p.primary_ink))
                        .child(
                            div()
                                .text_size(p.text(13.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.primary_ink)
                                .child(t(loc, "hero.play")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tracks_view.close_popovers();
                            this.tracks_view.active_search = None;
                            this.play_tracks_view(false);
                            cx.notify();
                        })),
                )
                .child(div().w(p.px(1.0)).h(p.px(20.0)).bg(Rgba {
                    a: 0.25,
                    ..p.primary_ink
                }))
                .child(
                    div()
                        .id("tracks-play-menu-btn")
                        .w(p.px(34.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(menu_open, |el| {
                            el.bg(Rgba {
                                a: 0.14,
                                ..p.primary_ink
                            })
                        })
                        .hover(|s| {
                            s.bg(Rgba {
                                a: 0.12,
                                ..p.primary_ink
                            })
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg("chevron-down", 14.0 * z, p.primary_ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.active_search = None;
                            this.tracks_view.toggle_popover(TracksPopover::PlayMenu);
                            cx.notify();
                        })),
                ),
        )
        .when(menu_open, |el| {
            el.child(render_play_menu_popover(app, p, cx))
        });

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(12.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_end()
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .line_height(p.text(36.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "tracks.title")),
                )
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .line_height(p.text(36.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent)
                        .child("."),
                )
                .child(
                    div()
                        .ml(p.px(12.0))
                        .pb(p.px(4.5))
                        .text_size(p.text(13.5))
                        .line_height(p.text(16.0))
                        .text_color(p.muted)
                        .child(count_label),
                ),
        )
        .child(split_play)
        .into_any_element()
}
