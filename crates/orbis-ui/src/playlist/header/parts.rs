use crate::assets::icon_svg;
use crate::cover::{render_cover_fill, render_track_cover};
use crate::i18n::t;
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::{Playlist, Track};

pub(super) fn render_playlist_title_block(app: &OrbisApp, pl: &Playlist, stacked: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let key_ren = pl.key.clone();

    if st.renaming {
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
                        this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::Nav], cx);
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
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)), cx);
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
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)), cx);
                    })),
            )
            .into_any_element()
    }
}

/// `tiles` are the first tracks of up to four distinct albums (the summary's covers).
pub(super) fn render_playlist_mosaic(pl: &Playlist, tiles: &[&Track], size_px: f32, p: Palette) -> AnyElement {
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

pub(super) fn render_playlist_menu_btn(app: &OrbisApp, pl: &Playlist, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
