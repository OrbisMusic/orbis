use super::detail_tabs::{render_credits_tab, render_tracks_tab};
use super::state::{TrackDetailTab, format_spec_label};
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{ListenLaterKind, Track, format_clock};

fn back_label(app: &OrbisApp) -> String {
    let loc = app.session.locale;
    match app.tracks_view.detail_return_nav.as_ref() {
        Some(ActiveNav::Albums) => t(loc, "albums.title").into(),
        Some(ActiveNav::Artists) => t(loc, "nav.artists").into(),
        Some(ActiveNav::Favorites) => t(loc, "nav.favorites").into(),
        Some(ActiveNav::Composers) => t(loc, "nav.composers").into(),
        Some(ActiveNav::Compositions) => t(loc, "nav.compositions").into(),
        Some(ActiveNav::Tags) => t(loc, "nav.tags").into(),
        Some(ActiveNav::Genres) => t(loc, "genres.title").into(),
        Some(ActiveNav::Home) => t(loc, "nav.home").into(),
        Some(ActiveNav::Playlist(key)) => app
            .session
            .playlists
            .iter()
            .find(|pl| pl.key == *key)
            .map(|pl| pl.name.clone())
            .unwrap_or_else(|| "Playlist".into()),
        _ => t(loc, "tracks.title").into(),
    }
}

pub fn render_track_detail(app: &OrbisApp, tr: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|c| c.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let is_tr_playing = is_live && tr.id == cur_id;
    let liked = app.session.liked.contains(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 132.0 } else { 176.0 };
    let active_tab = app.tracks_view.detail_tab;
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);

    let (tid_play, tid_like, tid_later, tid_opt) = (
        tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(),
    );
    let alb_key = tr.cluster_key();
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let spec_line = format!("{fmt_tag} · {fmt_detail}");
    let genre = resolve_track_genre(tr);

    let mut strip_items: Vec<String> = vec![format_clock(tr.duration), spec_line.clone(), genre];
    if let Some(m) = meta {
        if let Some(bpm) = m.bpm { strip_items.push(format!("{bpm:.0} BPM")); }
        if let Some(ref k) = m.musical_key && !k.trim().is_empty() { strip_items.push(k.clone()); }
        if let Some(yr) = m.release_year { strip_items.push(yr.to_string()); }
    }

    let action_pill = |id: &'static str, ico: &'static str, lbl: &'static str, act: fn(&mut OrbisApp, &str), cx: &mut Context<OrbisApp>| {
        let tid = tr.id.clone();
        div()
            .id(id).h(p.px(36.0)).px(p.px(14.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| { act(this, &tid); cx.notify(); }))
    };

    let header_card = div()
        .relative().w_full().p(p.px(if stacked { 16.0 } else { 22.0 })).rounded(p.r(14.0))
        .bg(p.card).border(p.bw()).border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(
            div()
                .relative().size(p.px(cover_sz)).rounded(p.r(10.0)).overflow_hidden().bg(p.canvas).flex_shrink_0()
                .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 66.0, 10.0))
                .child(corner_mask(10.0, p.card))
                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18))),
        )
        .child(
            div().flex_1().min_w(p.px(0.0)).w_full().flex().flex_col().gap(p.px(9.0))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(8.0)).when(!stacked, |el| el.pr(p.px(124.0)))
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("TRACK"))
                        .child(
                            div().px(p.px(8.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                                .text_size(p.text(10.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(spec_line),
                        ),
                )
                .child(div().text_size(p.text(if stacked { 22.0 } else { 28.0 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tr.title.clone()))
                .child(
                    div().flex().flex_wrap().items_center().gap(p.px(6.0)).text_size(p.text(13.4)).text_color(p.subtle)
                        .child(tr.artist.clone())
                        .child(div().text_color(p.muted).child("·"))
                        .child(
                            div().id("trd-open-album").text_color(p.accent).cursor_pointer().hover(|s| s.opacity(0.75))
                                .child(tr.album.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_albums();
                                    this.selected_album = Some(alb_key.clone());
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div().mt(p.px(4.0)).flex().flex_wrap().items_center().gap(p.px(8.0))
                        .child(
                            div().id("trd-play").h(p.px(36.0)).px(p.px(18.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                                .flex().items_center().gap(p.px(8.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                                .child(icon_svg(if is_tr_playing { "pause-fill" } else { "play-fill" }, 13.0 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(if is_tr_playing { t(loc, "hero.pause") } else { t(loc, "hero.play") }))
                                .on_click(cx.listener(move |this, _, _, cx| { this.play_track_in_album(&tid_play); cx.notify(); })),
                        )
                        .child(action_pill("trd-next", "list-music", "Add Next", OrbisApp::play_track_next, cx))
                        .child(action_pill("trd-queue", "plus", "Queue", OrbisApp::enqueue, cx))
                        .child(action_pill("trd-radio", "radio", "Start Radio", OrbisApp::start_orbit_radio_from, cx))
                        .child(
                            div().id("trd-like").size(p.px(36.0)).rounded(p.r(999.0)).border(p.bw())
                                .bg(if liked { p.active_glass } else { rgba(0x00000000) }).border_color(if liked { p.accent } else { p.edge })
                                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| { this.toggle_like(&tid_like); cx.notify(); })),
                        )
                        .child(
                            div().id("trd-later").size(p.px(36.0)).rounded(p.r(999.0)).border(p.bw())
                                .bg(if in_later { p.active_glass } else { rgba(0x00000000) }).border_color(if in_later { p.accent } else { p.edge })
                                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| { this.toggle_listen_later_track(&tid_later); cx.notify(); })),
                        )
                        .child(
                            div().id("trd-opt").size(p.px(36.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
                                .flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("ellipsis", 15.5 * p.m.zoom, p.subtle))
                                .on_click(cx.listener(move |this, _, _, cx| { this.modal = Some(ModalKind::TrackOptions(tid_opt.clone())); cx.notify(); })),
                        )
                        .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::track_key(&tr.id), 16.0, p, cx))),
                ),
        )
        .child(
            div().id("trd-back-btn")
                .absolute().top(p.px(if stacked { 16.0 } else { 18.0 })).right(p.px(if stacked { 16.0 } else { 20.0 }))
                .h(p.px(30.0)).pl(p.px(9.0)).pr(p.px(12.0)).rounded(p.r(999.0)).bg(p.canvas).border(p.bw()).border_color(p.edge)
                .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(back_label(app)))
                .on_click(cx.listener(|this, _, _, cx| { this.close_track_detail(); cx.notify(); })),
        );

    let tab_btn = |id: &'static str, label: &'static str, tab: TrackDetailTab, cx: &mut Context<OrbisApp>| {
        let on = active_tab == tab;
        div()
            .id(id).px(p.px(14.0)).py(p.px(8.0)).cursor_pointer()
            .flex().flex_col().items_center().gap(p.px(6.0))
            .text_size(p.text(12.0)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if on { p.ink } else { p.muted }).hover(|s| s.text_color(p.ink))
            .child(label)
            .child(div().w(p.px(28.0)).h(p.px(2.5)).rounded(p.r(999.0)).bg(if on { p.accent } else { rgba(0x00000000) }))
            .on_click(cx.listener(move |this, _, _, cx| { this.tracks_view.detail_tab = tab; cx.notify(); }))
    };

    let tab_body = match active_tab {
        TrackDetailTab::Tracks => render_tracks_tab(app, tr, cur_id, is_live, p, cx),
        TrackDetailTab::Credits => render_credits_tab(app, tr, p, cx),
    };

    div()
        .w_full().pb(p.px(40.0)).flex().flex_col().gap(p.px(18.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        .child(div().w_full().flex().flex_wrap().items_center().justify_center().gap(p.px(10.0)).text_size(p.text(12.2)).text_color(p.muted).child(strip_items.join("  ·  ")))
        .child(
            div().w_full().border_b(p.bw()).border_color(p.edge).flex().items_center().justify_center().gap(p.px(12.0))
                .child(tab_btn("trd-tab-tracks", "TRACKS", TrackDetailTab::Tracks, cx))
                .child(tab_btn("trd-tab-credits", "CREDITS", TrackDetailTab::Credits, cx)),
        )
        .child(tab_body)
        .into_any_element()
}
