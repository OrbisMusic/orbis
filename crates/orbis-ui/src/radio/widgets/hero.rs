use super::super::catalog::CURATED_RADIO_DIRECTORY;
use super::super::state::RadioTab;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::{PASTEL_INK, PASTEL_TONES, render_empty_hero_panel, render_hero_btn};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, div, linear_color_stop, linear_gradient, rgb, rgba,
};
use std::time::Duration;

/// Empty "My Stations": a live broadcast hero plus one-tap curated stations so the page is never a dead end.
pub fn render_empty_hero(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    const BOX: f32 = 184.0;
    const CORE: f32 = 72.0;

    // Three rings share one loop, offset by a third, so a wave always leaves the core.
    let mut pulse = div().relative().size(p.px(BOX)).flex_shrink_0();
    for i in 0..3 {
        let ring = div().absolute().rounded(p.r(999.0)).border(p.px(1.5)).border_color(p.accent).bg(Rgba { a: 0.05, ..p.accent });
        pulse = pulse.child(ring.with_animation(
            SharedString::from(format!("radio-wave-{i}")),
            Animation::new(Duration::from_millis(3000)).repeat(),
            move |el, t| {
                let ph = (t + i as f32 / 3.0) % 1.0;
                let d = CORE + ph * (BOX - CORE);
                el.size(p.px(d)).left(p.px((BOX - d) / 2.0)).top(p.px((BOX - d) / 2.0)).opacity((1.0 - ph) * 0.7)
            },
        ));
    }
    pulse = pulse.child(
        div()
            .absolute()
            .left(p.px((BOX - CORE) / 2.0))
            .top(p.px((BOX - CORE) / 2.0))
            .size(p.px(CORE))
            .rounded(p.r(999.0))
            .bg(linear_gradient(135.0, linear_color_stop(p.accent, 0.0), linear_color_stop(Rgba { a: 0.75, ..p.accent }, 1.0)))
            .shadow_lg()
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("radio", 30.0 * p.m.zoom, p.primary_ink)),
    );

    let hero = render_empty_hero_panel(
        pulse.into_any_element(),
        t(loc, "radio.on_air"),
        t(loc, "radio.hero_title"),
        t(loc, "radio.hero_sub"),
        vec![
            render_hero_btn("radio-browse-cta", "radio", t(loc, "radio.browse_cta"), true, p, |this, _| this.radio_view.tab = RadioTab::Browse, cx),
            render_hero_btn("radio-hero-add", "plus", t(loc, "radio.add_station"), false, p, |this, _| this.radio_view.open_add_form(), cx),
        ],
        p,
    );

    let cols = app.layout.genre_cols();
    let tiles: Vec<AnyElement> = CURATED_RADIO_DIRECTORY
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, c)| {
            let st = c.to_station();
            let active = app.radio_player.active_id() == Some(c.id);
            let (base, deep) = PASTEL_TONES[i % PASTEL_TONES.len()];
            let (st_play, st_save) = (st.clone(), st);
            let chip = |label: &'static str| {
                div()
                    .px(p.px(8.0))
                    .py(p.px(2.5))
                    .rounded(p.r(999.0))
                    .bg(rgba(0xffffff99))
                    .text_size(p.text(10.6))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(PASTEL_INK))
                    .child(label)
            };
            // Equalizer bars: still when idle, bouncing while this station is on air.
            let mut eq = div().h(p.px(22.0)).flex().items_end().gap(p.px(3.0));
            for b in 0..5 {
                let rest = [0.45, 0.8, 0.6, 1.0, 0.5][b];
                let bar = div().w(p.px(3.0)).rounded(p.r(2.0)).bg(if active { rgb(PASTEL_INK) } else { rgb(deep) }).h(p.px(22.0 * rest));
                eq = eq.child(if active {
                    bar.with_animation(SharedString::from(format!("radio-eq-{i}-{b}")), Animation::new(Duration::from_millis(900)).repeat(), move |el, t| {
                        let k = 0.25 + 0.75 * (((t + b as f32 * 0.23) * std::f32::consts::TAU).sin() * 0.5 + 0.5);
                        el.h(p.px(22.0 * k))
                    })
                    .into_any_element()
                } else {
                    bar.into_any_element()
                });
            }
            div()
                .id(SharedString::from(format!("radio-tile-{i}")))
                .group("radio-tile")
                .relative()
                .flex_1()
                .min_w(p.px(0.0))
                .h(p.px(156.0))
                .p(p.px(16.0))
                .rounded(p.r(12.0))
                .overflow_hidden()
                .bg(linear_gradient(140.0, linear_color_stop(rgb(base), 0.0), linear_color_stop(Rgba { a: 0.55, ..rgb(base) }, 1.0)))
                .border(p.bw())
                .border_color(if active { rgb(deep) } else { rgba(0x0f172a0f) })
                .flex()
                .flex_col()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.shadow_md().border_color(rgb(deep)))
                // Soft colour glow bleeding in from the corner.
                .child(div().absolute().right(p.px(-60.0)).top(p.px(-70.0)).size(p.px(190.0)).rounded(p.r(999.0)).bg(linear_gradient(
                    200.0,
                    linear_color_stop(Rgba { a: 0.6, ..rgb(deep) }, 0.0),
                    linear_color_stop(Rgba { a: 0.0, ..rgb(deep) }, 1.0),
                )))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(p.px(8.0))
                        .child(div().flex().flex_wrap().gap(p.px(6.0)).child(chip(c.genre)).child(chip(c.codec)))
                        .child(
                            div()
                                .id(SharedString::from(format!("radio-tile-save-{i}")))
                                .icon_tip(t(loc, "playlist.add_btn"), p)
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .flex_shrink_0()
                                .bg(rgba(0xffffffb3))
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(0.0)
                                .group_hover("radio-tile", |s| s.opacity(1.0))
                                .hover(|s| s.bg(rgba(0xffffffff)))
                                .child(icon_svg("plus", 13.5 * p.m.zoom, rgb(PASTEL_INK)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.save_radio_station(st_save.clone());
                                    this.invalidate_each([Dirty::stage_page(), Dirty::Toast], cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_end()
                        .justify_between()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .min_w(p.px(0.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(6.0))
                                .child(eq)
                                .child(
                                    div()
                                        .text_size(p.text(15.0))
                                        .line_height(p.px(19.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(PASTEL_INK))
                                        .truncate()
                                        .child(c.name),
                                )
                                .child(div().text_size(p.text(11.6)).text_color(rgba(0x1e293b99)).truncate().child(if active {
                                    t(loc, "radio.on_air")
                                } else {
                                    c.location
                                })),
                        )
                        .child(
                            div()
                                .size(p.px(40.0))
                                .rounded(p.r(999.0))
                                .flex_shrink_0()
                                .bg(if active { rgb(PASTEL_INK) } else { rgba(0xffffffff) })
                                .shadow_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_svg(
                                    if active { "stop-fill" } else { "play-fill" },
                                    14.0 * p.m.zoom,
                                    if active { rgba(0xffffffff) } else { rgb(PASTEL_INK) },
                                )),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_or_toggle_radio(&st_play);
                    this.invalidate_each([Dirty::Transport, Dirty::Track, Dirty::Toast], cx);
                }))
                .into_any_element()
        })
        .collect();
    let mut tiles = tiles.into_iter().peekable();
    let mut grid = div().w_full().flex().flex_col().gap(p.px(14.0));
    while tiles.peek().is_some() {
        let mut row: Vec<AnyElement> = tiles.by_ref().take(cols).collect();
        row.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        grid = grid.child(div().w_full().flex().gap(p.px(14.0)).children(row));
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(hero)
        .child(div().mt(p.px(10.0)).text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.hero_quick")))
        .child(grid)
        .into_any_element()
}
