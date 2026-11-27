use crate::genre_catalog::resolve_track_genre;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use std::collections::BTreeMap;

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
        .mb(px(16.0)).p(px(14.0)).rounded(px(12.0))
        .bg(p.card).border_1().border_color(p.edge)
        .flex().flex_col().gap(px(10.0))
        .child(
            div().flex().items_center().gap(px(8.0)).flex_wrap()
                .child(div().w(px(64.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_format")))
                .children(fmt_chips),
        )
        .child(
            div().flex().items_center().gap(px(8.0)).flex_wrap()
                .child(div().w(px(64.0)).text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_genre")))
                .children(gen_chips),
        )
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
        .px(px(10.0)).py(px(4.5)).rounded(px(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border_1().border_color(if active { p.accent } else { p.edge })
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
