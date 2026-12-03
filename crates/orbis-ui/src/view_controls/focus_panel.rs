use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};

/// What a library page's Focus panel currently shows and how it mutates state.
pub enum FocusKind {
    Full {
        format: Option<String>,
        genre: Option<String>,
        min_rating: u8,
        set_format: fn(&mut OrbisApp, Option<String>),
        set_genre: fn(&mut OrbisApp, Option<String>),
        set_rating: fn(&mut OrbisApp, u8),
        clear: fn(&mut OrbisApp),
    },
    Classical {
        lossless: bool,
        hires: bool,
        toggle_lossless: fn(&mut OrbisApp),
        toggle_hires: fn(&mut OrbisApp),
        clear: fn(&mut OrbisApp),
    },
}

/// Shared Focus filter panel for all library list views.
pub fn render_focus_panel(
    app: &OrbisApp,
    id_prefix: &'static str,
    open: bool,
    kind: FocusKind,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> Option<AnyElement> {
    if !open {
        return None;
    }

    let loc = app.session.locale;
    let (has_active, clear_all) = match &kind {
        FocusKind::Full { format, genre, min_rating, clear, .. } => (format.is_some() || genre.is_some() || *min_rating > 0, *clear),
        FocusKind::Classical { lossless, hires, clear, .. } => (*lossless || *hires, *clear),
    };

    let bookmarked = app.is_bookmarked(&app.current_location().route());
    let tools = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .when(has_active, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-fc-clear")))
                    .size(p.px(24.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        clear_all(this);
                        this.invalidate(Dirty::Pages, cx);
                    })),
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-fc-bm")))
                .icon_tip(t(loc, "menu.bar.bookmark_page"), p)
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(if bookmarked { p.accent } else { p.edge })
                .when(bookmarked, |el| el.bg(p.active_bg))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(if bookmarked { "bookmark-fill" } else { "bookmark" }, 12.0 * p.m.zoom, if bookmarked { p.accent } else { p.muted }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_bookmark_current();
                    this.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Pages, Dirty::Toast], cx);
                })),
        );

    let fmt_chips = build_format_chips(id_prefix, &kind, app, p, cx);
    let mut card = div()
        .w_full()
        .flex_shrink_0()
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
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_start()
                .justify_between()
                .gap(p.px(8.0))
                .child(facet_row(t(loc, "tracks.col_format"), fmt_chips, p).flex_1())
                .child(tools),
        );

    if let FocusKind::Full { genre, min_rating, set_genre, set_rating, .. } = kind {
        let (_, sorted_genres) = app.pages.facets().map(|f| (f.formats.as_slice(), f.genres.as_slice())).unwrap_or_default();
        let active_gen = genre.as_deref();
        let gen_chips: Vec<AnyElement> = sorted_genres
            .iter()
            .map(|(g, cnt)| {
                let on = active_gen.is_some_and(|v| v.eq_ignore_ascii_case(g));
                let g_val = g.clone();
                facet_chip(
                    format!("{id_prefix}-fc-g-{g}"),
                    format!("{g} ({cnt})"),
                    on,
                    p,
                    move |a| set_genre(a, if on { None } else { Some(g_val.clone()) }),
                    cx,
                )
            })
            .collect();

        let rating_chips: Vec<AnyElement> = (0..=5u8)
            .map(|r| {
                let label = if r == 0 { t(loc, "tracks.rating_any").to_string() } else { format!("★{r}+") };
                facet_chip(format!("{id_prefix}-fc-r-{r}"), label, min_rating == r, p, move |a| set_rating(a, r), cx)
            })
            .collect();

        card = card.child(facet_row(t(loc, "tracks.col_genre"), gen_chips, p)).child(facet_row(t(loc, "tracks.col_rating"), rating_chips, p));
    }

    Some(card.into_any_element())
}

fn build_format_chips(id_prefix: &'static str, kind: &FocusKind, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let FocusKind::Full { format, set_format, .. } = kind else {
        let FocusKind::Classical { lossless, hires, toggle_lossless, toggle_hires, .. } = *kind else { unreachable!() };
        return vec![
            facet_chip(format!("{id_prefix}-fc-ll"), t(loc, "tracks.focus_lossless").to_string(), lossless, p, toggle_lossless, cx),
            facet_chip(format!("{id_prefix}-fc-hr"), t(loc, "tracks.focus_hires").to_string(), hires, p, toggle_hires, cx),
        ];
    };

    let active_fmt = format.as_deref();
    let set_format = *set_format;
    let (format_counts, _) = app.pages.facets().map(|f| (f.formats.as_slice(), f.genres.as_slice())).unwrap_or_default();
    let mut chips = Vec::new();
    for (key, label) in [("lossless", t(loc, "tracks.focus_lossless").to_string()), ("hires", t(loc, "tracks.focus_hires").to_string())] {
        let on = active_fmt == Some(key);
        let k = key.to_string();
        chips.push(facet_chip(format!("{id_prefix}-fc-fmt-{key}"), label, on, p, move |a| set_format(a, if on { None } else { Some(k.clone()) }), cx));
    }
    for (fmt, cnt) in format_counts {
        let on = active_fmt.is_some_and(|v| v.eq_ignore_ascii_case(fmt));
        let f_val = fmt.clone();
        chips.push(facet_chip(
            format!("{id_prefix}-fc-f-{fmt}"),
            format!("{fmt} ({cnt})"),
            on,
            p,
            move |a| set_format(a, if on { None } else { Some(f_val.clone()) }),
            cx,
        ));
    }
    chips
}

fn facet_row(label: &'static str, chips: Vec<AnyElement>, p: Palette) -> gpui::Div {
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .flex_wrap()
        .child(div().w(p.px(64.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(label))
        .children(chips)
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
            this.invalidate(Dirty::Pages, cx);
        }))
        .into_any_element()
}
