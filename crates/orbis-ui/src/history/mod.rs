mod ops;
mod row;
pub mod state;

pub use state::HistoryViewState;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*, rgb, rgba, uniform_list,
};
use row::{render_history_row, render_history_table_header};
use state::{filter_history, now_unix_secs};

pub fn render_history_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let total = app.session.play_history.len();
    let visible_ids: Vec<u64> = filter_history(&app.session.play_history, &app.history_view.filter, |id| app.track_by_id(id))
        .into_iter()
        .map(|e| e.id)
        .collect();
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
        .mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(18.0))
        .flex().items_center().justify_between().gap(p.px(16.0))
        .child(
            div().flex().items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "history.title")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
        )
        .when(total > 0, |el| {
            el.child(
                div().flex().items_center().gap(p.px(8.0))
                    .child(render_filter_control(app, p, cx))
                    .child(render_header_menu_btn(app, p, cx)),
            )
        });

    let body = if shown == 0 {
        div()
            .id("history-empty-scroll")
            .flex_1().min_h(p.px(0.0)).w_full().overflow_y_scroll()
            .child(render_empty_state(total > 0, p, app, cx))
            .into_any_element()
    } else {
        uniform_list(
            "history-rows-scroll",
            shown,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let is_playing = this.is_playing();
                let active_id = this.history_view.active_entry_id;
                let mut rows = Vec::with_capacity(range.len());
                for idx in range {
                    if let Some(&eid) = visible_ids.get(idx)
                        && let Some(entry) = this.session.play_history.iter().find(|e| e.id == eid)
                        && let Some(tr) = this.track_by_id(&entry.track_id)
                    {
                        let is_active = active_id == Some(eid)
                            && this.current_track().is_some_and(|c| c.id == tr.id);
                        rows.push(render_history_row(entry, tr, is_active, is_active && is_playing, now_unix, this, p, cx));
                    }
                }
                rows
            }),
        )
        .flex_1().min_h(p.px(0.0)).w_full().pb(p.px(36.0))
        .into_any_element()
    };

    let backdrop = div()
        .id("history-popover-backdrop")
        .absolute().inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.history_view.close_menus();
            cx.notify();
        }));

    div()
        .id("history-page")
        .relative().flex_1().min_h(p.px(0.0)).w_full().overflow_hidden().flex().flex_col()
        .child(div().flex_shrink_0().child(header))
        .when(total > 0, |el| el.child(div().flex_shrink_0().child(render_history_table_header(app, p))))
        .child(body)
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn render_filter_control(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.history_view;
    if st.filter_active || !st.filter.is_empty() {
        return div()
            .id("history-filter-box")
            .w(p.px(210.0)).h(p.px(32.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate()
                            .child(if st.filter.is_empty() { t(loc, "history.filter_placeholder").to_string() } else { st.filter.clone() }),
                    )
                    .when(st.filter_active, |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div()
                    .id("history-filter-clear")
                    .size(p.px(18.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.history_view.clear_filter();
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.history_view.filter_active = true; cx.notify(); }))
            .into_any_element();
    }
    div()
        .id("history-filter-btn")
        .size(p.px(32.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
        .flex().items_center().justify_center().cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("search", 14.0 * p.m.zoom, p.subtle))
        .on_click(cx.listener(|this, _, _, cx| {
            this.history_view.close_menus();
            this.history_view.filter_active = true;
            cx.notify();
        }))
        .into_any_element()
}

fn render_header_menu_btn(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let open = app.history_view.header_menu_open;
    let menu_item = |id: &'static str, ico: &'static str, lbl: &'static str, danger: bool, action: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
        let tone = if danger { rgb(0xf87171) } else { p.ink };
        let ico_tone = if danger { rgb(0xf87171) } else { p.accent };
        div()
            .id(id)
            .w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
            .flex().items_center().gap(p.px(9.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
            .child(div().text_size(p.text(12.6)).text_color(tone).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                action(this);
                cx.notify();
            }))
    };

    let popover = open.then(|| {
        let card = div()
            .id("history-header-popover")
            .absolute().top(p.px(38.0)).right_0().w(p.px(214.0)).p(p.px(6.0))
            .rounded(p.r(12.0)).bg(p.modal).border(p.bw()).border_color(p.edge).shadow_lg()
            .flex().flex_col().gap(p.px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(menu_item("hh-play", "play-fill", t(loc, "history.play_recent"), false, |a| a.play_history_all(false), cx))
            .child(menu_item("hh-shuf", "shuffle", t(loc, "history.shuffle_history"), false, |a| a.play_history_all(true), cx))
            .child(menu_item("hh-save", "plus", t(loc, "history.save_playlist"), false, OrbisApp::save_history_as_playlist, cx))
            .child(div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge))
            .child(menu_item("hh-clear", "trash-2", t(loc, "history.clear_all"), true, OrbisApp::clear_play_history, cx));
        deferred(card).with_priority(3)
    });

    div()
        .relative()
        .child(
            div()
                .id("history-header-menu-btn")
                .size(p.px(32.0)).rounded(p.r(999.0)).border(p.bw()).border_color(if open { p.accent } else { p.edge })
                .bg(if open { p.active_glass } else { rgba(0x00000000) })
                .flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if open { p.accent } else { p.subtle }))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.history_view.row_menu_id = None;
                    this.history_view.header_menu_open = !this.history_view.header_menu_open;
                    cx.notify();
                })),
        )
        .when_some(popover, |el, pop| el.child(pop))
        .into_any_element()
}

fn render_empty_state(has_history: bool, p: Palette, app: &OrbisApp, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let title = t(loc, if has_history { "history.empty_filtered" } else { "history.empty_title" });
    let btn_lbl = t(loc, if has_history { "tracks.clear_filters" } else { "favs.browse_tracks" });
    div()
        .w_full().py(p.px(64.0)).flex().flex_col().items_center().gap(p.px(10.0))
        .child(icon_svg("history", 30.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title))
        .when(!has_history, |el| el.child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "history.empty_desc"))))
        .child(
            div()
                .id("history-empty-cta")
                .mt(p.px(6.0)).h(p.px(34.0)).px(p.px(16.0)).rounded(p.r(999.0))
                .bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().cursor_pointer()
                .text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).child(btn_lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_history { this.history_view.clear_filter(); } else { this.open_tracks(); }
                    cx.notify();
                })),
        )
        .into_any_element()
}
