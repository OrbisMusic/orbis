use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};

pub(super) fn render_empty_state(
    has_history: bool,
    p: Palette,
    app: &OrbisApp,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let title = t(
        loc,
        if has_history {
            "history.empty_filtered"
        } else {
            "history.empty_title"
        },
    );
    let btn_lbl = t(
        loc,
        if has_history {
            "tracks.clear_filters"
        } else {
            "favs.browse_tracks"
        },
    );
    div()
        .w_full()
        .py(p.px(64.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(10.0))
        .child(icon_svg("history", 30.0 * p.m.zoom, p.muted))
        .child(
            div()
                .text_size(p.text(15.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.ink)
                .child(title),
        )
        .when(!has_history, |el| {
            el.child(
                div()
                    .text_size(p.text(13.0))
                    .text_color(p.muted)
                    .child(t(loc, "history.empty_desc")),
            )
        })
        .child(
            div()
                .id("history-empty-cta")
                .mt(p.px(6.0))
                .h(p.px(34.0))
                .px(p.px(16.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_history {
                        this.history_view.clear_filter();
                    } else {
                        this.open_tracks();
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
