pub mod catalog;
mod ops;
pub mod player;
pub mod state;
mod widgets;

pub use player::LiveRadioPlayer;
pub use state::{RadioAddField, RadioTab, RadioViewState};

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use catalog::CURATED_RADIO_DIRECTORY;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use state::{filter_directory_stations, filter_saved_stations};
use widgets::{render_add_station_form, render_station_row};

pub fn render_live_radio_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.radio_view;

    let tab_pill = |id: &'static str, label: &'static str, tab: RadioTab, cx: &mut Context<OrbisApp>| {
        let active = st.tab == tab;
        div()
            .id(id).h(px(26.0)).px(px(11.0)).rounded(px(999.0))
            .flex().items_center().cursor_pointer().text_size(px(12.2))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if active { p.ink } else { p.muted })
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border_1().border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| { this.radio_view.tab = tab; cx.notify(); }))
    };

    let on_air_banner = app.radio_player.active_name().map(|name| {
        let meta = app.radio_player.active_meta().unwrap_or("");
        div()
            .w_full().mb(px(16.0)).px(px(16.0)).py(px(12.0)).rounded(px(12.0))
            .bg(p.active_glass).border_1().border_color(p.badge_border)
            .flex().items_center().justify_between().gap(px(12.0))
            .child(
                div().flex_1().min_w(px(0.0)).flex().items_center().gap(px(10.0))
                    .child(div().size(px(8.0)).rounded(px(999.0)).bg(p.accent).flex_shrink_0())
                    .child(div().px(px(7.0)).py(px(2.0)).rounded(px(999.0)).bg(p.badge_bg).text_size(px(10.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(t(loc, "radio.on_air")))
                    .child(div().text_size(px(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name.to_string()))
                    .child(div().text_size(px(12.0)).text_color(p.muted).truncate().child(meta.to_string())),
            )
            .child(
                div().id("radio-stop-banner").h(px(30.0)).px(px(12.0)).rounded(px(999.0))
                    .bg(p.card).border_1().border_color(p.edge).flex().items_center().gap(px(6.0))
                    .cursor_pointer().hover(|s| s.border_color(p.accent))
                    .child(icon_svg("stop-fill", 11.0, p.accent))
                    .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "radio.stop")))
                    .on_click(cx.listener(|this, _, _, cx| { this.stop_live_radio(false); cx.notify(); })),
            )
    });

    let body = match st.tab {
        RadioTab::MyStations => render_my_stations(app, p, cx),
        RadioTab::Browse => render_directory(app, p, cx),
    };

    div()
        .id("live-radio-page")
        .w_full().pb(px(40.0)).flex().flex_col()
        .child(
            div().mt(px(42.0)).pt(px(8.0)).mb(px(18.0)).flex().flex_col().gap(px(12.0))
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div().flex().flex_wrap().items_center().justify_between().gap(px(12.0))
                        .child(
                            div().flex().flex_wrap().items_center().gap(px(10.0))
                                .child(
                                    div().id("radio-add-btn").h(px(30.0)).px(px(11.0)).rounded(px(8.0))
                                        .flex().items_center().gap(px(6.0)).cursor_pointer()
                                        .text_size(px(12.8)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                                        .child(icon_svg("plus", 14.0, p.accent))
                                        .child(t(loc, "radio.add_station"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.radio_view.adding { this.radio_view.close_add_form(); } else { this.radio_view.open_add_form(); }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div().p(px(2.5)).rounded(px(999.0)).bg(p.card).border_1().border_color(p.edge)
                                        .flex().items_center().gap(px(2.0))
                                        .child(tab_pill("radio-tab-mine", t(loc, "radio.tab_mine"), RadioTab::MyStations, cx))
                                        .child(tab_pill("radio-tab-dir", t(loc, "radio.browse_cta"), RadioTab::Browse, cx)),
                                ),
                        )
                        .child(render_filter_box(app, p, cx)),
                ),
        )
        .when_some(on_air_banner, |el, b| el.child(b))
        .when(st.adding, |el| el.child(render_add_station_form(app, p, cx)))
        .child(body)
        .into_any_element()
}

fn render_my_stations(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let saved = filter_saved_stations(&app.session.radio_stations, &app.radio_view.filter);
    if app.session.radio_stations.is_empty() {
        return div()
            .w_full().py(px(64.0)).flex().justify_center()
            .child(
                div().w(px(320.0)).p(px(28.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
                    .flex().flex_col().items_center().gap(px(14.0))
                    .child(icon_svg("radio", 28.0, p.subtle))
                    .child(div().text_size(px(13.6)).text_color(p.subtle).child(t(loc, "radio.empty_title")))
                    .child(
                        div().id("radio-browse-cta").h(px(38.0)).px(px(20.0)).rounded(px(999.0))
                            .bg(p.primary_btn).text_color(p.primary_ink)
                            .flex().items_center().cursor_pointer().hover(|s| s.opacity(0.92))
                            .text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "radio.browse_cta"))
                            .on_click(cx.listener(|this, _, _, cx| { this.radio_view.tab = RadioTab::Browse; cx.notify(); })),
                    ),
            )
            .into_any_element();
    }
    if saved.is_empty() {
        return div().w_full().py(px(48.0)).flex().justify_center()
            .child(div().text_size(px(13.5)).text_color(p.muted).child(t(loc, "radio.empty_filtered")))
            .into_any_element();
    }
    let rows: Vec<AnyElement> = saved.into_iter().enumerate().map(|(i, s)| render_station_row(app, i, s, true, p, cx)).collect();
    div().w_full().flex().flex_col().gap(px(6.0)).children(rows).into_any_element()
}

fn render_directory(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let items = filter_directory_stations(CURATED_RADIO_DIRECTORY, &app.radio_view.filter);
    if items.is_empty() {
        return div().w_full().py(px(48.0)).flex().justify_center()
            .child(div().text_size(px(13.5)).text_color(p.muted).child(t(loc, "radio.empty_filtered")))
            .into_any_element();
    }
    let n = items.len().to_string();
    let rows: Vec<AnyElement> = items.into_iter().enumerate().map(|(i, c)| render_station_row(app, i, &c.to_station(), false, p, cx)).collect();
    div()
        .w_full().flex().flex_col().gap(px(10.0))
        .child(div().text_size(px(12.2)).text_color(p.muted).child(tf(loc, "radio.directory_hint", &[("n", &n)])))
        .child(div().w_full().flex().flex_col().gap(px(6.0)).children(rows))
        .into_any_element()
}

fn render_filter_box(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.radio_view;
    if st.filter_active || !st.filter.is_empty() {
        div()
            .id("radio-filter-box").w(px(200.0)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if st.filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if st.filter_active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden()
                    .child(div().text_size(px(12.2)).text_color(if st.filter.is_empty() { p.muted } else { p.ink }).truncate().child(if st.filter.is_empty() { t(loc, "tracks.filter_placeholder").to_string() } else { st.filter.clone() }))
                    .when(st.filter_active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div().id("radio-filter-clear").size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer()
                    .child(icon_svg("x", 11.5, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| { cx.stop_propagation(); this.radio_view.clear_filter(); cx.notify(); })),
            )
            .on_click(cx.listener(|this, _, _, cx| { this.radio_view.active_field = None; this.radio_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    } else {
        div()
            .id("radio-filter-btn").h(px(30.0)).px(px(10.0)).rounded(px(8.0))
            .flex().items_center().gap(px(6.0)).cursor_pointer()
            .text_size(px(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| { this.radio_view.active_field = None; this.radio_view.filter_active = true; cx.notify(); }))
            .into_any_element()
    }
}
