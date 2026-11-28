use crate::assets::{icon_svg, render_spinner};
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_logic::AlbumGroup;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{ListenLaterKind, OrbisCommand, format_clock};

pub fn render_album_detail(app: &OrbisApp, grp: &AlbumGroup<'_>, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let lead = grp.lead;
    let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let album_ids_shuf = album_ids.clone();
    let graph_section = crate::graph_credits_panel::render_album_graph_section(app, &lead.artist, &lead.album, &album_ids, p, cx);
    let (alb_play, alb_shuf) = (lead.album.clone(), lead.album.clone());
    let lead_id_like = lead.id.clone();
    let lead_id_pl = lead.id.clone();
    let ai_curate_prompt = format!(
        "Curate a seamless acoustic continuation from album '{}' by {} (seed track_id='{}', genre='{}'). Use start_orbit_radio with enqueue_next so playback is not interrupted.",
        lead.album, lead.artist, lead.id, lead.genre
    );
    let liked = grp.tracks.iter().any(|t| app.session.liked.contains(&t.id));
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &grp.key);
    let (later_key, later_alb, later_art) = (grp.key.clone(), lead.album.clone(), lead.artist.clone());
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let tr_n = grp.tracks.len().to_string();
    let artist_link_name = lead.artist.clone();
    let meta_rest = format!(
        "· {} · {} · {}",
        lead.genre,
        tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
        format_clock(total_secs)
    );
    let spec_pill = format!(
        "{} · {}-bit / {:.1} kHz",
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0
    );
    let cluster_key = lead.cluster_key();
    let cluster_key_ai = cluster_key.clone();
    let ai_meta_busy = app.engine_ui.meta.busy_albums.contains(&cluster_key);
    let ai_meta_section = crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);
    let editions = app.engine_ui.ipc_cache.borrow_mut().album_editions(&app.audio, &cluster_key);
    let edition_pills: Vec<AnyElement> = editions
        .into_iter()
        .enumerate()
        .map(|(i, ed)| {
            let ck = ed.cluster_key.clone();
            let lbl = ed.edition_label.clone();
            let dr = ed.avg_dr.or(ed.avg_lra).map(|v| format!(" · DR{:.0}", v)).unwrap_or_default();
            div()
                .id(("alb-ed", i))
                .px(p.px(9.0)).py(p.px(3.0)).rounded(p.r(999.0))
                .bg(if ed.preferred { p.active_bg } else { p.canvas })
                .border(p.bw()).border_color(if ed.preferred { p.accent } else { p.edge })
                .text_size(p.text(10.6)).font_weight(FontWeight::MEDIUM)
                .text_color(if ed.preferred { p.accent } else { p.subtle })
                .cursor_pointer().hover(|s| s.border_color(p.accent))
                .child(format!("{}{dr}", ed.edition_label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let _ = this.audio.send(OrbisCommand::SwitchEdition { cluster_key: ck.clone(), edition_label: lbl.clone() });
                    this.engine_ui.ipc_cache.borrow_mut().album_editions = None;
                    this.toast_success(tf(this.session.locale, "toast.edition_switched", &[("name", &lbl)]));
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let show_album_col = app.layout.show_track_row_album();
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 132.0 } else { 176.0 };
    let mut rows = Vec::with_capacity(grp.tracks.len());
    for (idx, tr) in grp.tracks.iter().enumerate() {
        rows.push(render_track_row(app, tr, &format!("alb-pg-tr-{idx}-{}", tr.id), None, show_album_col, p, cx));
    }

    let header_card = div()
        .relative()
        .w_full().p(p.px(if stacked { 16.0 } else { 22.0 })).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(
            div()
                .relative().size(p.px(cover_sz)).rounded(p.r(10.0)).overflow_hidden().bg(p.canvas).flex_shrink_0()
                .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 66.0, p.r(10.0)))
                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18))),
        )
        .child(
            div()
                .flex_1().min_w(p.px(0.0)).w_full().flex().flex_col().gap(p.px(10.0))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(8.0)).when(!stacked, |el| el.pr(p.px(380.0)))
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "modal.album_edition")))
                        .child(
                            div()
                                .px(p.px(8.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                                .text_size(p.text(10.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                                .child(spec_pill),
                        )
                        .children(edition_pills),
                )
                .child(div().text_size(p.text(if stacked { 22.0 } else { 28.0 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(6.0)).text_size(p.text(13.2)).text_color(p.subtle)
                        .child(
                            div()
                                .id("alb-detail-artist-link")
                                .font_weight(FontWeight::MEDIUM).text_color(p.ink).cursor_pointer()
                                .hover(|s| s.text_color(p.accent).underline())
                                .child(lead.artist.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_artist_detail(&artist_link_name);
                                    cx.notify();
                                })),
                        )
                        .child(div().truncate().child(meta_rest)),
                )
                .child(
                    div().mt(p.px(4.0)).flex().flex_wrap().items_center().gap(p.px(10.0))
                        .child(
                            div()
                                .id("alb-detail-play")
                                .h(p.px(38.0)).px(p.px(18.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                .flex().items_center().gap(p.px(8.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                                .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "modal.play_album")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_queue(album_ids.clone(), 0, alb_play.clone(), None);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("alb-detail-shuffle")
                                .h(p.px(38.0)).px(p.px(15.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "genres.shuffle")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_shuffled_queue(album_ids_shuf.clone(), alb_shuf.clone(), None);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("alb-detail-like")
                                .size(p.px(38.0)).rounded(p.r(999.0)).border(p.bw())
                                .bg(if liked { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if liked { p.accent } else { p.edge })
                                .flex().items_center().justify_center().cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_like(&lead_id_like);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("alb-detail-later")
                                .size(p.px(38.0)).rounded(p.r(999.0)).border(p.bw())
                                .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if in_later { p.accent } else { p.edge })
                                .flex().items_center().justify_center().cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("clock-check", 15.5 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_listen_later_album(&later_key, &later_alb, &later_art);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("alb-detail-pl")
                                .h(p.px(38.0)).px(p.px(15.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("plus", 13.5 * p.m.zoom, p.ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "modal.add_to_playlist")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.modal = Some(ModalKind::AddToPlaylist(lead_id_pl.clone()));
                                    cx.notify();
                                })),
                        )
                        .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::album_key(&grp.key), 16.0, p, cx))),
                ),
        )
        .child(
            div()
                .absolute().top(p.px(if stacked { 16.0 } else { 18.0 })).right(p.px(if stacked { 16.0 } else { 20.0 }))
                .flex().items_center().gap(p.px(8.0))
                .child(
                    div()
                        .id("alb-back-btn")
                        .h(p.px(30.0)).pl(p.px(9.0)).pr(p.px(12.0)).rounded(p.r(999.0))
                        .bg(p.canvas).border(p.bw()).border_color(p.edge)
                        .flex().items_center().gap(p.px(5.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "albums.title")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.selected_album = None;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-detail-ai-curate")
                        .h(p.px(30.0)).px(p.px(if stacked { 8.0 } else { 12.0 })).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 13.5 * p.m.zoom, p.accent))
                        .when(!stacked, |el| el.child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("AI Curate")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask_ai_with_prompt(ai_curate_prompt.clone(), true, cx);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-detail-ai-meta")
                        .h(p.px(30.0)).px(p.px(if stacked { 8.0 } else { 12.0 })).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(if ai_meta_busy { render_spinner(13.5, app.engine_ui.anim_epoch.elapsed().as_secs_f32(), Rgba { a: 0.25, ..p.accent }, p.accent) } else { icon_svg("sparkles", 13.5 * p.m.zoom, p.accent).into_any_element() })
                        .when(!stacked, |el| el.child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(if ai_meta_busy { "Generating..." } else { "AI Metadata" })))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_album_metadata_ai(cluster_key_ai.clone(), cx);
                            cx.notify();
                        })),
                ),
        );

    div()
        .w_full().pb(p.px(36.0)).flex().flex_col().gap(p.px(22.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        .when_some(ai_meta_section, |el, sec| el.child(sec))
        .when_some(graph_section, |el, sec| el.child(sec))
        .child(
            div().flex().flex_col().gap(p.px(10.0))
                .child(div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.tracks")))
                .child(div().border_t(p.bw()).border_color(p.edge).children(rows)),
        )
        .into_any_element()
}
