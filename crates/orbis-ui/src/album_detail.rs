mod editions;
mod hero;

use crate::assets::icon_svg;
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
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*};
use orbis_types::ListenLaterKind;

pub fn render_album_detail(app: &OrbisApp, grp: &AlbumGroup<'_>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let lead = grp.lead;
    let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let album_ids_shuf = album_ids.clone();
    let rm_ids = album_ids.clone();
    let graph_section = crate::graph_credits_panel::render_album_graph_section(app, &lead.artist, &lead.album, &album_ids, p, cx);
    let (alb_play, alb_shuf) = (lead.album.clone(), lead.album.clone());
    let lead_id_like = lead.id.clone();
    let lead_id_pl = lead.id.clone();
    let liked = {
        let set = app.liked_set();
        grp.tracks.iter().any(|t| set.contains(&t.id))
    };
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &grp.key);
    let (later_key, later_alb, later_art) = (grp.key.clone(), lead.album.clone(), lead.artist.clone());
    let cluster_key = lead.cluster_key();
    let ai_meta_section = crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);

    let edition_pills = editions::render_edition_pills(app, &cluster_key, p, cx);
    let hero = hero::render_album_hero(app, grp, &cluster_key, edition_pills, p, cx);

    // Same table as the Tracks page (header with sort / column search / columns, rows, hover bar).
    let visible = app.table_rows(&app.album_table);
    let rows = render_page_table_rows(TableScope::Album, visible.len(), |n| visible.get(n).and_then(|&i| app.tracks.get(i)).map(|tr| (tr, None)), app, p, cx);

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
