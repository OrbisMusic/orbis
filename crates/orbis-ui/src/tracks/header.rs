use super::popover::render_play_menu_popover;
use super::state::TracksPopover;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Rgba, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub fn render_tracks_header(
    app: &OrbisApp,
    visible_count: usize,
    total_count: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let (vis_s, tot_s) = (visible_count.to_string(), total_count.to_string());
    let count_label = if visible_count == total_count {
        tf(loc, "modal.tracks_count", &[("n", &tot_s)])
    } else {
        tf(loc, "tracks.filtered_count", &[("shown", &vis_s), ("total", &tot_s)])
    };
    let menu_open = app.tracks_view.popover == Some(TracksPopover::PlayMenu);

    let split_play = div()
        .relative()
        .child(
            div()
                .h(p.px(38.0)).rounded(p.r(999.0)).overflow_hidden().bg(p.primary_btn)
                .opacity(if visible_count > 0 { 1.0 } else { 0.45 })
                .flex().items_center()
                .child(
                    div()
                        .id("tracks-play-now")
                        .h_full().pl(p.px(18.0)).pr(p.px(14.0)).flex().items_center().gap(p.px(8.0)).cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink))
                        .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(t(loc, "hero.play")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.tracks_view.close_popovers();
                            this.tracks_view.active_search = None;
                            this.play_tracks_view(false);
                            cx.notify();
                        })),
                )
                .child(div().w(p.px(1.0)).h(p.px(20.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
                .child(
                    div()
                        .id("tracks-play-menu-btn")
                        .w(p.px(34.0)).h_full().flex().items_center().justify_center().cursor_pointer()
                        .when(menu_open, |el| el.bg(Rgba { a: 0.14, ..p.primary_ink }))
                        .hover(|s| s.bg(Rgba { a: 0.12, ..p.primary_ink }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg("chevron-down", 14.0 * p.m.zoom, p.primary_ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.tracks_view.active_search = None;
                            this.tracks_view.toggle_popover(TracksPopover::PlayMenu);
                            cx.notify();
                        })),
                ),
        )
        .when(menu_open, |el| el.child(render_play_menu_popover(app, p, cx)));

    div()
        .mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(12.0))
        .flex().flex_wrap().items_center().justify_between().gap(p.px(12.0))
        .child(
            div().flex().items_end()
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "tracks.title")))
                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_label)),
        )
        .child(
            div().flex().items_center().gap(p.px(10.0))
                .child(focus_toggle(app, p, cx))
                .child(fav_filter(app, p, cx))
                .child(split_play),
        )
        .into_any_element()
}

pub fn render_tracks_toolbar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.tracks_view;
    let mut pills: Vec<AnyElement> = Vec::new();
    if let Some(fmt) = st.focus_format.as_deref() {
        let lbl = match fmt {
            "lossless" => t(loc, "tracks.focus_lossless").to_string(),
            "hires" => t(loc, "tracks.focus_hires").to_string(),
            other => other.to_uppercase(),
        };
        pills.push(filter_pill("pill-fmt", lbl, p, |a| a.tracks_view.focus_format = None, cx));
    }
    if let Some(genre) = st.focus_genre.as_deref() {
        pills.push(filter_pill("pill-genre", genre.to_string(), p, |a| a.tracks_view.focus_genre = None, cx));
    }
    if st.min_rating > 0 {
        pills.push(filter_pill("pill-rating", format!("★{}+", st.min_rating), p, |a| a.tracks_view.min_rating = 0, cx));
    }
    if !st.title_query.trim().is_empty() {
        pills.push(filter_pill("pill-title", format!("{}: {}", t(loc, "tracks.col_track"), st.title_query.trim()), p, |a| a.tracks_view.title_query.clear(), cx));
    }
    if !st.artist_query.trim().is_empty() {
        pills.push(filter_pill("pill-artist", format!("{}: {}", t(loc, "tracks.col_artist"), st.artist_query.trim()), p, |a| a.tracks_view.artist_query.clear(), cx));
    }
    if !st.album_query.trim().is_empty() {
        pills.push(filter_pill("pill-album", format!("{}: {}", t(loc, "tracks.col_album"), st.album_query.trim()), p, |a| a.tracks_view.album_query.clear(), cx));
    }

    if pills.is_empty() {
        return div().into_any_element();
    }
    div()
        .mb(p.px(14.0))
        .flex().flex_wrap().items_center().gap(p.px(10.0))
        .children(pills)
        .when(st.has_active_filters(), |el| {
            el.child(
                div()
                    .id("tracks-clear-filters")
                    .h(p.px(26.0)).px(p.px(10.0)).rounded(p.r(999.0))
                    .flex().items_center().cursor_pointer()
                    .text_size(p.text(11.8)).text_color(p.muted)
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

fn filter_pill(
    id: &'static str,
    label: String,
    p: Palette,
    on_clear: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0)).px(p.px(10.0)).rounded(p.r(999.0))
        .bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
        .flex().items_center().gap(p.px(6.0)).cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(label))
        .child(icon_svg("x", 11.5 * p.m.zoom, p.accent))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_clear(this);
            cx.notify();
        }))
        .into_any_element()
}

fn focus_toggle(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let (loc, st) = (app.session.locale, &app.tracks_view);
    let focus_active = st.focus_open || st.focus_format.is_some() || st.focus_genre.is_some() || st.min_rating > 0;
    div()
        .id("tracks-focus-toggle")
        .h(p.px(32.0)).px(p.px(11.0)).rounded(p.r(999.0))
        .flex().items_center().gap(p.px(5.0)).cursor_pointer()
        .bg(if st.focus_open { p.active_glass } else { rgba(0x00000000) })
        .border(p.bw()).border_color(if focus_active { p.badge_border } else { rgba(0x00000000) })
        .text_color(if focus_active { p.accent } else { p.subtle })
        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
        .child(icon_svg(if st.focus_open { "chevron-down" } else { "chevron-right" }, 14.0 * p.m.zoom, if focus_active { p.accent } else { p.muted }))
        .child(div().text_size(p.text(13.2)).font_weight(FontWeight::MEDIUM).child(t(loc, "tracks.focus")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.tracks_view.focus_open = !this.tracks_view.focus_open;
            this.tracks_view.close_popovers();
            this.tracks_view.active_search = None;
            cx.notify();
        }))
        .into_any_element()
}

fn fav_filter(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let st = &app.tracks_view;
    div()
        .id("tracks-fav-filter")
        .size(p.px(32.0)).rounded(p.r(999.0))
        .bg(if st.favorites_only { p.active_glass } else { rgba(0x00000000) })
        .border(p.bw()).border_color(if st.favorites_only { p.accent } else { p.edge })
        .flex().items_center().justify_center().cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg(if st.favorites_only { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if st.favorites_only { p.accent } else { p.subtle }))
        .on_click(cx.listener(|this, _, _, cx| {
            this.tracks_view.favorites_only = !this.tracks_view.favorites_only;
            this.tracks_view.close_popovers();
            cx.notify();
        }))
        .into_any_element()
}
