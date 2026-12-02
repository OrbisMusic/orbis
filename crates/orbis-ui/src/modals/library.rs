use super::choice_btn;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::library_logic::tracks_in_album;
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rgba,
};
use orbis_types::ListenLaterKind;

pub fn render_album_detail_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let album_tracks = tracks_in_album(&app.tracks, id);
    let Some(&lead) = album_tracks.first() else {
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
                            cx.notify();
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
                            cx.notify();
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
                            cx.notify();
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
                            cx.notify();
                        })),
                )
                .child(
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
                            cx.notify();
                        })),
                ),
        )
        .child(div().w_full().min_w(p.px(0.0)).flex().flex_col().children(rows))
        .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.2)).text_color(p.muted).child(spec_line))
        .into_any_element();
    (t(loc, "modal.album_details").into(), body)
}

pub fn render_track_options_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(tr) = app.track_by_id(id).cloned() else {
        return (t(loc, "modal.track_options").into(), div().into_any_element());
    };
    let liked = app.is_liked(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let artist_later = app.is_in_listen_later(ListenLaterKind::Artist, &tr.artist);
    let (id1, id2, id3, id4, id5, id6, id7, id8, artist_name) =
        (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.artist.clone());
    let id9 = tr.id.clone();
    let (attached_tags, existing_tags) = {
        let mut cache = app.engine_ui.ipc_cache.borrow_mut();
        (cache.track_tags(&app.audio, &tr.id), cache.user_tags(&app.audio))
    };
    let mut all_tags: Vec<String> = crate::lens_bookmarks::QUICK_USER_TAGS.iter().map(|s| (*s).to_string()).collect();
    for b in existing_tags {
        if !all_tags.iter().any(|x| x.eq_ignore_ascii_case(&b.label)) {
            all_tags.push(b.label);
        }
    }
    let tag_pills: Vec<AnyElement> = all_tags
        .into_iter()
        .take(10)
        .enumerate()
        .map(|(i, tag)| {
            let has = attached_tags.iter().any(|x| x.eq_ignore_ascii_case(&tag));
            let (tid_tag, tag_click) = (tr.id.clone(), tag.clone());
            div()
                .id(("opt-utag", i))
                .px(p.px(10.0))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(if has { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if has { p.accent } else { p.edge })
                .text_size(p.text(11.4))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if has { p.accent } else { p.subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(format!("{}{tag}", if has { "✓ " } else { "# " }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_track_user_tag(&tid_tag, &tag_click, has);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .child(
            // Same 12px inset + icon column as the choice_btn rows below.
            div()
                .mb(p.px(6.0))
                .px(p.px(12.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(p.px(16.0))
                .gap_y(p.px(4.0))
                .text_size(p.text(13.0))
                .text_color(p.subtle)
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("users", 15.0 * p.m.zoom, p.accent)).child(tr.artist.clone()))
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("disc-3", 15.0 * p.m.zoom, p.accent)).child(tr.album.clone())),
        )
        .when(!app.engine_ui.meta.track_meta.contains_key(&tr.id), |el| {
            el.child(choice_btn(
                "opt-ai-meta",
                "sparkles",
                t(loc, "meta.ai_track_option"),
                p,
                move |this, cx| {
                    this.generate_track_metadata_ai(id7.clone(), true, cx);
                    cx.notify();
                },
                cx,
            ))
        })
        .child(choice_btn(
            "opt-q",
            "list-music",
            t(loc, "modal.add_to_queue"),
            p,
            move |this, cx| {
                this.enqueue(&id1);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later",
            "clock-check",
            t(loc, if in_later { "later.remove_track" } else { "later.add_track" }),
            p,
            move |this, cx| {
                this.toggle_listen_later_track(&id5);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later-art",
            "clock-check",
            t(loc, if artist_later { "later.remove_artist" } else { "later.add_artist" }),
            p,
            move |this, cx| {
                this.toggle_listen_later_artist(&artist_name);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-like",
            if liked { "heart-fill" } else { "heart" },
            t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }),
            p,
            move |this, cx| {
                this.toggle_like(&id2);
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-pl",
            "plus",
            t(loc, "modal.add_to_playlist"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AddToPlaylist(id3.clone()));
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-tags",
            "tag",
            t(loc, "tags.edit_action"),
            p,
            move |this, cx| {
                this.open_tag_editor(&id6);
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-spectro",
            "activity",
            t(loc, "track.spectrogram"),
            p,
            move |this, cx| {
                this.open_spectrogram(&id9);
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-alb",
            "disc-3",
            t(loc, "modal.view_album"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AlbumDetail(id4.clone()));
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-rm",
            "trash-2",
            t(loc, "library.remove_track"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::Confirm(ConfirmAction::RemoveTracks(vec![id8.clone()])));
                cx.notify();
            },
            cx,
        ))
        .child(
            div()
                .mt(p.px(8.0))
                .pt(p.px(10.0))
                .border_t(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.quick_tags")))
                .child(div().flex().flex_wrap().gap(p.px(6.0)).children(tag_pills)),
        )
        .into_any_element();
    (tr.title, body)
}
