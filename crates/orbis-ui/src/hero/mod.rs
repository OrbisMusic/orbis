mod actions;

use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_hero_backdrop};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, rgb, rgba,
};

pub fn render_hero(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let mix_count = app.mixes.len().max(1);
    let idx = app.session.feature_index.min(mix_count - 1);
    let Some(mix) = app.mixes.get(idx) else {
        return div().into_any_element();
    };
    let is_saved = app.session.saved_mixes.contains(&idx);
    let is_mix_live = app.session.mix_index == Some(idx) && app.is_playing();
    let loc = app.session.locale;
    let count_str = mix.ids.len().to_string();
    let mix_seed = format!("mix-{} {}", mix.first, mix.last);
    let z = p.m.zoom;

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
                .child(
                    div()
                        .h(p.px(5.5))
                        .w(p.px(if on { 20.0 } else { 5.5 }))
                        .rounded(p.r(99.0))
                        .bg(if on { p.accent } else { rgba(0xdcd6e677) }),
                )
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
    let r16 = f32::from(p.r(16.0));

    div()
        .relative()
        .w_full()
        .min_w(p.px(0.0))
        .min_h(p.px(hero_h))
        .rounded(p.r(16.0))
        .overflow_hidden()
        .bg(rgb(0x242032))
        .child(render_hero_backdrop(
            mix.cover_path.as_deref(),
            &mix_seed,
            r16,
            z,
        ))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(p.r(16.0))
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(rgba(0x0b0a14c8), 0.0),
                    linear_color_stop(rgba(0x0b0a1418), 0.78),
                )),
        )
        .child(corner_mask(r16, p.canvas))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(p.r(16.0))
                .border(p.bw())
                .border_color(rgba(0xffffff1a)),
        )
        .child(
            div()
                .relative()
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
                        .text_color(rgb(0xdccbf3))
                        .child(icon_svg("audio-lines", 14.0 * z, p.accent))
                        .child(t(loc, "hero.badge")),
                )
                .child(
                    div()
                        .mt(p.px(8.0))
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap_x(p.px(10.0))
                        .text_size(p.text(title_sz))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xf8f5ff))
                        .child(mix.first.clone())
                        .child(
                            div()
                                .italic()
                                .text_color(rgb(0xe6d9fa))
                                .child(mix.last.clone()),
                        ),
                )
                .child(
                    div()
                        .mt(p.px(6.0))
                        .text_size(p.text(if compact { 13.4 } else { 14.5 }))
                        .text_color(rgb(0xe1dceb))
                        .child(mix.description.clone()),
                )
                .child(
                    div()
                        .mt(p.px(8.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(12.0))
                        .text_color(rgb(0xc1b8cb))
                        .child(mix.genre.clone())
                        .child("•")
                        .child(tf(loc, "hero.tracks_lossless", &[("n", &count_str)])),
                )
                .child(actions::render_hero_actions(
                    idx,
                    is_mix_live,
                    is_saved,
                    compact,
                    loc,
                    p,
                    cx,
                )),
        )
        .child(
            div()
                .absolute()
                .right(p.px(22.0))
                .bottom(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .text_size(p.text(11.0))
                        .text_color(rgb(0xf6f0fd))
                        .child(format!("{:02} / {:02}", idx + 1, mix_count)),
                )
                .child(div().flex().items_center().children(dots)),
        )
        .into_any_element()
}
