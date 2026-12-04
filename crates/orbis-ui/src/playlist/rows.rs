use super::state::drop_target;
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::popover_menu::{anchored_menu, menu_card, menu_item, menu_sep};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tracks::table_header::COL_IDX_W;
use gpui::{
    AnyElement, Context, Div, DragMoveEvent, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Rgba, SharedString, Stateful, Styled, Window,
    div, prelude::*,
};
use orbis_types::{Playlist, Track};
use std::path::PathBuf;

/// Drag payload + floating preview for reordering a playlist row by its `#` handle.
#[derive(Clone)]
pub struct DraggedPlaylistRow {
    from: usize,
    title: SharedString,
    artist: SharedString,
    cover: Option<PathBuf>,
    seed: String,
    p: Palette,
}

impl Render for DraggedPlaylistRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .w(p.px(300.0))
            .pl(p.px(8.0))
            .pr(p.px(14.0))
            .py(p.px(7.0))
            .rounded(p.r(12.0))
            .bg(p.modal)
            .border(p.bw())
            .border_color(Rgba { a: 0.55, ..p.accent })
            .shadow_lg()
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(icon_svg("grip-vertical", 14.0 * p.m.zoom, p.accent))
            .child(div().size(p.px(36.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(
                self.cover.as_deref(),
                &self.seed,
                p.r(6.0),
            )))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(1.0))
                    .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(self.title.clone()))
                    .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(self.artist.clone())),
            )
    }
}

impl DraggedPlaylistRow {
    pub fn new(from: usize, tr: &Track, p: Palette) -> Self {
        Self {
            from,
            title: SharedString::from(tr.title.clone()),
            artist: SharedString::from(tr.artist.clone()),
            cover: tr.cover_path.clone(),
            seed: tr.id.clone(),
            p,
        }
    }
}

/// Makes a playlist row a drop target: tracks the insertion gap while a row is dragged over it, moves on drop.
pub fn bind_playlist_drop(el: Stateful<Div>, pl_key: String, slot: usize, cx: &mut Context<'_, OrbisApp>) -> Stateful<Div> {
    el.on_drag_move(cx.listener(move |this, ev: &DragMoveEvent<DraggedPlaylistRow>, _, cx| {
        if !ev.bounds.contains(&ev.event.position) {
            return;
        }
        let from = ev.drag(cx).from;
        let gap = slot + usize::from(ev.event.position.y > ev.bounds.center().y);
        if this.playlist_view.drag != Some((from, gap)) {
            this.playlist_view.drag = Some((from, gap));
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)), cx);
        }
    }))
    .on_drop(cx.listener(move |this, dragged: &DraggedPlaylistRow, _, cx| {
        if let Some(to) = this.playlist_view.drag.take().and_then(|(_, gap)| drop_target(dragged.from, gap)) {
            this.move_playlist_track(&pl_key, dragged.from, to);
        }
        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Playlist)), cx);
    }))
}

/// Accent line + dot marking where a dragged row will land (above or below this row).
pub fn playlist_insert_line(top: bool, p: Palette) -> Div {
    div()
        .absolute()
        .left(p.px(COL_IDX_W - 10.0))
        .right(p.px(4.0))
        .when(top, |el| el.top(p.px(-5.0)))
        .when(!top, |el| el.bottom(p.px(-5.0)))
        .h(p.px(10.0))
        .flex()
        .items_center()
        .child(div().size(p.px(10.0)).rounded(p.r(999.0)).border_2().border_color(p.accent).bg(p.canvas).flex_shrink_0())
        .child(div().flex_1().h(p.px(2.0)).rounded(p.r(999.0)).bg(p.accent))
}

pub fn render_row_popover(app: &OrbisApp, pl: &Playlist, idx: usize, tr: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let can_reorder = pl.smart.is_none() && app.playlist_table.custom_order();
    let liked = app.is_liked(&tr.id);
    let (k1, k_up, k_dn, k_rm) = (pl.key.clone(), pl.key.clone(), pl.key.clone(), pl.key.clone());
    let (t_play, t_next, t_q, t_lk, t_pl, t_tag, t_rm, alb_k) =
        (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.cluster_key());

    let item = |id: String, ico: &'static str, lbl: &'static str, danger: bool, action: Box<dyn Fn(&mut OrbisApp)>, cx: &mut Context<'_, OrbisApp>| {
        menu_item(
            id,
            ico,
            lbl,
            danger,
            p,
            move |this, _| {
                this.playlist_view.close_menus();
                action(this)
            },
            cx,
        )
    };

    let mut items = vec![
        item(format!("prm-p-{idx}"), "play-fill", t(loc, "hero.play"), false, Box::new(move |a| a.play_playlist(&k1, Some(&t_play), false)), cx),
        item(format!("prm-n-{idx}"), "list-music", t(loc, "queue.play_next"), false, Box::new(move |a| a.play_track_next(&t_next)), cx),
        item(format!("prm-q-{idx}"), "plus", t(loc, "modal.add_to_queue"), false, Box::new(move |a| a.enqueue(&t_q)), cx),
    ];
    if can_reorder && idx > 0 {
        items.push(item(format!("prm-u-{idx}"), "arrow-up", t(loc, "queue.move_up"), false, Box::new(move |a| a.move_playlist_track(&k_up, idx, idx - 1)), cx));
    }
    if can_reorder && idx + 1 < pl.songs.len() {
        items.push(item(
            format!("prm-d-{idx}"),
            "arrow-down",
            t(loc, "queue.move_down"),
            false,
            Box::new(move |a| a.move_playlist_track(&k_dn, idx, idx + 1)),
            cx,
        ));
    }
    items.push(item(
        format!("prm-l-{idx}"),
        if liked { "heart-fill" } else { "heart" },
        t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }),
        false,
        Box::new(move |a| a.toggle_like(&t_lk)),
        cx,
    ));
    items.push(item(
        format!("prm-pl-{idx}"),
        "plus",
        t(loc, "modal.add_to_playlist"),
        false,
        Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(t_pl.clone()))),
        cx,
    ));
    items.push(item(
        format!("prm-al-{idx}"),
        "disc-3",
        t(loc, "modal.view_album"),
        false,
        Box::new(move |a| {
            a.open_albums();
            a.selected_album = Some(alb_k.clone());
        }),
        cx,
    ));
    items.push(menu_item(
        format!("prm-tag-{idx}"),
        "tag",
        t(loc, "tags.edit_tags"),
        false,
        p,
        move |a, cx| {
            a.playlist_view.close_menus();
            a.open_tag_inspector_for_track(&t_tag, cx);
        },
        cx,
    ));
    if pl.smart.is_none() {
        items.push(menu_sep(p));
        items.push(item(
            format!("prm-rm-{idx}"),
            "trash-2",
            t(loc, "playlist.remove_track"),
            true,
            Box::new(move |a| a.remove_track_from_playlist(&k_rm, idx, &t_rm)),
            cx,
        ));
    }

    let card = menu_card(format!("pl-row-pop-{idx}"), p, cx).children(items);
    anchored_menu(30.0, card, p)
}
