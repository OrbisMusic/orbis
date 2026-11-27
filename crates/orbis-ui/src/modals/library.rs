use super::choice_btn;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::{group_albums, track_matches_query, tracks_in_album};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px,
};
use orbis_types::Mix;
use std::path::Path;
use std::sync::Arc;

fn render_mix_row(i: usize, m: &Mix, id_prefix: &str, app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cover = m.cover_path.as_deref().map(Arc::<Path>::from);
    let title = format!("{} {}", m.first, m.last);
    let n = m.ids.len().to_string();
    let meta = format!("{} · {}", m.genre, tf(loc, "modal.tracks_count", &[("n", &n)]));
    div()
        .id(SharedString::from(format!("{id_prefix}-{i}")))
        .p(px(9.0))
        .rounded(px(10.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_bg))
        .child(div().size(px(48.0)).rounded(px(8.0)).overflow_hidden().bg(p.card).when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))))
        .child(div().flex_1().flex().flex_col().child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title)).child(div().text_size(px(12.0)).text_color(p.muted).child(meta)))
        .child(icon_svg("disc-3", 17.0, p.subtle))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.session.feature_index = i;
            this.close_modal();
            this.persist();
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_search_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let matches: Vec<_> = app
        .tracks
        .iter()
        .filter(|t| q.is_empty() || track_matches_query(t, &q))
        .collect();

    let mut match_rows = Vec::new();
    for t in matches.into_iter().take(8) {
        match_rows.push(render_track_row(t, &format!("srch-{}", t.id), None, false, false, p, cx));
    }

    let loc = app.session.locale;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().text_size(px(12.2)).text_color(p.subtle).child(t(loc, "modal.search_hint")))
        .child(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(p.canvas)
                .border_1()
                .border_color(p.accent)
                .text_size(px(14.0))
                .text_color(if app.input_text.is_empty() { p.muted } else { p.ink })
                .child(if app.input_text.is_empty() { t(loc, "modal.search_input").into() } else { app.input_text.clone() }),
        )
        .children(match_rows)
        .into_any_element();
    (t(loc, "modal.search_title").into(), body)
}

pub fn render_mixes_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let mut rows = Vec::with_capacity(app.mixes.len());
    for (i, m) in app.mixes.iter().enumerate() {
        rows.push(render_mix_row(i, m, "mix-opt", app, p, cx));
    }
    (t(loc, "modal.mixes_title").into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_albums_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let albums = group_albums(&app.tracks);
    let mut rows = Vec::with_capacity(albums.len());
    for grp in albums {
        let lead = grp.lead;
        let tid = lead.id.clone();
        let cover = lead.cover_path.as_deref().map(Arc::<Path>::from);
        let n = grp.tracks.len().to_string();
        let meta = format!("{} · {} · {}", lead.artist, tf(loc, "modal.tracks_count", &[("n", &n)]), lead.format);
        rows.push(
            div()
                .id(SharedString::from(format!("alb-opt-{tid}")))
                .p(px(9.0))
                .rounded(px(10.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(div().size(px(48.0)).rounded(px(8.0)).overflow_hidden().bg(p.card).when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))))
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(lead.album.clone())).child(div().text_size(px(12.0)).text_color(p.muted).child(meta)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    (t(loc, "modal.albums_title").into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_queue_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let is_live = app.audio.is_playing();
    let cur_row = app.current_track().map(|tr| render_track_row(tr, "q-cur", Some(app.session.slot), is_live, false, p, cx));
    let mut upcoming = Vec::new();
    for (s, id) in app.session.queue.iter().enumerate().skip(app.session.slot + 1) {
        if let Some(tr) = app.track_by_id(id) {
            upcoming.push(render_track_row(tr, &format!("q-{s}"), Some(s), false, false, p, cx));
        }
    }
    let n = app.session.queue.len().to_string();
    let body = div()
        .flex().flex_col().gap(px(8.0))
        .child(div().text_size(px(13.0)).text_color(p.subtle).child(format!("{} · {}", app.session.source, tf(loc, "modal.tracks_count", &[("n", &n)]))))
        .child(div().mt(px(6.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.now_selected")))
        .when_some(cur_row, |el, r| el.child(r))
        .child(div().mt(px(8.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.up_next")))
        .children(upcoming)
        .into_any_element();
    (t(loc, "modal.queue_title").into(), body)
}

pub fn render_favorites_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let liked_tracks: Vec<_> = app.session.liked.iter().filter_map(|id| app.track_by_id(id)).collect();
    let saved_mixes: Vec<_> = app
        .session
        .saved_mixes
        .iter()
        .filter_map(|&idx| app.mixes.get(idx).map(|m| (idx, m)))
        .collect();
    if liked_tracks.is_empty() && saved_mixes.is_empty() {
        return (
            t(loc, "modal.favorites_title").into(),
            div().py(px(16.0)).text_size(px(13.5)).text_color(p.subtle).child(t(loc, "modal.favorites_empty")).into_any_element(),
        );
    }
    let mut items = Vec::with_capacity(saved_mixes.len() + liked_tracks.len());
    for (idx, mix) in saved_mixes {
        items.push(render_mix_row(idx, mix, "fav-mix", app, p, cx));
    }
    for tr in liked_tracks {
        items.push(render_track_row(tr, &format!("fav-{}", tr.id), None, false, false, p, cx));
    }
    (t(loc, "modal.favorites_title").into(), div().flex().flex_col().gap(px(6.0)).children(items).into_any_element())
}

pub fn render_album_detail_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let album_tracks = tracks_in_album(&app.tracks, id);
    let Some(&lead) = album_tracks.first() else {
        return (t(loc, "modal.album_details").into(), div().into_any_element());
    };
    let cover = lead.cover_path.as_deref().map(Arc::<Path>::from);
    let album_ids: Vec<String> = album_tracks.iter().map(|t| t.id.clone()).collect();
    let album_name = lead.album.clone();
    let tid_pl = lead.id.clone();
    let spec_line = format!("{} {}-bit / {:.1} kHz · Stereo", lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0);
    let mut rows = Vec::with_capacity(album_tracks.len());
    for (idx, tr) in album_tracks.iter().enumerate() {
        rows.push(render_track_row(tr, &format!("alb-tr-{idx}-{}", tr.id), None, false, false, p, cx));
    }

    let body = div()
        .flex().flex_col().gap(px(14.0))
        .child(
            div().flex().items_center().gap(px(16.0))
                .child(div().size(px(88.0)).rounded(px(10.0)).overflow_hidden().bg(p.card).when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))))
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "modal.album_edition"))).child(div().mt(px(3.0)).text_size(px(21.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(lead.album.clone())).child(div().mt(px(2.0)).text_size(px(13.2)).text_color(p.subtle).child(format!("{} · {}", lead.artist, lead.genre)))),
        )
        .child(
            div().flex().items_center().gap(px(10.0))
                .child(
                    div().id("alb-play-btn").h(px(38.0)).px(px(18.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().gap(px(8.0)).cursor_pointer()
                        .child(icon_svg("play-fill", 14.0, p.primary_ink))
                        .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "modal.play_album")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal();
                            this.start_queue(album_ids.clone(), 0, album_name.clone(), None);
                            cx.notify();
                        })),
                )
                .child(
                    div().id("alb-add-pl").h(px(38.0)).px(px(16.0)).rounded(px(999.0)).border_1().border_color(p.edge).flex().items_center().gap(px(8.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(icon_svg("plus", 14.0, p.ink))
                        .child(div().text_size(px(13.2)).text_color(p.ink).child(t(loc, "modal.add_to_playlist")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone()));
                            cx.notify();
                        })),
                ),
        )
        .child(div().flex().flex_col().children(rows))
        .child(div().text_size(px(12.2)).text_color(p.muted).child(spec_line))
        .into_any_element();
    (t(loc, "modal.album_details").into(), body)
}

pub fn render_track_options_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(tr) = app.track_by_id(id).cloned() else {
        return ("Options".into(), div().into_any_element());
    };
    let liked = app.session.liked.contains(&tr.id);
    let (id1, id2, id3, id4) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let body = div()
        .flex().flex_col().gap(px(4.0))
        .child(div().mb(px(8.0)).text_size(px(13.0)).text_color(p.subtle).child(format!("{} · {}", tr.artist, tr.album)))
        .child(choice_btn("opt-q", "list-music", t(loc, "modal.add_to_queue"), p, move |this, cx| { this.enqueue(&id1); this.close_modal(); cx.notify(); }, cx))
        .child(choice_btn("opt-like", if liked { "heart-fill" } else { "heart" }, t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p, move |this, cx| { this.toggle_like(&id2); cx.notify(); }, cx))
        .child(choice_btn("opt-pl", "plus", t(loc, "modal.add_to_playlist"), p, move |this, cx| { this.modal = Some(ModalKind::AddToPlaylist(id3.clone())); cx.notify(); }, cx))
        .child(choice_btn("opt-alb", "disc-3", t(loc, "modal.view_album"), p, move |this, cx| { this.modal = Some(ModalKind::AlbumDetail(id4.clone())); cx.notify(); }, cx))
        .into_any_element();
    (tr.title, body)
}
