use super::*;

/// Rows the album modal lists at most (box sets stay far below).
const MAX_ALBUM_ROWS: u64 = 2_048;

pub fn render_album_detail_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    // The album of track `id`, in library order, from its own listing (the page under the modal keeps its own).
    let seed_key = app.track_by_id(id).map(Track::cluster_key);
    let src = &app.pages.modal_album;
    let n = src.total().unwrap_or(0).min(MAX_ALBUM_ROWS);
    if let Some(key) = &seed_key {
        let listing = orbis_types::library_query::Listing::Tracks(crate::library_view::album_tracks_query(key));
        crate::library_view::after_render(cx, move |pages, cx| {
            pages.modal_album.set_listing(listing);
            pages.modal_album.want(0..n, cx);
        });
    }
    // Every row read, and of this album: the previous album's rows stay until the new ones land, and Remove must never act on them or on a part.
    let album_tracks: Vec<&Track> = (0..n).map_while(|i| src.row(i)).collect();
    let loaded = album_tracks.len() as u64 == n && album_tracks.first().is_some_and(|l| Some(l.cluster_key()) == seed_key);
    let Some(&lead) = album_tracks.first().filter(|_| loaded) else {
        return (t(loc, "modal.album_details").into(), div().into_any_element());
    };
    let album_ids: Vec<String> = album_tracks.iter().map(|t| t.id.clone()).collect();
    let rm_ids = album_ids.clone();
    let album_name = lead.album.clone();
    let tid_pl = lead.id.clone();
    let cluster_key = lead.cluster_key();
    let album_key = cluster_key.clone();
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &cluster_key);
    let (later_alb, later_art) = (lead.album.clone(), lead.artist.clone());
    let spec_line = format!("{} {}-bit / {:.1} kHz · {}", lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0, t(loc, "signal.stereo"));
    let mut rows = Vec::with_capacity(album_tracks.len());
    for (idx, tr) in album_tracks.iter().enumerate() {
        rows.push(render_track_row(app, tr, &format!("alb-tr-{idx}-{}", tr.id), None, false, p, cx));
    }

    let body = div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(16.0))
                .child(div().size(p.px(88.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(lead, p.r(10.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "modal.album_edition")))
                        .child(
                            div()
                                .mt(p.px(3.0))
                                .text_size(p.text(21.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(lead.album.clone()),
                        )
                        .child(div().mt(p.px(2.0)).text_size(p.text(13.2)).text_color(p.subtle).truncate().child(format!("{} · {}", lead.artist, lead.genre))),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("alb-play-btn")
                        .h(p.px(38.0))
                        .px(p.px(18.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .child(icon_svg("play-fill", 14.0 * p.m.zoom, p.primary_ink))
                        .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "modal.play_album")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal();
                            this.start_queue(album_ids.clone(), 0, album_name.clone(), None);
                            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                )
                .child(
                    div()
                        .id("alb-add-pl")
                        .h(p.px(38.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("plus", 14.0 * p.m.zoom, p.ink))
                        .child(div().text_size(p.text(13.2)).text_color(p.ink).child(t(loc, "modal.add_to_playlist")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone()));
                            this.invalidate_each(Dirty::modal(), cx);
                        })),
                )
                .child(
                    div()
                        .id("alb-modal-later")
                        .icon_tip(t(loc, if in_later { "later.remove_track" } else { "later.add_track" }), p)
                        .size(p.px(38.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                        .border_color(if in_later { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("clock-check", 15.5 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_listen_later_album(&cluster_key, &later_alb, &later_art);
                            this.invalidate_each(
                                [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Library],
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("alb-modal-rm")
                        .icon_tip(t(loc, "library.remove_album"), p)
                        .size(p.px(38.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.danger))
                        .child(icon_svg("trash-2", 15.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::Confirm(ConfirmAction::RemoveTracks(rm_ids.clone())));
                            this.invalidate_each(Dirty::modal(), cx);
                        })),
                )
                .when(app.is_ai_configured(), |el| {
                    el.child(
                        div()
                            .id("alb-modal-ai-meta")
                            .h(p.px(38.0))
                            .px(p.px(14.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .child(icon_svg("sparkles", 13.5 * p.m.zoom, p.accent))
                            .child(div().text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "album.ai_metadata")))
                            // Full dossier + AI actions live on the album page; the modal stays a track list.
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal();
                                this.open_albums();
                                this.selected_album = Some(album_key.clone());
                                this.invalidate(Dirty::Nav, cx);
                            })),
                    )
                }),
        )
        .child(div().w_full().min_w(p.px(0.0)).flex().flex_col().children(rows))
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(p.muted).child(spec_line))
        .into_any_element();
    (t(loc, "modal.album_details").into(), body)
}
