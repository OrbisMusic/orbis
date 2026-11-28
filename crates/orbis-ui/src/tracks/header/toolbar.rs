use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub fn render_tracks_toolbar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.tracks_view;
    let focus_active = st.focus_open || st.focus_format.is_some() || st.focus_genre.is_some();

    let mut pills: Vec<AnyElement> = Vec::new();
    if let Some(fmt) = st.focus_format.as_deref() {
        let lbl = match fmt {
            "lossless" => t(loc, "tracks.focus_lossless").to_string(),
            "hires" => t(loc, "tracks.focus_hires").to_string(),
            other => other.to_uppercase(),
        };
        pills.push(filter_pill(
            "pill-fmt",
            lbl,
            p,
            |a| a.tracks_view.focus_format = None,
            cx,
        ));
    }
    if let Some(genre) = st.focus_genre.as_deref() {
        pills.push(filter_pill(
            "pill-genre",
            genre.to_string(),
            p,
            |a| a.tracks_view.focus_genre = None,
            cx,
        ));
    }
    if !st.title_query.trim().is_empty() {
        pills.push(filter_pill(
            "pill-title",
            format!("{}: {}", t(loc, "tracks.col_track"), st.title_query.trim()),
            p,
            |a| a.tracks_view.title_query.clear(),
            cx,
        ));
    }
    if !st.artist_query.trim().is_empty() {
        pills.push(filter_pill(
            "pill-artist",
            format!(
                "{}: {}",
                t(loc, "tracks.col_artist"),
                st.artist_query.trim()
            ),
            p,
            |a| a.tracks_view.artist_query.clear(),
            cx,
        ));
    }
    if !st.album_query.trim().is_empty() {
        pills.push(filter_pill(
            "pill-album",
            format!("{}: {}", t(loc, "tracks.col_album"), st.album_query.trim()),
            p,
            |a| a.tracks_view.album_query.clear(),
            cx,
        ));
    }

    let z = p.m.zoom;
    div()
        .mb(p.px(14.0))
        .min_h(p.px(34.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .id("tracks-focus-toggle")
                .h(p.px(32.0))
                .px(p.px(11.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .bg(if st.focus_open {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .border(p.bw())
                .border_color(if focus_active {
                    p.badge_border
                } else {
                    rgba(0x00000000)
                })
                .text_color(if focus_active { p.accent } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .child(icon_svg(
                    if st.focus_open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.0 * z,
                    if focus_active { p.accent } else { p.muted },
                ))
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .font_weight(FontWeight::MEDIUM)
                        .child(t(loc, "tracks.focus")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tracks_view.focus_open = !this.tracks_view.focus_open;
                    this.tracks_view.close_popovers();
                    this.tracks_view.active_search = None;
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("tracks-fav-filter")
                .size(p.px(32.0))
                .rounded(p.r(999.0))
                .bg(if st.favorites_only {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .border(p.bw())
                .border_color(if st.favorites_only { p.accent } else { p.edge })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg(
                    if st.favorites_only {
                        "heart-fill"
                    } else {
                        "heart"
                    },
                    15.0 * z,
                    if st.favorites_only {
                        p.accent
                    } else {
                        p.subtle
                    },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tracks_view.favorites_only = !this.tracks_view.favorites_only;
                    this.tracks_view.close_popovers();
                    cx.notify();
                })),
        )
        .children(pills)
        .when(st.has_active_filters(), |el| {
            el.child(
                div()
                    .id("tracks-clear-filters")
                    .h(p.px(26.0))
                    .px(p.px(10.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(p.text(11.8))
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

fn filter_pill(
    id: &'static str,
    label: String,
    p: Palette,
    on_clear: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(
            div()
                .text_size(p.text(11.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(label),
        )
        .child(icon_svg("x", 11.5 * p.m.zoom, p.accent))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_clear(this);
            cx.notify();
        }))
        .into_any_element()
}
