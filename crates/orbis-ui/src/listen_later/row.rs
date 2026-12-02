use super::state::{format_added_ago, item_uid};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{ListenLaterItem, ListenLaterKind};

pub(super) fn render_item_row(app: &OrbisApp, idx: usize, item: &ListenLaterItem, now_unix: u64, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
