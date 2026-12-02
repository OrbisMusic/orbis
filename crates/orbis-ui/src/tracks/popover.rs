use super::state::{TableScope, TrackColumnVisibility};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*};

pub fn render_play_menu_popover(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let seed_id = app.current_track().map(|tr| tr.id.clone()).unwrap_or_default();
    let card = div()
        .id("tracks-play-popover")
        .absolute()
        .top(p.px(44.0))
        .right_0()
        .w(p.px(218.0))
        .p(p.px(6.0))
        .rounded(p.r(12.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(pop_action(TableScope::Library, "pm-play", "play-fill", t(loc, "hero.play"), p, |a| a.play_tracks_view(false), cx))
        .child(pop_action(TableScope::Library, "pm-shuf", "shuffle", t(loc, "tracks.shuffle_all"), p, |a| a.play_tracks_view(true), cx))
        .child(pop_action(TableScope::Library, "pm-queue", "list-music", t(loc, "tracks.add_all_queue"), p, OrbisApp::enqueue_tracks_view, cx))
        .child(pop_action(TableScope::Library, "pm-radio", "orbit", t(loc, "tracks.orbit_radio"), p, move |a| a.start_orbit_radio_from(&seed_id), cx));
    deferred(card).with_priority(3).into_any_element()
}

pub fn render_columns_popover(scope: TableScope, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cols = app.table_view(scope).columns;
    type ColumnToggle = (&'static str, &'static str, bool, fn(&mut TrackColumnVisibility));
    let entries: [ColumnToggle; 8] = [
        ("col-idx", "#", cols.index, |c| c.index = !c.index),
        ("col-len", t(loc, "tracks.col_length"), cols.length, |c| c.length = !c.length),
        ("col-art", t(loc, "tracks.col_artist"), cols.artist, |c| c.artist = !c.artist),
        ("col-alb", t(loc, "tracks.col_album"), cols.album, |c| c.album = !c.album),
        ("col-fmt", t(loc, "tracks.col_format"), cols.format, |c| c.format = !c.format),
        ("col-gen", t(loc, "tracks.col_genre"), cols.genre, |c| c.genre = !c.genre),
        ("col-rat", t(loc, "tracks.col_rating"), cols.rating, |c| c.rating = !c.rating),
        ("col-plays", t(loc, "tracks.col_plays"), cols.plays, |c| c.plays = !c.plays),
    ];

    let mut items: Vec<AnyElement> = entries
        .into_iter()
        .map(|(id, lbl, on, toggle)| {
            div()
                .id(id)
                .w_full()
                .px(p.px(10.0))
                .py(p.px(7.5))
                .rounded(p.r(7.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .size(p.px(15.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent))),
                )
                .child(div().text_size(p.text(12.8)).text_color(if on { p.ink } else { p.subtle }).child(lbl))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    toggle(&mut this.table_view_mut(scope).columns);
                    sync_scope_column_pref(this, scope);
                    this.invalidate(crate::region_views::Dirty::Pages, cx);
                }))
                .into_any_element()
        })
        .collect();
    items.push(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element());
    items.push(pop_action(
        scope,
        "col-reset",
        "repeat",
        t(loc, "tracks.reset_columns"),
        p,
        move |a| {
            a.table_view_mut(scope).columns = default_columns_for(scope);
            sync_scope_column_pref(a, scope);
        },
        cx,
    ));

    let card = div()
        .id("tracks-cols-popover")
        .absolute()
        .top(p.px(34.0))
        .right_0()
        .w(p.px(210.0))
        .p(p.px(6.0))
        .rounded(p.r(12.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(items);
    deferred(card).with_priority(3).into_any_element()
}

fn pop_action(
    scope: TableScope,
    id: &'static str,
    ico: &'static str,
    label: &'static str,
    p: Palette,
    action: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .w_full()
        .px(p.px(10.0))
        .py(p.px(7.5))
        .rounded(p.r(7.0))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(ico, 14.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(12.8)).text_color(p.ink).child(label))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.table_view_mut(scope).close_popovers();
            action(this);
            this.invalidate_each([crate::region_views::Dirty::Pages, crate::region_views::Dirty::Queue], cx);
        }))
        .into_any_element()
}

fn default_columns_for(scope: TableScope) -> TrackColumnVisibility {
    match scope {
        TableScope::Artist => TrackColumnVisibility { artist: false, ..Default::default() },
        TableScope::Album => TrackColumnVisibility { album: false, ..Default::default() },
        _ => TrackColumnVisibility::default(),
    }
}

fn sync_scope_column_pref(app: &mut OrbisApp, scope: TableScope) {
    match scope {
        TableScope::Artist => {
            app.session.artist_page_show_artist_col = app.artists_view.table.columns.artist;
            app.mark_persist_dirty();
        }
        TableScope::Album => {
            app.session.album_page_show_album_col = app.album_table.columns.album;
            app.mark_persist_dirty();
        }
        _ => {}
    }
}
