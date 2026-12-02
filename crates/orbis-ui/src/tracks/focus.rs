use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};

pub fn render_focus_panel(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active_fmt = app.tracks_view.focus_format.as_deref();
    let active_gen = app.tracks_view.focus_genre.as_deref();
    // Counted in SQL over the whole library; the chips appear once the first count lands.
    let (format_counts, sorted_genres) = app.pages.facets().map(|f| (f.formats.as_slice(), f.genres.as_slice())).unwrap_or_default();

    let mut fmt_chips = Vec::new();
    for (key, label) in [("lossless", t(loc, "tracks.focus_lossless").to_string()), ("hires", t(loc, "tracks.focus_hires").to_string())] {
        let on = active_fmt == Some(key);
        let k = key.to_string();
        fmt_chips.push(facet_chip(
            format!("fc-fmt-{key}"),
            label,
            on,
            p,
            move |a| {
                a.tracks_view.focus_format = if on { None } else { Some(k.clone()) };
            },
            cx,
        ));
    }
    for (fmt, cnt) in format_counts {
        let on = active_fmt.is_some_and(|v| v.eq_ignore_ascii_case(fmt));
        let f_val = fmt.clone();
        fmt_chips.push(facet_chip(
            format!("fc-f-{fmt}"),
            format!("{fmt} ({cnt})"),
            on,
            p,
            move |a| {
                a.tracks_view.focus_format = if on { None } else { Some(f_val.clone()) };
            },
            cx,
        ));
    }

    let gen_chips: Vec<AnyElement> = sorted_genres
        .iter()
        .map(|(g, cnt)| {
            let on = active_gen.is_some_and(|v| v.eq_ignore_ascii_case(g));
            let g_val = g.clone();
            facet_chip(
                format!("fc-g-{g}"),
                format!("{g} ({cnt})"),
                on,
                p,
                move |a| {
                    a.tracks_view.focus_genre = if on { None } else { Some(g_val.clone()) };
                },
                cx,
            )
        })
        .collect();

    let min = app.tracks_view.min_rating;
    let rating_chips: Vec<AnyElement> = (0..=5u8)
        .map(|r| {
            let label = if r == 0 { t(loc, "tracks.rating_any").to_string() } else { format!("★{r}+") };
            facet_chip(format!("fc-r-{r}"), label, min == r, p, move |a| a.tracks_view.min_rating = r, cx)
        })
        .collect();

    div()
        .mb(p.px(16.0))
        .p(p.px(14.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .flex_wrap()
                .child(div().w(p.px(64.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_format")))
                .children(fmt_chips),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .flex_wrap()
                .child(div().w(p.px(64.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_genre")))
                .children(gen_chips),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .flex_wrap()
                .child(div().w(p.px(64.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tracks.col_rating")))
                .children(rating_chips),
        )
        .into_any_element()
}

fn facet_chip(id: String, label: String, active: bool, p: Palette, on_press: impl Fn(&mut OrbisApp) + 'static, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(p.px(10.0))
        .py(p.px(4.5))
        .rounded(p.r(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .text_size(p.text(11.8))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.accent } else { p.subtle })
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).text_color(p.ink))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            this.invalidate(crate::region_views::Dirty::Pages, cx);
        }))
        .into_any_element()
}
