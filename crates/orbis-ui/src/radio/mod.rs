pub mod catalog;
mod ops;
pub mod player;
pub mod state;
mod widgets;

pub use player::LiveRadioPlayer;
pub use state::{RadioAddField, RadioTab, RadioViewState};

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use catalog::CURATED_RADIO_DIRECTORY;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use state::{filter_directory_stations, filter_saved_stations};
use widgets::{render_add_station_form, render_empty_hero, render_station_row};

pub fn render_live_radio_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.radio_view;

    let tab_pill = |id: &'static str, label: &'static str, tab: RadioTab, cx: &mut Context<OrbisApp>| {
        let active = st.tab == tab;
        div()
            .id(id)
            .h(p.px(26.0))
            .px(p.px(11.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(p.text(12.2))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if active { p.ink } else { p.muted })
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border(p.bw())
            .border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.radio_view.tab = tab;
                cx.notify();
            }))
    };

    let on_air_banner = app.radio_player.active_name().map(|name| {
        let meta = app.radio_player.active_meta().unwrap_or("");
        div()
            .w_full()
            .mb(p.px(16.0))
            .px(p.px(16.0))
            .py(p.px(12.0))
            .rounded(p.r(12.0))
            .bg(p.active_glass)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(10.0))
                    .child(div().size(p.px(8.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                    .child(
                        div()
                            .px(p.px(7.0))
                            .py(p.px(2.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .text_size(p.text(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.accent)
                            .child(t(loc, "radio.on_air")),
                    )
                    .child(div().text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name.to_string()))
                    .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(meta.to_string())),
            )
            .child(
                div()
                    .id("radio-stop-banner")
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("stop-fill", 11.0 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "radio.stop")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stop_live_radio(false);
                        cx.notify();
                    })),
            )
    });

    let body = match st.tab {
        RadioTab::MyStations => render_my_stations(app, p, cx),
        RadioTab::Browse => render_directory(app, p, cx),
    };

    div()
        .id("live-radio-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(18.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "radio.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap(p.px(8.0))
                        .child(render_filter_control(
                            app,
                            FilterControlSpec {
                                id_prefix: "radio",
                                placeholder_key: "tracks.filter_placeholder",
                                active: st.filter_active,
                                query: &st.filter,
                                on_activate: |a| {
                                    a.radio_view.active_field = None;
                                    a.radio_view.filter_active = true;
                                },
                                on_clear: |a| a.radio_view.clear_filter(),
                            },
                            p,
                            cx,
                        ))
                        .child(
                            div()
                                .h(p.px(36.0))
                                .p(p.px(3.0))
                                .rounded(p.r(999.0))
                                .bg(p.card)
                                .border(p.bw())
                                .border_color(p.edge)
                                .flex()
                                .items_center()
                                .gap(p.px(2.0))
                                .child(tab_pill("radio-tab-mine", t(loc, "radio.tab_mine"), RadioTab::MyStations, cx))
                                .child(tab_pill("radio-tab-dir", t(loc, "radio.browse_cta"), RadioTab::Browse, cx)),
                        )
                        .child(
                            div()
                                .id("radio-add-btn")
                                .h(p.px(36.0))
                                .px(p.px(16.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(6.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .text_size(p.text(12.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(icon_svg("plus", 14.0 * p.m.zoom, p.primary_ink))
                                .child(t(loc, "radio.add_station"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.radio_view.adding {
                                        this.radio_view.close_add_form();
                                    } else {
                                        this.radio_view.open_add_form();
                                    }
                                    cx.notify();
                                })),
                        ),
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
        return render_empty_hero(app, p, cx);
    }
    if saved.is_empty() {
        return div()
            .w_full()
            .py(p.px(48.0))
            .flex()
            .justify_center()
            .child(div().text_size(p.text(13.5)).text_color(p.muted).child(t(loc, "radio.empty_filtered")))
            .into_any_element();
    }
    let rows: Vec<AnyElement> = saved.into_iter().enumerate().map(|(i, s)| render_station_row(app, i, s, true, p, cx)).collect();
    div().w_full().flex().flex_col().gap(p.px(6.0)).children(rows).into_any_element()
}

fn render_directory(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let items = filter_directory_stations(CURATED_RADIO_DIRECTORY, &app.radio_view.filter);
    if items.is_empty() {
        return div()
            .w_full()
            .py(p.px(48.0))
            .flex()
            .justify_center()
            .child(div().text_size(p.text(13.5)).text_color(p.muted).child(t(loc, "radio.empty_filtered")))
            .into_any_element();
    }
    let n = items.len().to_string();
    let rows: Vec<AnyElement> = items.into_iter().enumerate().map(|(i, c)| render_station_row(app, i, &c.to_station(), false, p, cx)).collect();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(12.2)).text_color(p.muted).child(tf(loc, "radio.directory_hint", &[("n", &n)])))
        .child(div().w_full().flex().flex_col().gap(p.px(6.0)).children(rows))
        .into_any_element()
}
