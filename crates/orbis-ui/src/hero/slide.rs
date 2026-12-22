use super::actions::render_hero_actions;
use super::{backdrop_ink, backdrop_tints, mix_title_text};
use crate::assets::icon_svg;
use crate::cover::render_mix_backdrop;
use crate::i18n::{t, tf};
use crate::made_for_you::cards::mix_title;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, rgb, rgba,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_hero_slide(
    app: &OrbisApp,
    idx: usize,
    mix_idx: usize,
    compact: bool,
    hero_h: f32,
    top_h: f32,
    fade_h: f32,
    pad_x: f32,
    title_sz: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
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

    div()
        .relative()
        .w_full()
        .h_full()
        .min_h(p.px(hero_h))
        .overflow_hidden()
        .bg(rgb(0x242032))
        .child(div().absolute().inset_0().child(render_mix_backdrop(mix, &mix_seed, p.px(0.0))))
        .child(div().absolute().inset_0().bg(linear_gradient(90.0, linear_color_stop(rgba(0x0b0a14c8), 0.0), linear_color_stop(rgba(0x0b0a1418), 0.78))))
        .when(fade_h > 0.0, |el| {
            el.child(div().absolute().bottom_0().left_0().right_0().h(p.px(fade_h)).bg(linear_gradient(
                180.0,
                linear_color_stop(Rgba { a: 0.0, ..p.canvas }, 0.0),
                linear_color_stop(p.canvas, 1.0),
            )))
        })
        .child(
            div()
                .relative()
                .w_full()
                .h_full()
                .min_h(p.px(hero_h))
                .px(p.px(pad_x))
                .pt(p.px(top_h + 24.0))
                .pb(p.px(fade_h + if compact { 44.0 } else { 26.0 }))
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
                        .id(SharedString::from(format!("hero-title-{idx}")))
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
                            this.invalidate(crate::region_views::Dirty::Nav, cx);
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
                .child(render_hero_actions(idx, mix_idx, play_key, is_mix_live, is_saved, compact, accent_dim, loc, p, cx)),
        )
        .into_any_element()
}
