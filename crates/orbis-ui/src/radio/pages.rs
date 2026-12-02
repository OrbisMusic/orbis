use super::catalog::CURATED_RADIO_DIRECTORY;
use super::state::{filter_directory_stations, filter_saved_stations};
use super::widgets::{render_empty_hero, render_station_row};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

pub(super) fn render_my_stations(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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

pub(super) fn render_directory(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
