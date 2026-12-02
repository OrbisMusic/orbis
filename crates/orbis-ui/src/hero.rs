use crate::assets::icon_svg;
use crate::carousel_drag::{CarouselKind, visual_dx};
use crate::cover::render_mix_backdrop;
use crate::i18n::{t, tf};
use crate::made_for_you::cards::mix_title;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::{Palette, lerp_rgba};
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, Font, FontStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TextRun, div, font, linear_color_stop, linear_gradient, prelude::FluentBuilder, relative, rgb, rgba,
};

/// Accent tints for text/buttons over a mix backdrop: it is a dark photo in every mode, so mix toward white/near-black, not theme ink.
pub(crate) fn backdrop_tints(p: Palette) -> (Rgba, Rgba) {
    (lerp_rgba(rgb(0xffffff), p.accent, 0.3), lerp_rgba(rgb(0x242032), p.accent, 0.35))
}

/// Text on the always-dark mix backdrop: near-white leaning to the accent, so it follows the theme in both modes.
pub(crate) fn backdrop_ink(p: Palette, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..lerp_rgba(rgb(0xffffff), p.accent, 0.08) }
}

/// Bundled for mix title tails (OFL, see assets/fonts/PlayfairDisplay-OFL.txt); registered at launch.
pub(crate) const MIX_ITALIC_FONT: &str = "Playfair Display";

/// Mix title as one paragraph: `first` in the UI font, then an italic Playfair Display tail. One paragraph, not a
/// wrapping flex of two texts, so a wrapped tail never overlaps the text below.
pub(crate) fn mix_title_text(first: &str, last: &str, ui_font: SharedString, ink: Rgba, tint: Rgba) -> StyledText {
    let head = format!("{first} ");
    let title = format!("{head}{last}");
    let run = |len: usize, family: SharedString, style: FontStyle, color: Rgba| TextRun {
        len,
        font: Font { family, weight: FontWeight::MEDIUM, style, ..font(MIX_ITALIC_FONT) },
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = vec![run(head.len(), ui_font, FontStyle::Normal, ink), run(last.len(), MIX_ITALIC_FONT.into(), FontStyle::Italic, tint)];
    StyledText::new(title).with_runs(runs)
}

pub fn render_hero(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    // `feature_index` is a position in the curated slide list; `mix_idx` indexes `app.mixes`.
    let picks = app.hero_mix_indices();
    let mix_count = picks.len().max(1);
    let idx = app.session.feature_index.min(mix_count - 1);
    let Some(mix_idx) = picks.get(idx).copied() else {
        return div().into_any_element();
    };
    let mix = &app.mixes[mix_idx];
    let open_key = mix.key.clone();
    let is_saved = app.session.saved_mix_keys.contains(&mix.key);
    let is_mix_live = app.session.mix_key.as_deref() == Some(mix.key.as_str()) && app.is_playing();
    let loc = app.session.locale;
    let (accent_tint, accent_dim) = backdrop_tints(p);
    let count_str = mix.ids.len().to_string();
    let total_secs: f64 = mix.ids.iter().filter_map(|id| app.track_by_id(id)).map(|t| t.duration).sum();
    let dur_str = crate::favorites::format_total_duration(total_secs);
    let mix_seed = format!("mix-{}", mix_title(mix));
    let play_key = mix.key.clone();

    let mut dots = Vec::with_capacity(mix_count);
    for i in 0..mix_count {
        let on = i == idx;
        dots.push(
            div()
                .id(SharedString::from(format!("hero-dot-{i}")))
                .h(p.px(22.0))
                .px(p.px(4.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(div().h(p.px(5.5)).w(p.px(if on { 20.0 } else { 5.5 })).rounded(p.r(99.0)).bg(if on { p.accent } else { rgba(0xdcd6e677) }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.feature_index = i;
                    this.persist();
                    cx.notify();
                }))
                .into_any_element(),
        );
    }

    let cw = app.layout.content_w;
    let compact = cw < 680.0;
    let hero_h = if compact { 256.0 } else { 292.0 };
    let pad_x = if compact { 22.0 } else { 36.0 };
    let title_sz = if cw >= 820.0 {
        54.0
    } else if cw >= 620.0 {
        40.0
    } else {
        30.0
    };

    let raw_dx = app.carousel_dx(CarouselKind::Hero);
    let drag_dx = visual_dx(raw_dx, idx == 0, idx + 1 >= mix_count);
    // While dragging, the neighbour mix's backdrop slides in beside the current one.
    let neighbour = match raw_dx {
        d if d < 0.0 => picks.get(idx + 1).map(|&i| (&app.mixes[i], 1.0)),
        d if d > 0.0 => idx.checked_sub(1).and_then(|i| picks.get(i)).map(|&i| (&app.mixes[i], -1.0)),
        _ => None,
    };
    let slide = div().absolute().top_0().bottom_0().w_full().left(p.px(drag_dx)).child(render_mix_backdrop(mix, &mix_seed, p.r(16.0))).when_some(
        neighbour,
        |el, (m, side)| {
            el.child(div().absolute().top_0().bottom_0().w_full().left(relative(side)).child(render_mix_backdrop(
                m,
                &format!("mix-{}", mix_title(m)),
                p.r(16.0),
            )))
        },
    );

    div()
        .relative()
        .w_full()
        .min_w(p.px(0.0))
        .min_h(p.px(hero_h))
        .rounded(p.r(16.0))
        .overflow_hidden()
        .bg(rgb(0x242032))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, _| {
                this.begin_carousel_drag(CarouselKind::Hero, ev.position.x);
            }),
        )
        // A real drag swallows the release so buttons/dots under the pointer don't fire.
        .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
            if this.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Hero && d.moved()) {
                this.finish_carousel_drag();
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(slide)
        .child(div().absolute().inset_0().rounded(p.r(16.0)).bg(linear_gradient(
            90.0,
            linear_color_stop(rgba(0x0b0a14c8), 0.0),
            linear_color_stop(rgba(0x0b0a1418), 0.78),
        )))
        .child(div().absolute().inset_0().rounded(p.r(16.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
            div()
                .relative()
                .left(p.px(drag_dx))
                .w_full()
                .min_h(p.px(hero_h))
                .px(p.px(pad_x))
                .pt(p.px(24.0))
                .pb(p.px(if compact { 44.0 } else { 26.0 }))
                .flex()
                .flex_col()
                .justify_center()
                .max_w(p.px(620.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent_tint)
                        .child(icon_svg("audio-lines", 14.0 * p.m.zoom, p.accent))
                        .child(t(loc, "hero.badge")),
                )
                .child(
                    div()
                        .id("hero-title")
                        .mt(p.px(8.0))
                        .text_size(p.text(title_sz))
                        .line_height(p.px(title_sz * 1.12))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(backdrop_ink(p, 1.0))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .child(mix_title_text(&mix.first, &mix.last, app.engine_ui.theme_metrics.ui_font.clone(), backdrop_ink(p, 1.0), accent_tint))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_mix(open_key.clone());
                            cx.notify();
                        })),
                )
                .child(
                    div().mt(p.px(6.0)).text_size(p.text(if compact { 13.4 } else { 14.5 })).text_color(backdrop_ink(p, 0.88)).child(mix.description.clone()),
                )
                .child(
                    div()
                        .mt(p.px(8.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(12.0))
                        .text_color(backdrop_ink(p, 0.7))
                        .when(!mix.genre.is_empty(), |el| el.child(mix.genre.clone()).child("•"))
                        .child(tf(loc, "hero.tracks_dur", &[("n", &count_str), ("dur", &dur_str)])),
                )
                .child(
                    div()
                        .mt(p.px(if compact { 14.0 } else { 20.0 }))
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .id("hero-play-btn")
                                .h(p.px(41.0))
                                .px(p.px(20.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .child(play_pause_icon(SharedString::from(format!("hero-play-morph-{idx}")), is_mix_live, 16.5, p.primary_ink))
                                .child(
                                    div()
                                        .text_size(p.text(13.6))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(t(loc, if is_mix_live { "hero.pause" } else { "hero.play" })),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.play_mix(&play_key);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("hero-save-btn")
                                .icon_tip(t(loc, if is_saved { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                                .size(p.px(41.0))
                                .rounded(p.r(999.0))
                                .bg(if is_saved { accent_dim } else { rgba(0x28233199) })
                                .border(p.bw())
                                .border_color(rgba(0xffffff55))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(accent_dim))
                                .child(icon_svg(if is_saved { "bookmark-check" } else { "bookmark" }, 16.5 * p.m.zoom, backdrop_ink(p, 0.95)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(key) = this.mixes.get(mix_idx).map(|m| m.key.clone()) {
                                        this.toggle_save_mix(&key);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("hero-see-all")
                                .h(p.px(41.0))
                                .px(p.px(16.0))
                                .rounded(p.r(999.0))
                                .bg(rgba(0x28233199))
                                .border(p.bw())
                                .border_color(rgba(0xffffff55))
                                .flex()
                                .items_center()
                                .gap(p.px(6.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(accent_dim))
                                .text_size(p.text(13.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(backdrop_ink(p, 0.95))
                                .child(t(loc, "hero.see_all"))
                                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, backdrop_ink(p, 0.95)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_made_for_you();
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .right(p.px(22.0))
                .bottom(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.0)).text_color(backdrop_ink(p, 0.9)).child(format!("{:02} / {:02}", idx + 1, mix_count)))
                .child(div().flex().items_center().children(dots)),
        )
        .into_any_element()
}
