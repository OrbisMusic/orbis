use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::AlbumMetadata;

use super::lists::{
    dossier_credits, dossier_highlights, dossier_similar, dossier_specs, dossier_tag_chips,
};

pub(super) fn render_dossier_card(
    m: &AlbumMetadata,
    busy: bool,
    ck_regen: String,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let specs = dossier_specs(m, p);
    let tag_chips = dossier_tag_chips(m, p);
    let credits = dossier_credits(m, p);
    let highlights = dossier_highlights(m, p);
    let similar = dossier_similar(m, p, cx);

    div()
        .w_full()
        .p(p.px(18.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(icon_svg("sparkles", 14.0 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(11.4))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("ALBUM DOSSIER"),
                        )
                        .child(
                            div()
                                .text_size(p.text(11.2))
                                .text_color(p.muted)
                                .child(format!("· {}", m.generated_by)),
                        ),
                )
                .child(
                    div()
                        .id("alb-meta-regen")
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 11.5 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(11.2))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(if busy { "Generating..." } else { "Regenerate" }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_album_metadata_ai(ck_regen.clone(), cx);
                            cx.notify();
                        })),
                ),
        )
        .when(!m.review_summary.trim().is_empty(), |el| {
            el.child(
                div()
                    .text_size(p.text(13.2))
                    .line_height(p.text(20.5))
                    .text_color(p.ink)
                    .child(m.review_summary.clone()),
            )
        })
        .when(!specs.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(p.px(8.0))
                    .children(specs),
            )
        })
        .when(!tag_chips.is_empty(), |el| {
            el.child(div().flex().flex_wrap().gap(p.px(6.0)).children(tag_chips))
        })
        .when_some(
            m.production_notes
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string),
            |el, notes| {
                el.child(
                    div()
                        .p(p.px(12.0))
                        .rounded(p.r(10.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .flex_col()
                        .gap(p.px(4.0))
                        .child(
                            div()
                                .text_size(p.text(10.4))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("PRODUCTION & MASTERING"),
                        )
                        .child(
                            div()
                                .text_size(p.text(12.4))
                                .line_height(p.text(18.5))
                                .text_color(p.subtle)
                                .child(notes),
                        ),
                )
            },
        )
        .when(!highlights.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(
                        div()
                            .text_size(p.text(10.6))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("LISTENING HIGHLIGHTS"),
                    )
                    .children(highlights),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(
                        div()
                            .text_size(p.text(10.6))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("PERSONNEL & CREDITS"),
                    )
                    .child(div().flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .when(!similar.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(
                        div()
                            .text_size(p.text(10.6))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child("SIMILAR ARTISTS"),
                    )
                    .child(div().flex().flex_wrap().gap(p.px(6.0)).children(similar)),
            )
        })
        .into_any_element()
}
