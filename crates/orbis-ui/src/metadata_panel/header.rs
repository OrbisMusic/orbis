use super::chips::{DossierBadge, dossier_badge};
use super::*;
use crate::region_views::Dirty;

#[allow(clippy::too_many_arguments)]
pub(super) fn dossier_header(
    m: &AlbumMetadata,
    busy: bool,
    ai_ready: bool,
    ck_pick: String,
    ck_regen: String,
    loc: orbis_types::LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(icon_svg("sparkles", 14.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.album_dossier")))
                .child(
                    div()
                        .min_w(p.px(0.0))
                        .truncate()
                        .text_size(p.text(11.2))
                        .text_color(p.muted)
                        .child(format!("· {}", display_generator_label(&m.generated_by))),
                )
                .child(match dossier_badge(m) {
                    DossierBadge::Verified { confidence, source } => meta_chip(format!("✓ {} · {source}", t(loc, confidence.label_key())), true, p),
                    DossierBadge::AiAssisted { source } => meta_chip(format!("{} · {source}", t(loc, "meta.match_ai_assisted")), false, p),
                    DossierBadge::Unmatched => meta_chip(t(loc, "meta.unmatched"), false, p),
                    DossierBadge::Unknown => meta_chip(t(loc, "meta.sources_unknown"), false, p),
                })
                .when(m.pinned_release.is_some(), |el| el.child(meta_chip(format!("📌 {}", t(loc, "meta.pinned")), false, p))),
        )
        .child(
            div()
                .id("alb-meta-wrong-match")
                .flex_shrink_0()
                .cursor_pointer()
                .text_size(p.text(11.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .hover(|s| s.opacity(0.8))
                .child(t(loc, "meta.wrong_match"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_release_picker(ck_pick.clone(), cx);
                })),
        )
        .when(ai_ready || busy, |el| {
            el.child(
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
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg(if busy { "stop-fill" } else { "sparkles" }, 11.5 * p.m.zoom, p.accent))
                    .child(
                        div()
                            .text_size(p.text(11.2))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child(t(loc, if busy { "radio.stop" } else { "meta.regenerate" })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.engine_ui.meta.busy_albums.contains(&ck_regen) {
                            this.stop_album_metadata_ai(&ck_regen, cx);
                        } else {
                            this.generate_album_metadata_ai(ck_regen.clone(), cx);
                            this.invalidate_each(Dirty::meta(), cx);
                        }
                    })),
            )
        })
        .into_any_element()
}
