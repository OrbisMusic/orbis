use crate::assets::{icon_svg, render_spinner};
use crate::cover::{hero_height, render_hero_backdrop, render_track_cover};
use crate::i18n::{t, tf};
use crate::library_logic::AlbumGroup;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::render_tracks_toolbar;
use crate::tracks::table_header::render_table_header;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    linear_color_stop, linear_gradient, point, prelude::*, rgb, rgba,
};
use orbis_types::{ListenLaterKind, OrbisCommand, format_clock};

pub fn render_album_detail(app: &OrbisApp, grp: &AlbumGroup<'_>, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let lead = grp.lead;
    let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let album_ids_shuf = album_ids.clone();
    let rm_ids = album_ids.clone();
    let graph_section = crate::graph_credits_panel::render_album_graph_section(app, &lead.artist, &lead.album, &album_ids, p, cx);
    let (alb_play, alb_shuf) = (lead.album.clone(), lead.album.clone());
    let lead_id_like = lead.id.clone();
    let lead_id_pl = lead.id.clone();
    let ai_curate_prompt = format!(
        "Curate a seamless acoustic continuation from album '{}' by {} (seed track_id='{}', genre='{}'). Use start_orbit_radio with enqueue_next so playback is not interrupted.",
        lead.album, lead.artist, lead.id, lead.genre
    );
    let liked = {
        let set = app.liked_set();
        grp.tracks.iter().any(|t| set.contains(&t.id))
    };
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &grp.key);
    let (later_key, later_alb, later_art) = (grp.key.clone(), lead.album.clone(), lead.artist.clone());
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let tr_n = grp.tracks.len().to_string();
    let artist_link_name = lead.artist.clone();
    let meta_rest = format!("· {} · {} · {}", lead.genre, tf(loc, "modal.tracks_count", &[("n", &tr_n)]), format_clock(total_secs));
    let spec_pill = format!("{} · {}-bit / {:.1} kHz", lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0);
    let cluster_key = lead.cluster_key();
    let cluster_key_ai = cluster_key.clone();
    let cluster_key_all = cluster_key.clone();
    let ai_meta_busy = app.engine_ui.meta.busy_albums.contains(&cluster_key);
    let ai_meta_section = crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);
    let editions = app.engine_ui.ipc_cache.borrow_mut().album_editions(&app.audio, &cluster_key);
    let compare_ck = (editions.len() >= 2).then(|| cluster_key.clone());
    let mut edition_pills: Vec<AnyElement> = editions
        .into_iter()
        .enumerate()
        .map(|(i, ed)| {
            let ck = ed.cluster_key.clone();
            let lbl = ed.edition_label.clone();
            // LRA is a different scale from DR: label it honestly instead of passing it off as DR.
            let dr = match (ed.avg_dr, ed.avg_lra) {
                (Some(v), _) => format!(" · DR{v:.0}"),
                (None, Some(v)) => format!(" · LRA{v:.0}"),
                _ => String::new(),
            };
            div()
                .id(("alb-ed", i))
                .px(p.px(9.0))
                .py(p.px(3.0))
                .rounded(p.r(999.0))
                .bg(if ed.preferred { rgba(0xffffff33) } else { rgba(0xffffff0f) })
                .border(p.bw())
                .border_color(if ed.preferred { rgba(0xffffff8c) } else { rgba(0xffffff26) })
                .text_size(p.text(10.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if ed.preferred { rgb(0xffffff) } else { rgba(0xffffffb3) })
                .cursor_pointer()
                .hover(|s| s.border_color(rgba(0xffffffcc)))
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
    if let Some(ck) = compare_ck {
        edition_pills.push(
            div()
                .id("alb-ed-compare")
                .px(p.px(9.0))
                .py(p.px(3.0))
                .rounded(p.r(999.0))
                .bg(rgba(0xffffff1f))
                .border(p.bw())
                .border_color(rgba(0xffffff8c))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0xffffff33)))
                .text_size(p.text(10.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xffffff))
                .child(icon_svg("audio-lines", 11.0 * p.m.zoom, rgb(0xffffff)))
                .child(t(loc, "versions.compare"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::VersionsLab(ck.clone()));
                    cx.notify();
                }))
                .into_any_element(),
        );
    }

    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 148.0 } else { 220.0 };
    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let visible = app.table_rows(&app.album_table);
    let rows = render_page_table_rows(TableScope::Album, visible.len(), |n| visible.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);

    let white = rgb(0xffffff);
    // Translucent pill that reads on the dark hero in both themes.
    let glass_pill = |id: &'static str| {
        div()
            .id(id)
            .h(p.px(30.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .bg(rgba(0x0b0a1466))
            .border(p.bw())
            .border_color(rgba(0xffffff33))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgba(0x0b0a14a6)))
    };
    // Borderless round icon button for the action bar (Spotify-style).
    let icon_btn = |id: &'static str, icon: &'static str, on: bool| {
        div()
            .id(id)
            .size(p.px(40.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(icon, 20.0 * p.m.zoom, if on { p.accent } else { p.subtle }))
    };

    let hero = div()
        .group("alb-hero")
        // min_h, not h: a two-line title in the stacked layout may need a little more.
        .relative()
        .w_full()
        .min_h(p.px(hero_height(stacked)))
        .flex()
        .flex_col()
        .justify_end()
        .rounded(p.r(18.0))
        .overflow_hidden()
        .bg(rgb(0x17151f))
        .child(render_hero_backdrop(lead.cover_path.as_deref(), &crate::cover::track_cover_seed(lead), p.r(18.0)))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x0b0a1459), 0.0),
            linear_color_stop(rgba(0x0b0a14f0), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
            div()
                .relative()
                .w_full()
                .px(p.px(if stacked { 20.0 } else { 32.0 }))
                .pt(p.px(64.0))
                .pb(p.px(if stacked { 32.0 } else { 40.0 }))
                .flex()
                .when(stacked, |el| el.flex_col().items_start().gap(p.px(18.0)))
                .when(!stacked, |el| el.items_end().gap(p.px(30.0)))
                .child(
                    div()
                        .relative()
                        .size(p.px(cover_sz))
                        .rounded(p.r(8.0))
                        .overflow_hidden()
                        .flex_shrink_0()
                        .shadow(vec![BoxShadow {
                            color: rgba(0x00000099).into(),
                            offset: point(p.px(0.0), p.px(18.0)),
                            blur_radius: p.px(48.0),
                            spread_radius: p.px(-6.0),
                        }])
                        .child(render_track_cover(lead, p.r(8.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(white).child(t(loc, "modal.album_edition")))
                                .child(
                                    div()
                                        .px(p.px(8.0))
                                        .py(p.px(2.5))
                                        .rounded(p.r(999.0))
                                        .bg(rgba(0xffffff1f))
                                        .text_size(p.text(10.4))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(white)
                                        .child(spec_pill),
                                )
                                .children(edition_pills),
                        )
                        .child(
                            div()
                                .text_size(p.text(if stacked { 32.0 } else { 64.0 }))
                                .line_height(p.px(if stacked { 38.0 } else { 70.0 }))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(white)
                                .line_clamp(2)
                                .child(lead.album.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(6.0))
                                .text_size(p.text(13.6))
                                .text_color(rgba(0xffffffb3))
                                .child(
                                    div()
                                        .id("alb-detail-artist-link")
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(white)
                                        .cursor_pointer()
                                        .hover(|s| s.underline())
                                        .child(lead.artist.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_artist_detail(&artist_link_name);
                                            cx.notify();
                                        })),
                                )
                                .child(div().truncate().child(meta_rest)),
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .top(p.px(16.0))
                .left(p.px(if stacked { 16.0 } else { 20.0 }))
                .right(p.px(if stacked { 16.0 } else { 20.0 }))
                .flex()
                .items_center()
                .justify_end()
                .gap(p.px(8.0))
                // AI actions only appear on hero hover; stay visible while album metadata is generating.
                .when(!ai_meta_busy, |el| el.opacity(0.0).group_hover("alb-hero", |s| s.opacity(1.0)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            glass_pill("alb-detail-ai-curate")
                                .when(stacked, |el| el.icon_tip(t(loc, "album.ai_curate"), p))
                                .child(icon_svg("sparkles", 13.5 * p.m.zoom, white))
                                .when(!stacked, |el| {
                                    el.child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(t(loc, "album.ai_curate")))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ask_ai_with_prompt(ai_curate_prompt.clone(), true, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            glass_pill("alb-detail-ai-meta")
                                .when(stacked, |el| el.icon_tip(t(loc, "album.ai_metadata"), p))
                                .child(if ai_meta_busy {
                                    render_spinner(13.5, app.engine_ui.anim_epoch.elapsed().as_secs_f32(), rgba(0xffffff40), white)
                                } else {
                                    icon_svg("sparkles", 13.5 * p.m.zoom, white).into_any_element()
                                })
                                .when(!stacked, |el| {
                                    el.child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(if ai_meta_busy {
                                        t(loc, "meta.generating")
                                    } else {
                                        t(loc, "album.ai_metadata")
                                    }))
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.generate_album_metadata_ai(cluster_key_ai.clone(), cx);
                                    cx.notify();
                                })),
                        )
                        .when(!ai_meta_busy, |el| {
                            el.child(
                                glass_pill("alb-detail-ai-all-tracks")
                                    .when(stacked, |el| el.icon_tip(t(loc, "album.ai_all_tracks"), p))
                                    .child(icon_svg("sparkles", 13.5 * p.m.zoom, white))
                                    .when(!stacked, |el| {
                                        el.child(
                                            div()
                                                .text_size(p.text(12.2))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(white)
                                                .child(t(loc, "album.ai_all_tracks")),
                                        )
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.generate_album_tracks_ai(cluster_key_all.clone(), cx);
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
        );

    let has_about = ai_meta_section.is_some() || graph_section.is_some();
    // Same "Sources: …" footer as the artist About tab.
    let sources_footer = app.engine_ui.meta.album_meta.get(&cluster_key).and_then(|m| {
        let sources: Vec<&str> = [m.online_source.as_deref(), Some(m.generated_by.as_str())].into_iter().flatten().filter(|s| !s.is_empty()).collect();
        (!sources.is_empty()).then(|| div().text_size(p.text(11.0)).text_color(p.muted).child(tf(loc, "artists.sources", &[("sources", &sources.join(" · "))])))
    });
    let about_tab = has_about && app.album_about.as_deref() == Some(grp.key.as_str());
    let about_key = grp.key.clone();
    let action_btns = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(12.0))
        .child(render_play_shuffle_pill(
            "alb-detail",
            None,
            t(loc, "hero.play"),
            t(loc, "genres.shuffle"),
            true,
            p,
            move |this| this.start_queue(album_ids.clone(), 0, alb_play.clone(), None),
            move |this| this.start_shuffled_queue(album_ids_shuf.clone(), alb_shuf.clone(), None),
            cx,
        ))
        .child(
            icon_btn("alb-detail-like", if liked { "heart-fill" } else { "heart" }, liked)
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&lead_id_like);
                    cx.notify();
                })),
        )
        .child(
            icon_btn("alb-detail-later", "clock-check", in_later)
                .icon_tip(t(loc, if in_later { "later.remove_track" } else { "later.add_track" }), p)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_listen_later_album(&later_key, &later_alb, &later_art);
                    cx.notify();
                })),
        )
        .child(icon_btn("alb-detail-pl", "plus", false).icon_tip(t(loc, "modal.add_to_playlist"), p).on_click(cx.listener(move |this, _, _, cx| {
            this.modal = Some(ModalKind::AddToPlaylist(lead_id_pl.clone()));
            cx.notify();
        })))
        .child(crate::popover_menu::detail_menu(
            app,
            "alb-detail-more",
            40.0,
            false,
            lead.audio_path.clone(),
            t(loc, "library.remove_album").into(),
            rm_ids.into(),
            Vec::new(),
            p,
            cx,
        ));
    // flex_1 left group instead of ml_auto: auto margins in a wrapping row left the rating short of the edge.
    let action_bar = div()
        .pl(p.px(8.0))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(action_btns.flex_1().min_w(p.px(0.0)))
        .child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::album_key(&grp.key), 16.0, p, cx)));
    let hero = div().relative().child(hero).when(has_about, |el| {
        el.pb(p.px(18.0)).child(crate::view_controls::render_hero_tab_pill(
            "alb",
            [t(loc, "nav.tracks"), t(loc, "artists.about")],
            about_tab,
            p,
            move |this, about| this.album_about = about.then(|| about_key.clone()),
            cx,
        ))
    });

    // Tracks tab: the table; About tab: the long-form dossier and credits.
    div()
        .relative()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(hero))
        .child(action_bar)
        // No w_full: a % width collapsed the table to its content width on tall pages; column stretch fills instead.
        .when(!about_tab, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .child(render_tracks_toolbar(TableScope::Album, app, p, cx))
                    .child(render_table_header(TableScope::Album, app, p, cx))
                    .child(rows),
            )
        })
        .when(about_tab, |el| el.when_some(ai_meta_section, |el, sec| el.child(sec)).when_some(graph_section, |el, sec| el.child(sec)).children(sources_footer))
        .when(app.album_table.popover.is_some(), |el| {
            el.child(
                deferred(div().id("album-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.album_table.close_popovers();
                        cx.notify();
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
