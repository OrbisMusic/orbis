use super::choice_btn;
use crate::assets::icon_svg;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px,
};
use std::path::Path;
use std::sync::Arc;

pub fn render_search_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let matches: Vec<_> = app
        .tracks
        .iter()
        .filter(|t| {
            q.is_empty()
                || t.title.to_lowercase().contains(&q)
                || t.artist.to_lowercase().contains(&q)
                || t.album.to_lowercase().contains(&q)
                || t.genre.to_lowercase().contains(&q)
        })
        .collect();

    let mut match_rows = Vec::new();
    for t in matches.into_iter().take(8) {
        match_rows.push(render_track_row(t, &format!("srch-{}", t.id), None, false, false, p, cx));
    }

    let body = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().text_size(px(12.2)).text_color(p.subtle).child("Type to search library or run /peq warm, /peq bypass, /theme, /vu, /import + Enter"))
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
                .child(if app.input_text.is_empty() { "Search songs, albums, artists or /command...".into() } else { app.input_text.clone() }),
        )
        .children(match_rows)
        .into_any_element();
    ("Search & Command Bar".into(), body)
}

pub fn render_mixes_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let mut rows = Vec::with_capacity(app.mixes.len());
    for (i, m) in app.mixes.iter().enumerate() {
        let cover = m.cover_path.as_deref().map(Arc::<Path>::from);
        let title = format!("{} {}", m.first, m.last);
        let meta = format!("{} · {} tracks", m.genre, m.ids.len());
        rows.push(
            div()
                .id(SharedString::from(format!("mix-opt-{i}")))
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
                    this.modal = None;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    ("Curated Mixes".into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_albums_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let mut rows = Vec::with_capacity(app.tracks.len());
    for t in &app.tracks {
        let tid = t.id.clone();
        let cover = t.cover_path.as_deref().map(Arc::<Path>::from);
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
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t.album.clone())).child(div().text_size(px(12.0)).text_color(p.muted).child(format!("{} · {}", t.artist, t.format))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    ("Library Albums".into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_queue_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let is_live = app.audio.is_playing();
    let cur_row = app.current_track().map(|t| render_track_row(t, "q-cur", Some(app.session.slot), is_live, false, p, cx));
    let mut upcoming = Vec::new();
    for (s, id) in app.session.queue.iter().enumerate().skip(app.session.slot + 1) {
        if let Some(t) = app.track_by_id(id) {
            upcoming.push(render_track_row(t, &format!("q-{s}"), Some(s), false, false, p, cx));
        }
    }

    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_size(px(13.0)).text_color(p.subtle).child(format!("{} · {} tracks", app.session.source, app.session.queue.len())))
        .child(div().mt(px(6.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("NOW SELECTED"))
        .when_some(cur_row, |el, r| el.child(r))
        .child(div().mt(px(8.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("UP NEXT"))
        .children(upcoming)
        .into_any_element();
    ("Playback Queue".into(), body)
}

pub fn render_favorites_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let liked_tracks: Vec<_> = app.session.liked.iter().filter_map(|id| app.track_by_id(id)).collect();
    if liked_tracks.is_empty() && app.session.saved_mixes.is_empty() {
        return (
            "Favorites".into(),
            div().py(px(16.0)).text_size(px(13.5)).text_color(p.subtle).child("Tap the heart on any track or bookmark a featured mix to save it here.").into_any_element(),
        );
    }
    let mut fav_rows = Vec::with_capacity(liked_tracks.len());
    for t in liked_tracks {
        fav_rows.push(render_track_row(t, &format!("fav-{}", t.id), None, false, false, p, cx));
    }
    let body = div().flex().flex_col().gap(px(6.0)).children(fav_rows).into_any_element();
    ("Favorites".into(), body)
}

pub fn render_album_detail_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let Some(t) = app.track_by_id(id).cloned() else {
        return ("Album".into(), div().into_any_element());
    };
    let cover = t.cover_path.as_deref().map(Arc::<Path>::from);
    let (tid_play, tid_pl) = (t.id.clone(), t.id.clone());
    let spec_line = format!("{} {}-bit / {:.1} kHz · Stereo", t.format, t.bit_depth, f64::from(t.sample_rate) / 1000.0);

    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(div().size(px(88.0)).rounded(px(10.0)).overflow_hidden().bg(p.card).when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))))
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("ALBUM EDITION")).child(div().mt(px(3.0)).text_size(px(21.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t.album.clone())).child(div().mt(px(2.0)).text_size(px(13.2)).text_color(p.subtle).child(format!("{} · {}", t.artist, t.genre)))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("alb-play-btn")
                        .h(px(38.0))
                        .px(px(18.0))
                        .rounded(px(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .child(icon_svg("play-fill", 14.0, p.primary_ink))
                        .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).child("Play Album"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let alb = this.track_by_id(&tid_play).map(|x| x.album.clone()).unwrap_or_default();
                            this.modal = None;
                            this.start_queue(vec![tid_play.clone()], 0, alb, None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-add-pl")
                        .h(px(38.0))
                        .px(px(16.0))
                        .rounded(px(999.0))
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("plus", 14.0, p.ink))
                        .child(div().text_size(px(13.2)).text_color(p.ink).child("Add to Playlist"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone()));
                            cx.notify();
                        })),
                ),
        )
        .child(render_track_row(&t, "alb-tr", None, false, false, p, cx))
        .child(div().text_size(px(12.2)).text_color(p.muted).child(spec_line))
        .into_any_element();
    ("Album Details".into(), body)
}

pub fn render_track_options_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let Some(t) = app.track_by_id(id).cloned() else {
        return ("Options".into(), div().into_any_element());
    };
    let liked = app.session.liked.contains(&t.id);
    let (id1, id2, id3, id4) = (t.id.clone(), t.id.clone(), t.id.clone(), t.id.clone());
    let body = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().mb(px(8.0)).text_size(px(13.0)).text_color(p.subtle).child(format!("{} · {}", t.artist, t.album)))
        .child(choice_btn("opt-q", "list-music", "Add to End of Queue", p, move |this, cx| { this.enqueue(&id1); this.modal = None; cx.notify(); }, cx))
        .child(choice_btn("opt-like", if liked { "heart-fill" } else { "heart" }, if liked { "Remove from Favorites" } else { "Add to Favorites" }, p, move |this, cx| { this.toggle_like(&id2); cx.notify(); }, cx))
        .child(choice_btn("opt-pl", "plus", "Add to Playlist", p, move |this, cx| { this.modal = Some(ModalKind::AddToPlaylist(id3.clone())); cx.notify(); }, cx))
        .child(choice_btn("opt-alb", "disc-3", "View Album", p, move |this, cx| { this.modal = Some(ModalKind::AlbumDetail(id4.clone())); cx.notify(); }, cx))
        .into_any_element();
    (t.title, body)
}
