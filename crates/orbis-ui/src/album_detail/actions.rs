use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_logic::AlbumGroup;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::Div;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, rgba,
};
use orbis_types::ListenLaterKind;

pub(super) fn render_action_row(
    app: &OrbisApp,
    grp: &AlbumGroup<'_>,
    album_ids: Vec<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let (loc, lead, z) = (app.session.locale, grp.lead, p.m.zoom);
    let album_ids_shuf = album_ids.clone();
    let (alb_play, alb_shuf) = (lead.album.clone(), lead.album.clone());
    let (lead_id_like, lead_id_pl) = (lead.id.clone(), lead.id.clone());
    let ai_curate_prompt = format!(
        "Curate a seamless acoustic continuation from album '{}' by {} (seed track_id='{}', genre='{}'). Use start_orbit_radio with enqueue_next so playback is not interrupted.",
        lead.album, lead.artist, lead.id, lead.genre
    );
    let liked = grp.tracks.iter().any(|t| app.session.liked.contains(&t.id));
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &grp.key);
    let (later_key, later_alb, later_art) =
        (grp.key.clone(), lead.album.clone(), lead.artist.clone());
    let cluster_key = lead.cluster_key();
    let cluster_key_ai = cluster_key.clone();
    let ai_meta_busy = app.engine_ui.meta.busy_albums.contains(&cluster_key);
    div()
        .mt(p.px(4.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .id("alb-detail-play")
                .h(p.px(38.0))
                .px(p.px(18.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg("play-fill", 13.5 * z, p.primary_ink))
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "modal.play_album")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_queue(album_ids.clone(), 0, alb_play.clone(), None);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-shuffle")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("shuffle", 13.5 * z, p.ink))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "genres.shuffle")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_shuffled_queue(album_ids_shuf.clone(), alb_shuf.clone(), None);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-like")
                .size(p.px(38.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .bg(if liked {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .border_color(if liked { p.accent } else { p.edge })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg(
                    if liked { "heart-fill" } else { "heart" },
                    15.0 * z,
                    if liked { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_id_like);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-later")
                .size(p.px(38.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .bg(if in_later {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .border_color(if in_later { p.accent } else { p.edge })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg(
                    "clock-check",
                    15.5 * z,
                    if in_later { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_album(&later_key, &later_alb, &later_art);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-pl")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("plus", 13.5 * z, p.ink))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "modal.add_to_playlist")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AddToPlaylist(lead_id_pl.clone()));
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-ai-curate")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("sparkles", 13.5 * z, p.accent))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child("AI Curate"),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ask_ai_with_prompt(ai_curate_prompt.clone(), true, cx);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("alb-detail-ai-meta")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("sparkles", 13.5 * z, p.accent))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(if ai_meta_busy {
                            "Generating..."
                        } else {
                            "AI Metadata"
                        }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.generate_album_metadata_ai(cluster_key_ai.clone(), cx);
                    cx.notify();
                })),
        )
}
