use super::state::TableScope;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div, prelude::*};

pub(super) fn render_format_select_popover(scope: TableScope, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let loc = app.session.locale;
    let st = app.table_view(scope);
    let q = st.format_search.trim().to_lowercase();
    let active = st.focus_format.as_deref();
    let fmt_counts = app.pages.facets().map(|f| f.formats.as_slice()).unwrap_or_default();

    let mut opts: Vec<(String, String)> =
        vec![("lossless".into(), t(loc, "tracks.focus_lossless").to_string()), ("hires".into(), t(loc, "tracks.focus_hires").to_string())];
    for (fmt, cnt) in fmt_counts {
        opts.push((fmt.clone(), format!("{fmt} ({cnt})")));
    }

    let search_bar = div()
        .w_full()
        .h(p.px(30.0))
        .px(p.px(8.0))
        .mb(p.px(4.0))
        .rounded(p.r(8.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.accent)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("search", 12.5 * p.m.zoom, p.subtle))
        .child(crate::text_field::field_text(&st.format_search, t(loc, "tracks.filter_placeholder"), true, 12.5, p).text_size(p.text(12.2)))
        .when(!st.format_search.is_empty(), |el| {
            el.child(
                div()
                    .id("fmt-pop-clr")
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.table_view_mut(scope).format_search.clear();
                        this.invalidate(Dirty::Pages, cx);
                    })),
            )
        });

    let mut rows: Vec<AnyElement> = opts
        .into_iter()
        .filter(|(k, lbl)| q.is_empty() || k.to_lowercase().contains(&q) || lbl.to_lowercase().contains(&q))
        .map(|(key, lbl)| {
            let on = active.is_some_and(|v| v.eq_ignore_ascii_case(&key));
            div()
                .id(("fmt-opt", orbis_types::fnv1a(key.as_bytes())))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(6.5))
                .rounded(p.r(7.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .size(p.px(14.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |el| el.child(icon_svg("check", 13.0 * p.m.zoom, p.accent))),
                )
                .child(div().flex_1().min_w(p.px(0.0)).truncate().text_size(p.text(12.5)).text_color(if on { p.accent } else { p.ink }).child(lbl))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let tv = this.table_view_mut(scope);
                    tv.focus_format = if on { None } else { Some(key.clone()) };
                    tv.close_popovers();
                    this.invalidate(Dirty::Pages, cx);
                }))
                .into_any_element()
        })
        .collect();

    if active.is_some() && q.is_empty() {
        rows.insert(
            0,
            div()
                .id("fmt-opt-all")
                .w_full()
                .px(p.px(10.0))
                .py(p.px(6.5))
                .rounded(p.r(7.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon_svg("x", 13.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(12.5)).text_color(p.ink).child(t(loc, "tracks.clear_filters")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let tv = this.table_view_mut(scope);
                    tv.focus_format = None;
                    tv.close_popovers();
                    this.invalidate(Dirty::Pages, cx);
                }))
                .into_any_element(),
        );
    }

    let card = div()
        .id("tracks-fmt-popover")
        .absolute()
        .top(p.px(34.0))
        .right_0()
        .w(p.px(218.0))
        .max_h(p.px(290.0))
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
        .child(search_bar)
        .child(div().id("fmt-pop-list").overflow_y_scroll().max_h(p.px(230.0)).flex().flex_col().gap(p.px(2.0)).children(rows));
    deferred(card).with_priority(3).into_any_element()
}
