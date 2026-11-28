use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(crate) fn render_empty_state(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    div()
        .py(p.px(48.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(12.0))
        .child(icon_svg("list-music", 32.0 * z, p.muted))
        .child(
            div()
                .text_size(p.text(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(t(loc, "queue.empty_title")),
        )
        .child(
            div()
                .text_size(p.text(13.0))
                .text_color(p.muted)
                .child(t(loc, "queue.empty_desc")),
        )
        .child(
            div()
                .mt(p.px(6.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("q-empty-play-all")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .child(icon_svg("play-fill", 13.5 * z, p.primary_ink))
                        .child(
                            div()
                                .text_size(p.text(12.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(loc, "queue.play_library")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let all: Vec<String> =
                                this.tracks.iter().map(|t| t.id.clone()).collect();
                            this.start_queue(all, 0, "Your Shelf", None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("q-empty-radio")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("radio", 14.0 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(12.8))
                                .text_color(p.ink)
                                .child(t(loc, "queue.start_radio")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_orbit_radio_batch(8);
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
