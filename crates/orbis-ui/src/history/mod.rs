mod ops;
#[cfg(test)]
mod oracle_tests;
mod row;
pub mod state;

pub use state::HistoryViewState;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::page_rows::windowed_rows;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};
use row::{HISTORY_ROW_H, render_history_row, render_history_table_header};
use state::{filter_history, now_unix_secs};

pub fn render_history_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let total = app.session.play_history.len();
    let visible_ids: Vec<u64> =
        filter_history(&app.session.play_history, &app.history_view.filter, |id| app.track_by_id(id)).into_iter().map(|e| e.id).collect();
    let shown = visible_ids.len();
    let has_menu = app.history_view.has_open_menu();
    let now_unix = now_unix_secs();

    let count_text = if shown != total {
        let (s, tot) = (shown.to_string(), total.to_string());
        tf(loc, "history.filtered_plays", &[("shown", &s), ("total", &tot)])
    } else if total == 1 {
        t(loc, "history.one_play").to_string()
    } else {
        let n = total.to_string();
        tf(loc, "history.many_plays", &[("n", &n)])
    };

    let header = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex()
                .items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "history.title")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
        )
        .when(total > 0, |el| {
            el.child(div().flex().items_center().gap(p.px(8.0)).child(render_filter_control(app, p, cx)).child(render_header_menu_btn(app, p, cx)))
        });

    let body = if shown == 0 {
        render_empty_state(total > 0, p, app, cx)
    } else {
        let is_playing = app.is_playing();
        let active_id = app.history_view.active_entry_id;
        windowed_rows(&app.history_view.row_window, shown, p.px(HISTORY_ROW_H), |idx| {
            let found = visible_ids.get(idx).and_then(|&eid| {
                let entry = app.session.play_history.iter().find(|e| e.id == eid)?;
                Some((entry, app.track_by_id(&entry.track_id)?))
            });
            let Some((entry, tr)) = found else { return div().h(p.px(HISTORY_ROW_H)).into_any_element() };
            let is_active = active_id == Some(entry.id) && app.current_track().is_some_and(|c| c.id == tr.id);
            render_history_row(entry, tr, is_active, is_active && is_playing, now_unix, app, p, cx)
        })
        .pb(p.px(36.0))
        .into_any_element()
    };

    let backdrop = div().id("history-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.history_view.close_menus();
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::History)), cx);
        }),
    );

    div()
        .id("history-page")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(header)
        .when(total > 0, |el| el.child(render_history_table_header(app, p)))
        .child(body)
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn render_filter_control(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.history_view;
    if st.filter_active || !st.filter.is_empty() {
        return div()
            .id("history-filter-box")
            .w(p.px(210.0))
            .h(p.px(32.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if st.filter_active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(crate::text_field::field_text(&st.filter, t(loc, "history.filter_placeholder"), st.filter_active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id("history-filter-clear")
                    .icon_tip(t(loc, "tracks.clear_filters"), p)
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.history_view.clear_filter();
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::History)), cx);
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.history_view.filter_active = true;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::History)), cx);
            }))
            .into_any_element();
    }
    div()
        .id("history-filter-btn")
        .icon_tip(t(loc, "albums.filter"), p)
        .size(p.px(32.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("search", 14.0 * p.m.zoom, p.subtle))
        .on_click(cx.listener(|this, _, _, cx| {
            this.history_view.close_menus();
            this.history_view.filter_active = true;
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::History)), cx);
        }))
        .into_any_element()
}

fn render_header_menu_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let open = app.history_view.header_menu_open;
    let popover = open.then(|| {
        let card = menu_card("history-header-popover", p, cx)
            .child(menu_item("hh-play", "play-fill", t(loc, "history.play_recent"), false, p, |a, _| a.play_history_all(false), cx))
            .child(menu_item("hh-shuf", "shuffle", t(loc, "history.shuffle_history"), false, p, |a, _| a.play_history_all(true), cx))
            .child(menu_item("hh-save", "plus", t(loc, "history.save_playlist"), false, p, |a, _| a.save_history_as_playlist(), cx))
            .child(menu_sep(p))
            .child(menu_item("hh-clear", "trash-2", t(loc, "history.clear_all"), true, p, |a, _| a.clear_play_history(), cx));
        anchored_menu(32.0, card, p)
    });

    div()
        .relative()
        .child(
            menu_btn("history-header-menu-btn", 32.0, true, open, p, cx, |this| {
                this.history_view.row_menu_id = None;
                this.history_view.header_menu_open = true;
            })
            .icon_tip(t(loc, "tip.more"), p),
        )
        .when_some(popover, |el, pop| el.child(pop))
        .into_any_element()
}

fn render_empty_state(has_history: bool, p: Palette, app: &OrbisApp, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let title = t(loc, if has_history { "history.empty_filtered" } else { "history.empty_title" });
    let btn_lbl = t(loc, if has_history { "tracks.clear_filters" } else { "favs.browse_tracks" });
    div()
        .w_full()
        .py(p.px(64.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(10.0))
        .child(icon_svg("history", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title))
        .when(!has_history, |el| el.child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "history.empty_desc"))))
        .child(
            div()
                .id("history-empty-cta")
                .mt(p.px(6.0))
                .h(p.px(34.0))
                .px(p.px(16.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_history {
                        this.history_view.clear_filter();
                    } else {
                        this.open_tracks();
                    }
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                })),
        )
        .into_any_element()
}
