mod header;
pub(crate) mod ops;
pub mod state;

pub use state::ListenLaterViewState;

use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, deferred,
    div, prelude::*,
};
use header::{render_listen_later_hero, render_listen_later_toolbar};
use orbis_types::{ListenLaterItem, ListenLaterKind};
use state::{filter_listen_later, format_added_ago, item_uid, now_unix_secs};

pub fn render_listen_later_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let total = app.session.listen_later.len();
    let visible = filter_listen_later(&app.session.listen_later, app.listen_later_view.kind_filter, &app.listen_later_view.filter);
    let shown = visible.len();
    let has_menu = app.listen_later_view.has_open_menu();
    let now_unix = now_unix_secs();

    let mut rows = Vec::with_capacity(shown);
    for (idx, item) in visible.iter().enumerate() {
        rows.push(render_item_row(app, idx, item, now_unix, p, cx));
    }

    let backdrop = div().id("later-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.listen_later_view.close_menus();
            cx.notify();
        }),
    );

    div()
        .id("listen-later-page")
        .relative()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(render_listen_later_hero(app, total, shown, p, cx))
        .child(render_listen_later_toolbar(app, total, p, cx))
        .when(rows.is_empty(), |el| el.child(render_empty_state(total > 0, app, p, cx)))
        .when(!rows.is_empty(), |el| el.child(div().w_full().flex().flex_col().children(rows)))
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn render_item_row(app: &OrbisApp, idx: usize, item: &ListenLaterItem, now_unix: u64, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let has_menu = app.listen_later_view.has_open_menu();
    let all_resolved = app.listen_later_resolved();
    let pos = app.session.listen_later.iter().position(|it| it.kind == item.kind && it.key == item.key);
    let resolved: &[String] = pos.map_or(&[], |i| &all_resolved.per_item[i]);
    let lead =
        resolved.iter().filter_map(|id| app.track_by_id(id)).find(|t| t.cover_path.is_some()).or_else(|| resolved.first().and_then(|id| app.track_by_id(id)));
    let cur_id = app.current_track().map(|c| c.id.as_str()).unwrap_or("");
    let is_live = app.is_playing() && resolved.iter().any(|id| id == cur_id);
    let is_track = item.kind == ListenLaterKind::Track;
    let is_current = is_track && item.key == cur_id;

    let kind_label = match item.kind {
        ListenLaterKind::Track => t(loc, "later.kind_track"),
        ListenLaterKind::Album => t(loc, "later.kind_album"),
        ListenLaterKind::Artist => t(loc, "later.kind_artist"),
    };
    let tr_n = resolved.len().to_string();
    let subtitle = match item.kind {
        ListenLaterKind::Track => item.subtitle.clone(),
        ListenLaterKind::Album => format!("{} · {}", item.subtitle, tf(loc, "modal.tracks_count", &[("n", &tr_n)])),
        ListenLaterKind::Artist => tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
    };

    let seed = item_uid(item.kind, &item.key);
    let (kind, k_play, k_alb, k_rem) = (item.kind, item.key.clone(), item.key.clone(), item.key.clone());
    let item_q = item.clone();
    let row_key = format!("later-row-{idx}");
    let show_bar = is_track && app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let k_bar = item.key.clone();

    div()
        .id(SharedString::from(row_key.clone()))
        .relative()
        .min_h(p.px(62.0))
        .py(p.px(8.0))
        .px(p.px(8.0))
        .bg(if is_current { gpui::Rgba { a: 0.13, ..p.accent } } else { gpui::rgba(0x00000000) })
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
        .when(is_track, |el| el.on_hover(bind_row_hover(row_key.clone(), cx)))
        .child(
            div()
                .id(SharedString::from(format!("later-main-{idx}")))
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .cursor_pointer()
                .child(div().size(p.px(44.0)).rounded(p.r(8.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_cover_fill(
                    lead.and_then(|t| t.cover_path.as_deref()),
                    &lead.map_or(std::borrow::Cow::Borrowed(seed.as_str()), crate::cover::track_cover_seed),
                    p.r(8.0),
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(2.0))
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_live { p.accent } else { p.ink })
                                .truncate()
                                .child(if is_live { format!("{}  ♪", item.title) } else { item.title.clone() }),
                        )
                        .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(subtitle)),
                )
                // Track rows behave like the Tracks page: click opens detail, playing lives in the hover bar.
                .on_click(cx.listener(move |this, _, _, cx| {
                    if kind == ListenLaterKind::Track {
                        this.open_track_detail(&k_play, cx);
                    } else {
                        this.play_listen_later_item(kind, &k_play);
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .px(p.px(8.0))
                .py(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex_shrink_0()
                .text_size(p.text(10.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(kind_label),
        )
        .when(app.layout.show_track_row_album(), |el| {
            el.child(div().w(p.px(88.0)).flex_shrink_0().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format_added_ago(
                item.added_at_unix,
                now_unix,
                loc,
            )))
        })
        .when(kind == ListenLaterKind::Album, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("later-open-alb-{idx}")))
                    .icon_tip(t(loc, "modal.view_album"), p)
                    .size(p.px(30.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_bg))
                    .child(icon_svg("disc-3", 14.5 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_albums();
                        this.selected_album = Some(k_alb.clone());
                        cx.notify();
                    })),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("later-q-{idx}")))
                .icon_tip(t(loc, "modal.add_to_queue"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(icon_svg("list-music", 14.5 * p.m.zoom, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let ids = this.resolve_listen_later_tracks(&item_q);
                    this.enqueue_listen_later_ids(ids);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("later-done-{idx}")))
                .icon_tip(t(loc, "later.remove_track"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(icon_svg("check", 14.5 * p.m.zoom, p.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.remove_listen_later(kind, &k_rem);
                    cx.notify();
                })),
        )
        // Sits left of the queue + done buttons (2 x 30px + 2 x 12px gap + 8px padding), over the badge/date.
        .when(show_bar && !has_menu, |el| {
            el.child(render_row_hover_actions(
                &row_key,
                &item.key,
                is_live,
                92.0,
                move |a| a.play_listen_later_item(ListenLaterKind::Track, &k_bar),
                app,
                p,
                cx,
            ))
        })
        .into_any_element()
}

fn render_empty_state(filtered: bool, app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    if filtered {
        return div()
            .w_full()
            .py(p.px(64.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(12.0))
            .child(icon_svg("clock-check", 28.0 * p.m.zoom, p.muted))
            .child(div().text_size(p.text(14.0)).text_color(p.subtle).child(t(loc, "later.empty_filtered")))
            .child(
                div()
                    .id("later-clear-filter-cta")
                    .h(p.px(34.0))
                    .px(p.px(16.0))
                    .rounded(p.r(999.0))
                    .bg(p.active_glass)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .text_size(p.text(12.6))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(t(loc, "albums.clear_filters"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.listen_later_view.kind_filter = state::ListenLaterFilterKind::All;
                        this.listen_later_view.clear_filter();
                        cx.notify();
                    })),
            )
            .into_any_element();
    }

    div()
        .w_full()
        .py(p.px(76.0))
        .px(p.px(20.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(div().text_size(p.text(20.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "later.empty_title")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(13.5)).text_color(p.subtle).child(t(loc, "later.empty_prefix")))
                .child(
                    div()
                        .size(p.px(22.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("clock-check", 13.0 * p.m.zoom, p.accent)),
                )
                .child(div().text_size(p.text(13.5)).text_color(p.subtle).child(t(loc, "later.empty_suffix"))),
        )
        .child(
            div()
                .mt(p.px(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("later-go-albums")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("disc-3", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "nav.albums")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_albums();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("later-go-tracks")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("music-2", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "nav.tracks")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tracks();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
