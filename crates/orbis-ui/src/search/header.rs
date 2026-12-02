use super::input_box::{handle_search_mouse_down, render_search_input_canvas};
use super::state::{PreviewStatus, SearchScope, SourceFilter};
use crate::assets::{icon_svg, render_spinner};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, StatefulInteractiveElement, Styled,
    div, prelude::*, rgba,
};

pub fn render_search_header(app: &OrbisApp, offline_count: usize, online_count: usize, secs: f32, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.search_view;
    let has_committed = !st.committed_query.trim().is_empty();
    let active_dls = st.active_download_count();
    let (off_s, on_s) = (offline_count.to_string(), online_count.to_string());

    let title_row = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(14.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "search.title")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .when(has_committed, |el| {
                    el.child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.0)).text_color(p.muted).child(tf(
                        loc,
                        "search.summary_counts",
                        &[("offline", &off_s), ("online", &on_s)],
                    )))
                }),
        )
        .when(active_dls > 0, |el| {
            let n = active_dls.to_string();
            el.child(
                div()
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .child(render_spinner(13.0, secs, p.edge, p.accent))
                    .child(div().text_size(p.text(11.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tf(
                        loc,
                        "search.downloading_count",
                        &[("n", &n)],
                    ))),
            )
        });

    let search_bar = div()
        .id("search-page-input")
        .relative()
        .w_full()
        .h(p.px(48.0))
        .px(p.px(16.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(if st.input_focused { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .cursor_text()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                handle_search_mouse_down(this, ev, cx);
            }),
        )
        .child(if st.online_loading {
            render_spinner(17.0, secs, p.edge, p.accent)
        } else {
            icon_svg("search", 17.5 * p.m.zoom, if st.input_focused { p.accent } else { p.muted }).into_any_element()
        })
        .child(render_search_input_canvas(app, p, cx))
        .when(!st.query.is_empty(), |el| {
            el.child(
                div()
                    .id("search-page-clear")
                    .icon_tip(t(loc, "tip.clear"), p)
                    .size(p.px(26.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon_svg("x", 14.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.search_view.clear_query();
                        this.search_view.input_focused = true;
                        cx.notify();
                    })),
            )
        })
        .when_some(app.shortcut_chord("nav.search"), |el, chord| {
            el.child(
                div()
                    .px(p.px(7.0))
                    .py(p.px(2.5))
                    .rounded(p.r(6.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child(crate::shortcuts::display(&chord)),
            )
        });

    let scope_pill = |id: &'static str, label: String, active: bool, target: SearchScope, cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .h(p.px(30.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .bg(if active { p.primary_btn } else { p.card })
            .border(p.bw())
            .border_color(if active { p.primary_btn } else { p.edge })
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(|s| if active { s.opacity(0.92) } else { s.border_color(p.accent).bg(p.active_glass) })
            .text_size(p.text(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { p.primary_ink } else { p.subtle })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.search_view.scope = target;
                if target != SearchScope::Offline && !this.search_view.query.trim().is_empty() && this.search_view.online_items.is_empty() {
                    this.on_search_query_changed(true, cx);
                }
                cx.notify();
            }))
    };

    let src_pill = |id: &'static str, label: &'static str, target: SourceFilter, cx: &mut Context<OrbisApp>| {
        let active = st.source == target;
        div()
            .id(id)
            .h(p.px(28.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(if active { p.badge_bg } else { rgba(0x00000000) })
            .border(p.bw())
            .border_color(if active { p.badge_border } else { p.edge })
            .flex()
            .items_center()
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.4))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active { p.accent } else { p.muted })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.search_view.source != target {
                    this.search_view.source = target;
                    this.on_search_query_changed(true, cx);
                    cx.notify();
                }
            }))
    };

    let lossless_btn = div()
        .id("search-lossless-toggle")
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .bg(if st.lossless_only { Rgba { a: 0.22, ..p.accent } } else { rgba(0x00000000) })
        .border(p.bw())
        .border_color(if st.lossless_only { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(icon_svg("disc-3", 12.0 * p.m.zoom, if st.lossless_only { p.accent } else { p.muted }))
        .child(
            div()
                .text_size(p.text(11.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if st.lossless_only { p.accent } else { p.subtle })
                .child(t(loc, "search.lossless_only")),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.search_view.lossless_only = !this.search_view.lossless_only;
            this.on_search_query_changed(true, cx);
            cx.notify();
        }));

    let all_lbl = t(loc, "search.scope_all").to_string();
    let off_lbl = if has_committed { format!("{} ({offline_count})", t(loc, "search.scope_offline")) } else { t(loc, "search.scope_offline").to_string() };
    let on_lbl = if has_committed { format!("{} ({online_count})", t(loc, "search.scope_online")) } else { t(loc, "search.scope_online").to_string() };

    let filter_bar = div()
        .mt(p.px(12.0))
        .pb(p.px(12.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .child(scope_pill("scope-all", all_lbl, st.scope == SearchScope::All, SearchScope::All, cx))
                .child(scope_pill("scope-off", off_lbl, st.scope == SearchScope::Offline, SearchScope::Offline, cx))
                .child(scope_pill("scope-on", on_lbl, st.scope == SearchScope::Online, SearchScope::Online, cx)),
        )
        .when(st.scope != SearchScope::Offline, |el| {
            el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(6.0))
                    .child(src_pill("src-all", t(loc, "search.source_all"), SourceFilter::All, cx))
                    .child(src_pill("src-ia", "Internet Archive", SourceFilter::InternetArchive, cx))
                    .child(src_pill("src-jam", "Jamendo CC", SourceFilter::Jamendo, cx))
                    .child(src_pill("src-wm", "Wikimedia", SourceFilter::Wikimedia, cx))
                    .child(lossless_btn),
            )
        });

    let preview_banner = match &st.preview {
        PreviewStatus::Idle => None,
        PreviewStatus::Buffering { title, artist, .. } => Some((true, title.clone(), artist.clone())),
        PreviewStatus::Playing { title, artist, .. } => Some((false, title.clone(), artist.clone())),
    }
    .map(|(buffering, title, artist)| {
        div()
            .mt(p.px(10.0))
            .px(p.px(14.0))
            .py(p.px(8.0))
            .rounded(p.r(10.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(if buffering {
                        render_spinner(13.0, secs, p.edge, p.accent)
                    } else {
                        div().size(p.px(8.0)).rounded(p.r(999.0)).bg(p.accent).into_any_element()
                    })
                    .child(
                        div()
                            .text_size(p.text(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(t(loc, if buffering { "search.preview_buffering" } else { "search.preview_live" })),
                    )
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(p.ink).truncate().child(format!("{title} — {artist}"))),
            )
            .child(
                div()
                    .id("search-preview-stop")
                    .h(p.px(26.0))
                    .px(p.px(10.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("stop-fill", 10.0 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.stop")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stop_online_preview();
                        cx.notify();
                    })),
            )
    });

    div()
        .flex_shrink_0()
        .w_full()
        .flex()
        .flex_col()
        .child(title_row)
        .child(search_bar)
        .child(filter_bar)
        .when_some(preview_banner, |el, b| el.child(b))
        .into_any_element()
}
