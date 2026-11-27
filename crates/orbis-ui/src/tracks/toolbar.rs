use super::state::TracksPopover;
use crate::assets::icon_svg;
use crate::genre_catalog::resolve_track_genre;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use std::collections::BTreeMap;

pub fn render_tracks_header(
    app: &OrbisApp,
    visible_count: usize,
    total_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let vis_s = visible_count.to_string();
    let tot_s = total_count.to_string();
    let count_label = if visible_count == total_count {
        tf(loc, "modal.tracks_count", &[("n", &tot_s)])
    } else {
        tf(loc, "tracks.filtered_count", &[("shown", &vis_s), ("total", &tot_s)])
    };
    let menu_open = app.tracks_view.popover == Some(TracksPopover::PlayMenu);
    let can_play = visible_count > 0;

    let split_play = div()
        .h(px(38.0))
        .rounded(px(999.0))
        .overflow_hidden()
        .bg(p.primary_btn)
        .opacity(if can_play { 1.0 } else { 0.45 })
        .flex()
        .items_center()
        .child(
            div()
                .id("tracks-play-now")
                .h_full()
                .pl(px(18.0))
                .pr(px(14.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg("play-fill", 13.0, p.primary_ink))
                .child(
                    div()
                        .text_size(px(13.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.primary_ink)
                        .child(t(loc, "hero.play")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tracks_view.close_popovers();
                    this.play_tracks_view(false);
                    cx.notify();
                })),
        )
        .child(div().w(px(1.0)).h(px(20.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id("tracks-play-menu-btn")
                .w(px(34.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(menu_open, |el| el.bg(Rgba { a: 0.14, ..p.primary_ink }))
                .hover(|s| s.bg(Rgba { a: 0.12, ..p.primary_ink }))
                .child(icon_svg("chevron-down", 14.0, p.primary_ink))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.tracks_view.toggle_popover(TracksPopover::PlayMenu);
                    cx.notify();
                })),
        );

    div()
        .mt(px(42.0))
        .pt(px(8.0))
        .mb(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(px(32.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "tracks.title")),
                        )
                        .child(
                            div()
                                .text_size(px(32.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(div().text_size(px(13.5)).text_color(p.muted).child(count_label)),
        )
        .child(split_play)
        .into_any_element()
}

pub fn render_tracks_toolbar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.tracks_view;
    let focus_active = st.focus_open || st.focus_format.is_some() || st.focus_genre.is_some();

    let mut active_pills: Vec<AnyElement> = Vec::new();
    if let Some(fmt) = st.focus_format.as_deref() {
        let lbl = match fmt {
            "lossless" => t(loc, "tracks.focus_lossless").to_string(),
            "hires" => t(loc, "tracks.focus_hires").to_string(),
            other => other.to_uppercase(),
        };
        active_pills.push(filter_pill("pill-fmt", lbl, p, |a| a.tracks_view.focus_format = None, cx));
    }
    if let Some(gen) = st.focus_genre.as_deref() {
        active_pills.push(filter_pill("pill-genre", gen.to_string(), p, |a| a.tracks_view.focus_genre = None, cx));
    }
    if !st.title_query.trim().is_empty() {
        let lbl = format!("{}: {}", t(loc, "tracks.col_track"), st.title_query.trim());
        active_pills.push(filter_pill("pill-title", lbl, p, |a| a.tracks_view.title_query.clear(), cx));
    }
    if !st.artist_query.trim().is_empty() {
        let lbl = format!("{}: {}", t(loc, "tracks.col_artist"), st.artist_query.trim());
        active_pills.push(filter_pill("pill-artist", lbl, p, |a| a.tracks_view.artist_query.clear(), cx));
    }
    if !st.album_query.trim().is_empty() {
        let lbl = format!("{}: {}", t(loc, "tracks.col_album"), st.album_query.trim());
        active_pills.push(filter_pill("pill-album", lbl, p, |a| a.tracks_view.album_query.clear(), cx));
    }

    div()
        .mb(px(14.0))
        .min_h(px(34.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .id("tracks-focus-toggle")
                .h(px(32.0))
                .px(px(11.0))
                .rounded(px(999.0))
                .flex()
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .bg(if st.focus_open { p.active_glass } else { rgba(0x00000000) })
                .border_1()
                .border_color(if focus_active { p.badge_border } else { rgba(0x00000000) })
                .text_color(if focus_active { p.accent } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .child(icon_svg(
                    if st.focus_open { "chevron-down" } else { "chevron-right" },
                    14.0,
                    if focus_active { p.accent } else { p.muted },
                ))
                .child(div().text_size(px(13.2)).font_weight(FontWeight::MEDIUM).child(t(loc, "tracks.focus")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tracks_view.focus_open = !this.tracks_view.focus_open;
                    this.tracks_view.close_popovers();
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("tracks-fav-filter")
                .size(px(32.0))
                .rounded(px(999.0))
                .bg(if st.favorites_only { p.active_glass } else { rgba(0x00000000) })
                .border_1()
                .border_color(if st.favorites_only { p.accent } else { p.edge })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg(
                    if st.favorites_only { "heart-fill" } else { "heart" },
                    15.0,
                    if st.favorites_only { p.accent } else { p.subtle },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tracks_view.favorites_only = !this.tracks_view.favorites_only;
                    this.tracks_view.close_popovers();
                    cx.notify();
                })),
        )
        .children(active_pills)
        .when(st.has_active_filters(), |el| {
            el.child(
                div()
                    .id("tracks-clear-filters")
                    .h(px(26.0))
                    .px(px(10.0))
                    .rounded(px(999.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(11.8))
                    .text_color(p.muted)
                    .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                    .child(t(loc, "tracks.clear_filters"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tracks_view.clear_filters();
                        cx.notify();
                    })),
            )
        })
        .into_any_element()
}

pub fn render_focus_panel(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active_fmt = app.tracks_view.focus_format.as_deref();
    let active_gen = app.tracks_view.focus_genre.as_deref();

    let mut format_counts = BTreeMap::<String, usize>::new();
    let mut genre_counts = BTreeMap::<String, usize>::new();
    for tr in &app.tracks {
        *format_counts.entry(tr.format.to_uppercase()).or_insert(0) += 1;
        *genre_counts.entry(resolve_track_genre(tr)).or_insert(0) += 1;
    }

    let mut fmt_chips = Vec::new();
    for (key, label) in [
        ("lossless", t(loc, "tracks.focus_lossless").to_string()),
        ("hires", t(loc, "tracks.focus_hires").to_string()),
    ] {
        let on = active_fmt == Some(key);
        let k = key.to_string();
        fmt_chips.push(facet_chip(format!("fc-fmt-{key}"), label, on, p, move |a| {
            a.tracks_view.focus_format = if on { None } else { Some(k.clone()) };
        }, cx));
    }
    for (fmt, cnt) in format_counts {
        let on = active_fmt.is_some_and(|v| v.eq_ignore_ascii_case(&fmt));
        let f_val = fmt.clone();
        fmt_chips.push(facet_chip(format!("fc-f-{fmt}"), format!("{fmt} ({cnt})"), on, p, move |a| {
            a.tracks_view.focus_format = if on { None } else { Some(f_val.clone()) };
        }, cx));
    }

    let mut sorted_genres: Vec<(String, usize)> = genre_counts.into_iter().collect();
    sorted_genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let gen_chips: Vec<AnyElement> = sorted_genres
        .into_iter()
        .take(10)
        .map(|(g, cnt)| {
            let on = active_gen.is_some_and(|v| v.eq_ignore_ascii_case(&g));
            let g_val = g.clone();
            facet_chip(format!("fc-g-{g}"), format!("{g} ({cnt})"), on, p, move |a| {
                a.tracks_view.focus_genre = if on { None } else { Some(g_val.clone()) };
            }, cx)
        })
        .collect();

    div()
        .mb(px(16.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(p.card)
        .border_1()
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(div().w(px(64.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_format")))
                .children(fmt_chips),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(div().w(px(64.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_genre")))
                .children(gen_chips),
        )
        .into_any_element()
}

fn filter_pill(
    id: &'static str,
    label: String,
    p: Palette,
    on_clear: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(999.0))
        .bg(p.badge_bg)
        .border_1()
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(div().text_size(px(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(label))
        .child(icon_svg("x", 11.5, p.accent))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_clear(this);
            cx.notify();
        }))
        .into_any_element()
}

fn facet_chip(
    id: String,
    label: String,
    active: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(px(10.0))
        .py(px(4.5))
        .rounded(px(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border_1()
        .border_color(if active { p.accent } else { p.edge })
        .text_size(px(11.8))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.accent } else { p.subtle })
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).text_color(p.ink))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}
