use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::state::TableScope;
use crate::tracks::table_header::{COL_ALBUM_GROW, COL_ARTIST_GROW, COL_HEART_W, COL_IDX_W, COL_OPT_W, COL_TRACK_GROW};
use gpui::{Context, FontWeight, InteractiveElement, ParentElement, Pixels, Rgba, SharedString, StatefulInteractiveElement, Styled, canvas, div, prelude::*};
use orbis_types::{LocaleId, Track};
use std::cell::Cell;
use std::rc::Rc;

pub(super) type TrackRowCells = (gpui::Stateful<gpui::Div>, Pixels, Rc<Cell<f32>>, Rc<Cell<f32>>);

#[allow(clippy::too_many_arguments)]
pub(super) fn render_title_group(
    scope: TableScope,
    tr: &Track,
    uid: &str,
    row_key: &str,
    track_min: f32,
    is_current: bool,
    liked: bool,
    has_index: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> TrackRowCells {
    let tid_like = tr.id.clone();

    let track_cell = div()
        .flex_1()
        .min_w(p.px(track_min))
        .px(p.px(10.0))
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .overflow_hidden()
        .child(div().size(p.px(44.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(tr, p.r(6.0))))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_h(p.px(42.0))
                .overflow_hidden()
                .text_size(p.text(13.6))
                .line_height(p.px(19.0))
                .font_weight(if is_current { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_current { p.accent } else { p.ink })
                .child(tr.title.clone()),
        );

    let heart_cell = div().w(p.px(COL_HEART_W)).flex_shrink_0().flex().items_center().justify_center().child(
        div()
            .id(SharedString::from(format!("tr-like-{uid}")))
            .icon_tip(t(app.session.locale, "menu.bar.toggle_fav"), p)
            .size(p.px(30.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5 * p.m.zoom, if liked { p.accent } else { Rgba { a: 0.48, ..p.accent } }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_like_now(&tid_like, cx);
            })),
    );

    // Title + heart: one column (matches the header). Resting on it for 1s reveals the action bar beside it.
    let col_w = app.table_view(scope).title_col_w.clone();
    let hover_key = row_key.to_string();
    let mut title_group = div()
        .id(SharedString::from(format!("tr-title-{uid}")))
        .relative()
        .flex_1()
        .flex_basis(p.px(COL_HEART_W))
        .min_w(p.px(track_min + COL_HEART_W))
        .h_full()
        .flex()
        .items_center()
        .child(canvas(move |b, _, _| col_w.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().size_full())
        .child(track_cell)
        // Every Favorites row is liked, so the heart says nothing there (unlike stays in the row menu).
        .when(scope != TableScope::Favorites, |d| d.child(heart_cell))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if !*hovered {
                let tv = this.table_view_mut(scope);
                if tv.title_hover.as_deref() == Some(hover_key.as_str()) {
                    tv.title_hover = None;
                }
                return;
            }
            this.table_view_mut(scope).title_hover = Some(hover_key.clone());
            let key = hover_key.clone();
            cx.spawn(async move |this, cx| {
                gpui::Timer::after(std::time::Duration::from_secs(1)).await;
                let _ = this.update(cx, |app, cx| {
                    let tv = app.table_view_mut(scope);
                    if tv.title_hover.as_deref() == Some(key.as_str()) {
                        tv.actions_row = Some(key);
                        app.invalidate(crate::region_views::Dirty::Pages, cx);
                    }
                });
            })
            .detach();
        }));
    title_group.style().flex_grow = Some(COL_TRACK_GROW);
    let tv = app.table_view(scope);
    let after_title = if has_index { p.px(COL_IDX_W) } else { gpui::px(0.0) } + gpui::px(tv.title_col_w.get()) + p.px(6.0);
    // Narrow rows: slide left so the bar ends before the options column (but never past the row start).
    let max_left = gpui::px(tv.row_w.get() - tv.bar_w.get()) - p.px(COL_OPT_W + 6.0);
    let bar_left = after_title.min(max_left).max(gpui::px(0.0));
    (title_group, bar_left, tv.row_w.clone(), tv.bar_w.clone())
}

pub(crate) struct FilterLinkStyle {
    pub size: f32,
    pub max_h: Option<f32>,
    pub color: Rgba,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_filter_link_cell(
    id: &str,
    label: String,
    tip: &'static str,
    style: FilterLinkStyle,
    on_filter: impl Fn(&mut OrbisApp) + 'static,
    on_detail: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let group = SharedString::from(format!("{id}-grp"));
    let link_id = SharedString::from(format!("{id}-link"));
    div()
        .id(SharedString::from(id.to_string()))
        .group(group.clone())
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .items_center()
        .gap(p.px(4.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_filter(this);
            this.invalidate(crate::region_views::Dirty::Pages, cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .when_some(style.max_h, |el, h| el.max_h(p.px(h)).line_height(p.px(18.0)))
                .when(style.max_h.is_none(), |el| el.truncate())
                .overflow_hidden()
                .text_size(p.text(style.size))
                .text_color(style.color)
                .hover(|s| s.opacity(0.75))
                .child(label),
        )
        .child(
            div()
                .id(link_id)
                .icon_tip(tip, p)
                .size(p.px(20.0))
                .rounded(p.r(6.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group, |s| s.opacity(1.0))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("arrow-up-right", 12.0 * p.m.zoom, p.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    on_detail(this, cx);
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                })),
        )
}

pub(super) fn render_artist_cell(
    scope: TableScope,
    tr: &Track,
    uid: &str,
    artist_min: f32,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let (artist_filter, artist_detail) = (tr.artist.clone(), tr.artist.clone());
    let mut artist_cell = div().flex_1().min_w(p.px(artist_min)).px(p.px(10.0)).overflow_hidden().child(render_filter_link_cell(
        &format!("tr-art-{uid}"),
        tr.artist.clone(),
        t(loc, "modal.view_artist"),
        FilterLinkStyle { size: 13.0, max_h: Some(40.0), color: p.accent },
        move |this| {
            let tv = this.table_view_mut(scope);
            tv.artist_query = artist_filter.clone();
            tv.active_search = None;
        },
        move |this, cx| this.open_artist_detail(&artist_detail, cx),
        p,
        cx,
    ));
    artist_cell.style().flex_grow = Some(COL_ARTIST_GROW);
    artist_cell
}

pub(super) fn render_album_cell(
    scope: TableScope,
    tr: &Track,
    uid: &str,
    album_min: f32,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let (album_filter, album_key) = (tr.album.clone(), tr.cluster_key());
    let mut album_cell = div().flex_1().min_w(p.px(album_min)).px(p.px(10.0)).overflow_hidden().child(render_filter_link_cell(
        &format!("tr-alb-{uid}"),
        tr.album.clone(),
        t(loc, "modal.view_album"),
        FilterLinkStyle { size: 13.0, max_h: Some(40.0), color: p.accent },
        move |this| {
            let tv = this.table_view_mut(scope);
            tv.album_query = album_filter.clone();
            tv.active_search = None;
        },
        move |this, _| {
            this.open_albums();
            this.selected_album = Some(album_key.clone());
        },
        p,
        cx,
    ));
    album_cell.style().flex_grow = Some(COL_ALBUM_GROW);
    album_cell
}
