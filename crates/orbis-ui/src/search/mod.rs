mod action_btn;
pub(crate) mod cache;
mod header;
pub(crate) mod ime;
pub(crate) mod input_box;
mod offline_row;
mod offline_section;
mod online_section;
mod ops;
#[cfg(test)]
mod oracle_tests;
mod release_drawer;
mod row;
pub mod state;
#[cfg(test)]
mod state_tests;
pub(crate) mod text_edit;
mod transfers;

pub(crate) use offline_section::local_query;
pub(crate) use ops::SEARCH_DEBOUNCE_MS;
pub use state::{PreviewStatus, SearchScope, SearchViewState, SourceFilter};

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use header::render_search_header;
use offline_section::render_offline_section;
use online_section::render_online_section;
use orbis_catalog::default_downloads_dir;
use std::time::{SystemTime, UNIX_EPOCH};

const CURATED_QUERIES: &[(&str, &str)] = &[
    ("Bach Goldberg", "FLAC · Classical"),
    ("Live Jazz", "24-bit FLAC · Live"),
    ("Chopin Nocturne", "Public Domain · Piano"),
    ("Ambient Electronic", "CC · Studio"),
    ("Beethoven Symphony", "Lossless · Orchestra"),
    ("Acoustic Folk", "CC · Indie"),
];

pub fn render_search_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_millis() % 60_000) as f32 / 1000.0).unwrap_or(0.0);

    let committed = app.search_view.committed_query.trim();
    let online = app.search_view.filtered_online_items();
    let (offline_tracks, offline_albums) = offline_section::offline_counts(app);
    let offline_n = usize::try_from(offline_tracks).unwrap_or(usize::MAX).saturating_add(offline_albums);
    let online_n = online.len();

    if !committed.is_empty() {
        offline_section::want_section(app, cx);
    }
    let body: AnyElement = if committed.is_empty() && !app.search_view.online_loading {
        render_discovery_empty(app, p, cx)
    } else {
        let mut sections = div().w_full().pt(p.px(16.0)).pb(p.px(40.0)).flex().flex_col();
        if app.search_view.scope != SearchScope::Online {
            sections = sections.child(render_offline_section(app, p, cx));
        }
        if app.search_view.scope != SearchScope::Offline {
            sections = sections.child(render_online_section(app, &online, secs, p, cx));
        }
        sections.into_any_element()
    };

    div().id("search-page").w_full().flex().flex_col().child(render_search_header(app, offline_n, online_n, secs, p, cx)).child(body).into_any_element()
}

fn render_discovery_empty(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dl_path = default_downloads_dir().display().to_string();

    let recents = (!app.session.recent_searches.is_empty()).then(|| {
        let chips: Vec<AnyElement> = app
            .session
            .recent_searches
            .iter()
            .enumerate()
            .map(|(i, term)| {
                let run_q = term.clone();
                let rm_q = term.clone();
                div()
                    .id(SharedString::from(format!("srch-rec-{i}")))
                    .h(p.px(32.0))
                    .pl(p.px(12.0))
                    .pr(p.px(8.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.search_view.set_query_end(run_q.clone());
                        this.on_search_query_changed(true, cx);
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }))
                    .child(icon_svg("history", 12.5 * p.m.zoom, p.muted))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(term.clone()))
                    .child(
                        div()
                            .id(SharedString::from(format!("srch-rec-rm-{i}")))
                            .icon_tip(t(loc, "widgets.remove"), p)
                            .size(p.px(18.0))
                            .rounded(p.r(999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.active_bg))
                            .child(icon_svg("x", 10.5 * p.m.zoom, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_recent_search(&rm_q);
                                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .mb(p.px(24.0))
            .flex()
            .flex_col()
            .gap(p.px(10.0))
            .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "search.recent").to_uppercase()))
            .child(div().flex().flex_wrap().gap(p.px(8.0)).children(chips))
    });

    let quick_cards: Vec<AnyElement> = CURATED_QUERIES
        .iter()
        .enumerate()
        .map(|(i, (q_txt, sub))| {
            let q_run = (*q_txt).to_string();
            div()
                .id(SharedString::from(format!("srch-cur-{i}")))
                .min_w(p.px(195.0))
                .flex_1()
                .p(p.px(14.0))
                .rounded(p.r(12.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.search_view.set_query_end(q_run.clone());
                    this.on_search_query_changed(true, cx);
                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(p.px(3.0))
                        .child(div().text_size(p.text(13.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(*q_txt))
                        .child(div().text_size(p.text(11.4)).text_color(p.muted).child(*sub)),
                )
                .child(icon_svg("search", 14.5 * p.m.zoom, p.accent))
                .into_any_element()
        })
        .collect();

    let source_card = |icon: &'static str, title: &'static str, desc_key: &'static str| {
        div()
            .flex_1()
            .min_w(p.px(190.0))
            .p(p.px(14.0))
            .rounded(p.r(12.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .gap(p.px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .child(icon_svg(icon, 14.5 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(title)),
            )
            .child(div().text_size(p.text(11.6)).text_color(p.muted).child(t(loc, desc_key)))
    };

    div()
        .w_full()
        .pt(p.px(20.0))
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .when_some(recents, |el, r| el.child(r))
        .child(
            div()
                .mb(p.px(10.0))
                .text_size(p.text(11.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(t(loc, "search.quick_discover").to_uppercase()),
        )
        .child(div().mb(p.px(26.0)).flex().flex_wrap().gap(p.px(10.0)).children(quick_cards))
        .child(
            div()
                .mb(p.px(10.0))
                .text_size(p.text(11.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(t(loc, "search.licensed_sources").to_uppercase()),
        )
        .child(
            div()
                .mb(p.px(16.0))
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .child(source_card("disc-3", "Internet Archive", "search.src_ia_desc"))
                .child(source_card("music-2", "Jamendo CC", "search.src_jamendo_desc"))
                .child(source_card("globe", "Wikimedia Commons", "search.src_wiki_desc")),
        )
        .child(
            div()
                .px(p.px(14.0))
                .py(p.px(10.0))
                .rounded(p.r(10.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(icon_svg("folder", 14.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(12.0)).text_color(p.subtle).truncate().child(tf(loc, "search.downloads_dest", &[("path", &dl_path)]))),
        )
        .into_any_element()
}
