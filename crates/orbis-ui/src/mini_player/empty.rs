use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_empty_mini(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let has_tracks = !app.tracks.is_empty();
    div()
        .w_full()
        .flex_1()
        .px(p.px(14.0))
        .pb(p.px(4.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .size(p.px(38.0))
                        .rounded(p.r(10.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("orbit", 20.0 * z, p.accent)),
                )
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.subtle)
                        .child(t(loc, "mini.nothing_playing")),
                ),
        )
        .child(
            div()
                .id("mini-empty-cta")
                .h(p.px(28.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.92))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg(
                    if has_tracks {
                        "play-fill"
                    } else {
                        "maximize-2"
                    },
                    11.5 * z,
                    p.primary_ink,
                ))
                .child(
                    div()
                        .text_size(p.text(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(
                            loc,
                            if has_tracks {
                                "queue.play_library"
                            } else {
                                "mini.return_full"
                            },
                        )),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_tracks {
                        let all: Vec<String> = this.tracks.iter().map(|tr| tr.id.clone()).collect();
                        this.start_queue(all, 0, "Your Shelf", None);
                    } else {
                        this.exit_mini_player();
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
