mod parts;

use super::state::format_playlist_duration;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::user_reads::SetSummary;
use orbis_types::{Playlist, Track};
use parts::{render_playlist_menu_btn, render_playlist_mosaic, render_playlist_title_block};

pub fn render_playlist_hero(app: &OrbisApp, pl: &Playlist, summary: Option<&SetSummary>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 128.0 } else { 172.0 };
    let is_live = app.is_playing() && app.session.source == pl.name;
    // Until the first answer the session's own list says whether there is anything to play.
    let can_play = summary.map_or(!pl.songs.is_empty(), |s| s.count > 0);

    let (count, secs, lossless_n, hires_n) = summary.map_or((0, 0.0, 0, 0), |s| (s.count, s.secs, s.lossless, s.hires));
    let tr_n = count.to_string();
    let dur = format_playlist_duration(secs);

    let artists: Vec<&str> = summary.map_or_else(Vec::new, |s| s.artists.iter().take(3).map(String::as_str).collect());
    let meta_line = if count == 0 {
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    } else if artists.is_empty() {
        format!("{} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]))
    } else {
        format!("{} · {dur} · {}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]), artists.join(", "))
    };

    let covers: Vec<&Track> = summary.map_or_else(Vec::new, |s| s.covers.iter().collect());
    let artwork = render_playlist_mosaic(pl, &covers, cover_sz, p);
    let (key_play, key_shuf) = (pl.key.clone(), pl.key.clone());
    let title_block = render_playlist_title_block(app, pl, stacked, p, cx);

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
                                        this.invalidate(crate::region_views::Dirty::Nav, cx);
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
                                        this.invalidate(
                                            crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)),
                                            cx,
                                        );
                                    })),
                            )
                        })
                        .child(render_playlist_menu_btn(app, pl, p, cx)),
                ),
        )
        .into_any_element()
}
