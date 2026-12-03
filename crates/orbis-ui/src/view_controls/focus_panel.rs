use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    div, ease_out_quint, prelude::FluentBuilder,
};
use std::time::Duration;

const SLIDE_MS: u64 = 220;

/// What a library page's Focus panel currently shows and holds.
pub struct FocusSpec {
    pub id_prefix: &'static str,
    pub open: bool,
    pub format: Option<String>,
    pub genre: Option<String>,
    pub min_rating: u8,
    /// Classical pages use two independent Lossless / Hi-Res toggles instead of full facets.
    pub classical: Option<(bool, bool)>,
}

/// Mutations for a Focus panel; each page supplies its own state setters.
pub struct FocusHandlers {
    pub set_format: fn(&mut OrbisApp, Option<String>),
    pub set_genre: fn(&mut OrbisApp, Option<String>),
    pub set_rating: fn(&mut OrbisApp, u8),
    pub toggle_lossless: Option<fn(&mut OrbisApp)>,
    pub toggle_hires: Option<fn(&mut OrbisApp)>,
    pub clear_all: fn(&mut OrbisApp),
}

impl OrbisApp {
    /// Toggles a Focus panel with slide-down on open and slide-up before unmount on close.
    pub fn toggle_focus(&mut self, id_prefix: &'static str, is_open: bool, set_open: fn(&mut OrbisApp, bool), cx: &mut Context<'_, Self>) {
        self.focus_anim_seq = self.focus_anim_seq.wrapping_add(1);
        if !is_open {
            set_open(self, true);
            self.focus_closing = None;
            return;
        }
        set_open(self, false);
        self.focus_closing = Some(id_prefix);
        let seq = self.focus_anim_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(SLIDE_MS)).await;
            this.update(cx, |a, cx| {
                if a.focus_closing == Some(id_prefix) && a.focus_anim_seq == seq {
                    a.focus_closing = None;
                    a.invalidate(Dirty::Pages, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

/// Shared Focus filter panel with slide-up/slide-down animation for all library list views.
pub fn render_focus_panel(app: &OrbisApp, spec: FocusSpec, h: FocusHandlers, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let closing = !spec.open && app.focus_closing == Some(spec.id_prefix);
    if !spec.open && !closing {
        return None;
    }

    let loc = app.session.locale;
    let id_prefix = spec.id_prefix;
    let has_active = spec.format.is_some() || spec.genre.is_some() || spec.min_rating > 0 || spec.classical.is_some_and(|(ll, hr)| ll || hr);

    let bookmarked = app.is_bookmarked(&app.current_location().route());
    let tools = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .when(has_active, |el| {
            let clear = h.clear_all;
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
                        clear(this);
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

    let fmt_chips = build_format_chips(&spec, &h, app, p, cx);
    let mut card =
        div().mb(p.px(16.0)).p(p.px(14.0)).rounded(p.r(12.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().flex_col().gap(p.px(10.0)).child(
            div().flex().items_start().justify_between().gap(p.px(8.0)).child(facet_row(t(loc, "tracks.col_format"), fmt_chips, p).flex_1()).child(tools),
        );

    if spec.classical.is_none() {
        let (_, sorted_genres) = app.pages.facets().map(|f| (f.formats.as_slice(), f.genres.as_slice())).unwrap_or_default();
        let active_gen = spec.genre.as_deref();
        let set_genre = h.set_genre;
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

        let min = spec.min_rating;
        let set_rating = h.set_rating;
        let rating_chips: Vec<AnyElement> = (0..=5u8)
            .map(|r| {
                let label = if r == 0 { t(loc, "tracks.rating_any").to_string() } else { format!("★{r}+") };
                facet_chip(format!("{id_prefix}-fc-r-{r}"), label, min == r, p, move |a| set_rating(a, r), cx)
            })
            .collect();

        card = card.child(facet_row(t(loc, "tracks.col_genre"), gen_chips, p)).child(facet_row(t(loc, "tracks.col_rating"), rating_chips, p));
    }

    let anim_id = SharedString::from(format!("focus-slide-{id_prefix}-{}", app.focus_anim_seq));
    let opening = spec.open;
    let el = div()
        .overflow_hidden()
        .child(card)
        .with_animation(anim_id, Animation::new(Duration::from_millis(SLIDE_MS)).with_easing(ease_out_quint()), move |el, t| {
            if opening { el.opacity(t).mt(p.px(-16.0 * (1.0 - t))) } else { el.opacity(1.0 - t).mt(p.px(-16.0 * t)).mb(p.px(-110.0 * t)) }
        })
        .into_any_element();
    Some(el)
}

fn build_format_chips(spec: &FocusSpec, h: &FocusHandlers, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let id_prefix = spec.id_prefix;
    if let Some((ll, hr)) = spec.classical {
        let mut out = Vec::with_capacity(2);
        if let Some(toggle_ll) = h.toggle_lossless {
            out.push(facet_chip(format!("{id_prefix}-fc-ll"), t(loc, "tracks.focus_lossless").to_string(), ll, p, toggle_ll, cx));
        }
        if let Some(toggle_hr) = h.toggle_hires {
            out.push(facet_chip(format!("{id_prefix}-fc-hr"), t(loc, "tracks.focus_hires").to_string(), hr, p, toggle_hr, cx));
        }
        return out;
    }

    let active_fmt = spec.format.as_deref();
    let set_format = h.set_format;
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
