use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub fn render_empty_state(
    has_tracks: bool,
    p: Palette,
    app: &OrbisApp,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let msg = t(
        loc,
        if has_tracks {
            "tracks.empty_filtered"
        } else {
            "tracks.empty_library"
        },
    );
    let btn_lbl = t(
        loc,
        if has_tracks {
            "tracks.clear_filters"
        } else {
            "nav.import_music"
        },
    );

    div()
        .w_full()
        .py(p.px(56.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(icon_svg("music-2", 28.0 * p.m.zoom, p.muted))
        .child(
            div()
                .text_size(p.text(14.0))
                .text_color(p.subtle)
                .child(msg),
        )
        .child(
            div()
                .id("tracks-empty-cta")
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
                    if has_tracks {
                        this.tracks_view.clear_filters();
                    } else {
                        this.import_default_music_folder(cx);
                    }
                    cx.notify();
                })),
        )
        .into_any_element()
}
