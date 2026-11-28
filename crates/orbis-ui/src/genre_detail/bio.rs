use crate::assets::icon_svg;
use crate::genre_catalog::lookup_genre_meta;
use crate::i18n::tf;
use crate::library_logic::GenreGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::*,
};

use gpui::Div;

pub(super) fn render_bio_block(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let has_tracks = !group.tracks.is_empty();
    let genre_meta = lookup_genre_meta(&group.name);
    let summary = genre_meta
        .map(|m| m.summary.to_string())
        .unwrap_or_else(|| tf(loc, "genres.fallback_bio", &[("name", &group.name)]));
    let detail = genre_meta.map(|m| m.detail);
    let traits = genre_meta.map(|m| m.traits).unwrap_or(&[]);
    let expanded = !has_tracks || app.genre_bio_expanded;

    div()
        .w_full()
        .max_w(p.px(860.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .text_size(p.text(13.8))
                .text_color(p.subtle)
                .child(summary),
        )
        .when(expanded, |el| {
            el.when_some(detail, |el, txt| {
                el.child(div().text_size(p.text(13.5)).text_color(p.muted).child(txt))
            })
            .when(!traits.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(p.px(8.0))
                        .children(traits.iter().map(|tag| {
                            div()
                                .px(p.px(10.0))
                                .py(p.px(4.0))
                                .rounded(p.r(999.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .text_size(p.text(11.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(*tag)
                        })),
                )
            })
        })
        .when(has_tracks && detail.is_some(), |el| {
            el.child(
                div().w_full().flex().justify_center().child(
                    div()
                        .id("genre-bio-toggle")
                        .size(p.px(28.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            if expanded {
                                "chevron-up"
                            } else {
                                "chevron-down"
                            },
                            15.0 * z,
                            p.muted,
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.genre_bio_expanded = !this.genre_bio_expanded;
                            cx.notify();
                        })),
                ),
            )
        })
}
