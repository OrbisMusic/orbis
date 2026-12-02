use super::{PageInfo, library_page_query};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::listen_later::state::{format_added_ago, now_unix_secs};
use crate::nav_history::NavLocation;
use crate::playlist::state::playlist_all;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgb,
};
use orbis_types::Bookmark;
use orbis_types::library_query::LibraryQuery;

/// Bookmarks whose size is read; the list is the user's own, so this is far above a real one.
const MAX_COUNTED: usize = 200;

fn thumb(info: Option<&PageInfo>, size: f32, p: Palette) -> AnyElement {
    let base = div().size(p.px(size)).rounded(p.r(9.0)).overflow_hidden().flex_shrink_0().flex().items_center().justify_center();
    match info {
        Some(PageInfo { cover: Some((path, seed)), .. }) => base.bg(p.card).child(render_cover_fill(path.as_deref(), seed, p.r(9.0))).into_any_element(),
        Some(PageInfo { tint: Some(hex), icon, .. }) => base.bg(rgb(*hex)).child(icon_svg(icon, size * 0.42 * p.m.zoom, rgb(0xffffff))).into_any_element(),
        Some(PageInfo { icon, .. }) => {
            base.bg(p.badge_bg).border(p.bw()).border_color(p.badge_border).child(icon_svg(icon, size * 0.42 * p.m.zoom, p.accent)).into_any_element()
        }
        None => base.bg(p.card).border(p.bw()).border_color(p.edge).child(icon_svg("bookmark", size * 0.42 * p.m.zoom, p.muted)).into_any_element(),
    }
}

pub fn render_bookmarks_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // Library pages and playlists are counted by the catalog, once per change.
    let queries: Vec<LibraryQuery> = app
        .session
        .bookmarks
        .iter()
        .filter_map(|b| NavLocation::parse(&b.route))
        .filter_map(|l| match &l.nav {
            ActiveNav::Playlist(key) => Some(playlist_all(key)),
            _ => library_page_query(&l),
        })
        .take(MAX_COUNTED)
        .collect();
    after_render(cx, move |pages, cx| queries.into_iter().for_each(|q| pages.want_summary(q, cx)));
    let n = app.session.bookmarks.len();
    let now = now_unix_secs();
    let n_s = n.to_string();

    let header = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .flex()
        .items_end()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(16.0))
                .child(
                    div()
                        .size(p.px(56.0))
                        .rounded(p.r(14.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("bookmark-fill", 24.0 * p.m.zoom, p.accent)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(p.px(3.0))
                        .child(div().text_size(p.text(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.bookmarks")))
                        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(tf(loc, "bookmarks.count", &[("n", &n_s)]))),
                ),
        )
        .child(
            div().flex().items_center().gap(p.px(6.0)).text_size(p.text(11.8)).text_color(p.muted).child(kbd("⌘D", p)).child(t(loc, "bookmarks.shortcut_hint")),
        );

    let rows: Vec<AnyElement> = app.session.bookmarks.iter().enumerate().map(|(i, b)| render_row(app, i, b, now, p, cx)).collect();

    div()
        .id("bookmarks-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(header)
        .when(rows.is_empty(), |el| el.child(render_empty(app, p)))
        .when(!rows.is_empty(), |el| el.child(div().w_full().border_t(p.bw()).border_color(p.edge).flex().flex_col().children(rows)))
        .into_any_element()
}

fn kbd(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .px(p.px(6.0))
        .py(p.px(1.5))
        .rounded(p.r(5.0))
        .border(p.bw())
        .border_color(p.edge)
        .bg(p.card)
        .text_size(p.text(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.subtle)
        .child(label)
}

fn render_row(app: &OrbisApp, idx: usize, b: &Bookmark, now: u64, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let target = NavLocation::parse(&b.route);
    let info = target.as_ref().and_then(|l| app.describe_location(l));
    // A library page's answer is on its way: its saved title stands in, not "unavailable".
    let available = info.is_some() || target.as_ref().is_some_and(|l| app.location_exists(l));
    let is_here = target.as_ref() == Some(&app.current_location());
    let (title, subtitle) = match &info {
        Some(i) => (i.title.clone(), i.subtitle.clone()),
        None if available => (b.title.clone(), b.subtitle.clone()),
        None => (b.title.clone(), t(loc, "bookmarks.unavailable").to_string()),
    };
    let group = SharedString::from(format!("bm-row-{idx}"));
    let (r_open, r_rm) = (b.route.clone(), b.route.clone());

    div()
        .id(SharedString::from(format!("bm-row-{idx}")))
        .group(group.clone())
        .w_full()
        .min_h(p.px(66.0))
        .px(p.px(10.0))
        .py(p.px(10.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .when(available, |el| el.cursor_pointer().hover(|s| s.bg(Rgba { a: 0.08, ..p.accent })))
        .when(!available, |el| el.opacity(0.6))
        .child(thumb(info.as_ref(), 46.0, p))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(div().text_size(p.text(14.0)).font_weight(FontWeight::MEDIUM).text_color(if is_here { p.accent } else { p.ink }).truncate().child(title))
                .child(div().text_size(p.text(12.0)).text_color(if available { p.muted } else { rgb(0xf87171) }).truncate().child(subtitle)),
        )
        .when(app.layout.show_track_row_album(), |el| {
            el.child(div().w(p.px(96.0)).flex_shrink_0().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format_added_ago(
                b.added_at_unix,
                now,
                loc,
            )))
        })
        .child(
            div()
                .id(SharedString::from(format!("bm-rm-{idx}")))
                .icon_tip(t(loc, "widgets.remove"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(if available { 0.0 } else { 1.0 })
                .group_hover(group.clone(), |s| s.opacity(1.0))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("x", 14.0 * p.m.zoom, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.remove_bookmark(&r_rm);
                    this.invalidate_each(
                        [crate::region_views::Dirty::stage_page(), crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Titlebar)],
                        cx,
                    );
                })),
        )
        .child(
            div()
                .w(p.px(18.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .opacity(0.0)
                .when(available, |el| el.group_hover(group, |s| s.opacity(1.0)))
                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, p.subtle)),
        )
        .when(available, |el| {
            el.on_click(cx.listener(move |this, _, _, cx| {
                this.open_bookmark(&r_open, cx);
                this.invalidate(crate::region_views::Dirty::Nav, cx);
            }))
        })
        .into_any_element()
}

fn render_empty(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .py(p.px(80.0))
        .px(p.px(20.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(64.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("bookmark", 26.0 * p.m.zoom, p.accent)),
        )
        .child(div().text_size(p.text(19.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "bookmarks.empty_title")))
        .child(div().max_w(p.px(420.0)).text_center().text_size(p.text(13.2)).text_color(p.subtle).child(t(loc, "bookmarks.empty_desc")))
        .child(
            div()
                .mt(p.px(4.0))
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .text_size(p.text(12.0))
                .text_color(p.muted)
                .child(kbd("⌘D", p))
                .child(t(loc, "bookmarks.shortcut_hint")),
        )
        .into_any_element()
}
