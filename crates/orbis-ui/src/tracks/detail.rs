use super::detail_tabs::{render_credits_tab, render_tracks_tab};
use super::state::{TrackDetailTab, format_spec_label};
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::{ListenLaterKind, Track, format_clock};

pub fn render_track_detail(app: &OrbisApp, tr: &Track, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|c| c.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let is_tr_playing = is_live && tr.id == cur_id;
    let liked = app.is_liked(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 132.0 } else { 176.0 };
    let has_album = tr.has_album();
    let active_tab = app.tracks_view.detail_tab;
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);

    let (tid_play, tid_like, tid_later, tid_opt) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let alb_key = tr.cluster_key();
    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let spec_line = format!("{fmt_tag} · {fmt_detail}");
    let genre = resolve_track_genre(tr);

    let mut strip_items: Vec<String> = vec![format_clock(tr.duration), spec_line.clone(), genre];
    if let Some(m) = meta {
        if let Some(bpm) = m.bpm {
            strip_items.push(format!("{bpm:.0} BPM"));
        }
        if let Some(ref k) = m.musical_key
            && !k.trim().is_empty()
        {
            strip_items.push(k.clone());
        }
        if let Some(yr) = m.release_year {
            strip_items.push(yr.to_string());
        }
    } else if let Some((bpm, key)) = app.engine_ui.meta.measured.get(&tr.id) {
        // No AI metadata yet: the analyzer's own BPM/key still show.
        strip_items.extend(bpm.map(|b| format!("{b:.0} BPM")).into_iter().chain(key.clone()));
    }

    let action_pill = |id: &'static str, ico: &'static str, lbl: &'static str, act: fn(&mut OrbisApp, &str), cx: &mut Context<OrbisApp>| {
        let tid = tr.id.clone();
        div()
            .id(id)
            .h(p.px(36.0))
            .px(p.px(14.0))
            .rounded(p.r(999.0))
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                act(this, &tid);
                cx.notify();
            }))
    };

    let header_card = div()
        .relative()
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(
            div()
                .relative()
                .size(p.px(cover_sz))
                .rounded(p.r(10.0))
                .overflow_hidden()
                .bg(p.canvas)
                .flex_shrink_0()
                .child(render_track_cover(tr, p.r(10.0)))
                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18))),
        )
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
                        .gap(p.px(8.0))
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "cmdk.badge_track")))
                        .child(
                            div()
                                .px(p.px(8.0))
                                .py(p.px(2.5))
                                .rounded(p.r(999.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .text_size(p.text(10.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(spec_line),
                        ),
                )
                .child(
                    div()
                        .text_size(p.text(if stacked { 22.0 } else { 28.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(tr.title.clone()),
                )
                .child(div().flex().flex_wrap().items_center().gap(p.px(6.0)).text_size(p.text(13.4)).text_color(p.subtle).child(tr.artist.clone()).when(
                    has_album,
                    |el| {
                        el.child(div().text_color(p.muted).child("·")).child(
                            div().id("trd-open-album").text_color(p.accent).cursor_pointer().hover(|s| s.opacity(0.75)).child(tr.album.clone()).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_albums();
                                    this.selected_album = Some(alb_key.clone());
                                    cx.notify();
                                }),
                            ),
                        )
                    },
                ))
                .child(
                    div()
                        .mt(p.px(4.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .id("trd-play")
                                .h(p.px(36.0))
                                .px(p.px(18.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .child(icon_svg(if is_tr_playing { "pause-fill" } else { "play-fill" }, 13.0 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(if is_tr_playing {
                                    t(loc, "hero.pause")
                                } else {
                                    t(loc, "hero.play")
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.play_track_in_album(&tid_play);
                                    cx.notify();
                                })),
                        )
                        .child(action_pill("trd-next", "list-music", t(loc, "track.add_next"), OrbisApp::play_track_next, cx))
                        .child(action_pill("trd-queue", "plus", t(loc, "nav.queue"), OrbisApp::enqueue, cx))
                        .child(action_pill("trd-radio", "radio", t(loc, "track.start_radio"), OrbisApp::start_orbit_radio_from, cx))
                        .child(
                            div()
                                .id("trd-like")
                                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                                .size(p.px(36.0))
                                .rounded(p.r(999.0))
                                .border(p.bw())
                                .bg(if liked { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if liked { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_like(&tid_like);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("trd-later")
                                .icon_tip(t(loc, if in_later { "later.remove_track" } else { "later.add_track" }), p)
                                .size(p.px(36.0))
                                .rounded(p.r(999.0))
                                .border(p.bw())
                                .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if in_later { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_listen_later_track(&tid_later);
                                    cx.notify();
                                })),
                        )
                        .child(crate::popover_menu::detail_menu(
                            app,
                            "trd-opt",
                            36.0,
                            true,
                            tr.audio_path.clone(),
                            t(loc, "library.remove_track").into(),
                            vec![tr.id.clone()].into(),
                            // The full options modal stays one step away.
                            vec![crate::popover_menu::menu_item(
                                "trd-opt-all",
                                "ellipsis",
                                t(loc, "tip.more"),
                                false,
                                p,
                                move |a, _| {
                                    a.detail_menu = None;
                                    a.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                                },
                                cx,
                            )],
                            p,
                            cx,
                        ))
                        .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::track_key(&tr.id), 16.0, p, cx))),
                ),
        );

    let tab_btn = |id: &'static str, label: &'static str, tab: TrackDetailTab, cx: &mut Context<OrbisApp>| {
        let on = active_tab == tab;
        div()
            .id(id)
            .px(p.px(14.0))
            .py(p.px(8.0))
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(6.0))
            .text_size(p.text(12.0))
            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if on { p.ink } else { p.muted })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .child(div().w(p.px(28.0)).h(p.px(2.5)).rounded(p.r(999.0)).bg(if on { p.accent } else { rgba(0x00000000) }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tracks_view.detail_tab = tab;
                cx.notify();
            }))
    };

    let tab_body = match active_tab {
        TrackDetailTab::Tracks => render_tracks_tab(app, tr, cur_id, is_live, p, cx),
        TrackDetailTab::Credits => render_credits_tab(app, tr, p, cx),
    };

    div()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        // No w_full: a % width here collapsed to content width on the tall Credits tab; column stretch fills instead.
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(p.px(10.0))
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .child(strip_items.join("  ·  ")),
        )
        .child(
            div()
                .border_b(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_center()
                .gap(p.px(12.0))
                .child(tab_btn("trd-tab-tracks", t(loc, "track.tab_tracks"), TrackDetailTab::Tracks, cx))
                .child(tab_btn("trd-tab-credits", t(loc, "track.tab_credits"), TrackDetailTab::Credits, cx)),
        )
        .child(tab_body)
        .into_any_element()
}
