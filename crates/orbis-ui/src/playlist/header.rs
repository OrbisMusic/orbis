use super::state::format_playlist_duration;
use crate::assets::icon_svg;
use crate::cover::{render_cover_fill, render_track_cover};
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::{Playlist, Track};
use std::collections::HashSet;

pub fn render_playlist_hero(app: &OrbisApp, pl: &Playlist, songs: &[&Track], p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 128.0 } else { 172.0 };
    let is_live = app.is_playing() && app.session.source == pl.name;
    let can_play = !songs.is_empty();

    let lossless_n = songs.iter().filter(|t| !t.is_lossy).count();
    let hires_n = songs.iter().filter(|t| t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000).count();
    let tr_n = songs.len().to_string();
    let dur = format_playlist_duration(songs);

    let mut seen_artists = HashSet::new();
    let artists: Vec<&str> = songs.iter().map(|tr| tr.artist.as_str()).filter(|a| !a.is_empty() && seen_artists.insert(a.to_lowercase())).take(3).collect();
    let meta_line = if songs.is_empty() {
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    } else if artists.is_empty() {
        format!("{} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]))
    } else {
        format!("{} · {dur} · {}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]), artists.join(", "))
    };

    let artwork = render_playlist_mosaic(pl, songs, cover_sz, p);
    let (key_play, key_shuf, key_ren) = (pl.key.clone(), pl.key.clone(), pl.key.clone());

    let title_block: AnyElement = if st.renaming {
        let key_save = pl.key.clone();
        div()
            .flex()
            .items_center()
            .gap(p.px(8.0))
            .child(
                div()
                    .flex_1()
                    .max_w(p.px(360.0))
                    .h(p.px(38.0))
                    .px(p.px(12.0))
                    .rounded(p.r(9.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.accent)
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        crate::text_field::field_text(&st.rename_buf, t(loc, "playlist.rename_hint"), true, 18.0, p)
                            .text_size(p.text(18.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    ),
            )
            .child(
                div()
                    .id("pl-rename-ok")
                    .icon_tip(t(loc, "settings.ai_save"), p)
                    .size(p.px(32.0))
                    .rounded(p.r(999.0))
                    .bg(p.primary_btn)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child(icon_svg("check", 15.0 * p.m.zoom, p.primary_ink))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.commit_playlist_rename(&key_save);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("pl-rename-cancel")
                    .icon_tip(t(loc, "common.cancel"), p)
                    .size(p.px(32.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 14.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.playlist_view.renaming = false;
                        this.playlist_view.rename_buf.clear();
                        cx.notify();
                    })),
            )
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(
                div()
                    .text_size(p.text(if stacked { 24.0 } else { 30.0 }))
                    .line_height(p.px(if stacked { 28.0 } else { 35.0 }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .truncate()
                    .child(pl.name.clone()),
            )
            .child(
                div()
                    .id("pl-rename-inline")
                    .icon_tip(t(loc, "playlist.rename"), p)
                    .size(p.px(26.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(0.6)
                    .hover(|s| s.opacity(1.0).bg(p.active_glass))
                    .child(icon_svg("pencil", 13.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.begin_playlist_rename(&key_ren);
                        cx.notify();
                    })),
            )
            .into_any_element()
    };

    let badge_pill = |txt: String| {
        div()
            .px(p.px(8.0))
            .py(p.px(2.5))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .text_size(p.text(10.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(txt)
    };

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(artwork)
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(9.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(7.0))
                        .child(
                            div()
                                .text_size(p.text(10.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(t(loc, if pl.smart.is_some() { "smart.badge" } else { "playlist.badge" })),
                        )
                        .when(lossless_n > 0, |el| el.child(badge_pill(format!("{lossless_n} {}", t(loc, "tracks.focus_lossless")))))
                        .when(hires_n > 0, |el| el.child(badge_pill(format!("{hires_n} {}", t(loc, "tracks.focus_hires"))))),
                )
                .child(title_block)
                .child(div().text_size(p.text(13.0)).text_color(p.subtle).truncate().child(meta_line))
                .child(
                    div()
                        .mt(p.px(4.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(render_play_shuffle_pill(
                            "pl",
                            Some(play_pause_icon("pl-hero-morph", is_live, 15.5, p.primary_ink).into_any_element()),
                            t(loc, if is_live { "hero.pause" } else { "hero.play" }),
                            t(loc, "genres.shuffle"),
                            can_play,
                            p,
                            move |this| this.play_playlist(&key_play, None, false),
                            move |this| this.play_playlist(&key_shuf, None, true),
                            cx,
                        ))
                        .when_some(pl.smart.as_ref().map(|_| pl.key.clone()), |el, key| {
                            el.child(
                                div()
                                    .id("pl-edit-rules-btn")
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
                                    .child(icon_svg("sliders", 14.0 * p.m.zoom, p.ink))
                                    .child(div().text_size(p.text(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "smart.edit_rules")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_smart_editor(Some(key.clone()));
                                        cx.notify();
                                    })),
                            )
                        })
                        .when(pl.smart.is_none(), |el| {
                            el.child(
                                div()
                                    .id("pl-add-tracks-btn")
                                    .h(p.px(38.0))
                                    .px(p.px(15.0))
                                    .rounded(p.r(999.0))
                                    .border(p.bw())
                                    .bg(if st.add_drawer_open { p.active_glass } else { rgba(0x00000000) })
                                    .border_color(if st.add_drawer_open { p.accent } else { p.edge })
                                    .flex()
                                    .items_center()
                                    .gap(p.px(7.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                    .child(icon_svg(
                                        if st.add_drawer_open { "check" } else { "plus" },
                                        14.0 * p.m.zoom,
                                        if st.add_drawer_open { p.accent } else { p.ink },
                                    ))
                                    .child(
                                        div()
                                            .text_size(p.text(12.8))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if st.add_drawer_open { p.accent } else { p.ink })
                                            .child(t(loc, if st.add_drawer_open { "playlist.done_adding" } else { "playlist.add_tracks" })),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.playlist_view.close_menus();
                                        this.playlist_table.active_search = None;
                                        this.playlist_view.add_drawer_open = !this.playlist_view.add_drawer_open;
                                        if !this.playlist_view.add_drawer_open {
                                            this.playlist_view.add_query.clear();
                                        }
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(render_playlist_menu_btn(app, pl, p, cx)),
                ),
        )
        .into_any_element()
}

fn render_playlist_mosaic(pl: &Playlist, songs: &[&Track], size_px: f32, p: Palette) -> AnyElement {
    let mut seen = HashSet::new();
    let tiles: Vec<&Track> = songs.iter().copied().filter(|t| seen.insert(t.cluster_key())).take(4).collect();
    if tiles.len() >= 4 {
        let cell_sz = (size_px - 4.0) * 0.5;
        let cell = |tr: &Track| div().size(p.px(cell_sz)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).child(render_track_cover(tr, p.r(6.0)));
        return div()
            .size(p.px(size_px))
            .rounded(p.r(10.0))
            .overflow_hidden()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(p.px(4.0))
            .child(div().flex().gap(p.px(4.0)).child(cell(tiles[0])).child(cell(tiles[1])))
            .child(div().flex().gap(p.px(4.0)).child(cell(tiles[2])).child(cell(tiles[3])))
            .into_any_element();
    }
    let (cover, seed) = if let Some(lead) = tiles.first() { (lead.cover_path.as_deref(), lead.id.as_str()) } else { (None, pl.key.as_str()) };
    div()
        .relative()
        .size(p.px(size_px))
        .rounded(p.r(10.0))
        .overflow_hidden()
        .bg(p.canvas)
        .flex_shrink_0()
        .child(render_cover_fill(cover, seed, p.r(10.0)))
        .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)))
        .into_any_element()
}

fn render_playlist_menu_btn(app: &OrbisApp, pl: &Playlist, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let (key, smart) = (pl.key.as_str(), pl.smart.is_some());
    let open = app.playlist_view.header_menu_open;
    let (k_q, k_ren, k_dup, k_ded, k_del) = (key.to_string(), key.to_string(), key.to_string(), key.to_string(), key.to_string());

    let pop = open.then(|| {
        let card = menu_card("pl-header-popover", p, cx)
            .child(menu_item("ph-q", "list-music", t(loc, "tracks.add_all_queue"), false, p, move |a, _| a.enqueue_playlist(&k_q), cx))
            .child(menu_item("ph-ren", "pencil", t(loc, "playlist.rename"), false, p, move |a, _| a.begin_playlist_rename(&k_ren), cx))
            .child(menu_item("ph-dup", "copy", t(loc, "playlist.duplicate"), false, p, move |a, _| a.duplicate_playlist(&k_dup), cx))
            .when(!smart, |el| el.child(menu_item("ph-ded", "check", t(loc, "playlist.remove_dupes"), false, p, move |a, _| a.dedupe_playlist(&k_ded), cx)))
            .child(menu_sep(p))
            .child(menu_item(
                "ph-del",
                "trash-2",
                t(loc, "playlist.delete"),
                true,
                p,
                move |a, _| {
                    a.playlist_view.close_menus();
                    a.modal = Some(ModalKind::Confirm(ConfirmAction::DeletePlaylist(k_del.clone())))
                },
                cx,
            ));
        anchored_menu(38.0, card, p)
    });

    div()
        .relative()
        .child(
            menu_btn("pl-header-menu-btn", 38.0, true, open, p, cx, |this| {
                this.playlist_view.row_menu_idx = None;
                this.playlist_view.header_menu_open = true;
            })
            .icon_tip(t(loc, "tip.more"), p),
        )
        .when_some(pop, |el, card| el.child(card))
        .into_any_element()
}
