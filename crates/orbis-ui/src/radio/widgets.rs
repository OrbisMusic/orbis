use super::catalog::CURATED_RADIO_DIRECTORY;
use super::state::RadioAddField;
use super::state::RadioTab;
use crate::assets::icon_svg;
use crate::cover::cover_palette;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::{PASTEL_INK, PASTEL_TONES, render_empty_hero_panel, render_hero_btn};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, div, linear_color_stop, linear_gradient, rgb, rgba,
};
use orbis_types::RadioStation;
use std::time::Duration;

pub fn render_station_row(app: &OrbisApp, idx: usize, st: &RadioStation, is_saved_list: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active = app.radio_player.active_id() == Some(st.id.as_str());
    let already_saved = app.has_saved_station(&st.id, &st.stream_url);
    let (c1, c2, ang) = cover_palette(&st.id);
    let (st_play, st_save, id_del) = (st.clone(), st.clone(), st.id.clone());

    div()
        .id(SharedString::from(format!("radio-row-{is_saved_list}-{idx}")))
        .w_full()
        .px(p.px(12.0))
        .py(p.px(10.0))
        .rounded(p.r(11.0))
        .bg(if active { p.active_glass } else { p.card })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(42.0))
                .rounded(p.r(9.0))
                .flex_shrink_0()
                .bg(linear_gradient(ang, linear_color_stop(rgb(c1), 0.0), linear_color_stop(rgb(c2), 1.0)))
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("radio", 19.0 * p.m.zoom, rgba(0xffffffe8))),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active { p.accent } else { p.ink })
                        .truncate()
                        .child(st.name.clone()),
                )
                .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(format!("{} · {}", st.genre, st.location))),
        )
        .child(
            div()
                .px(p.px(8.0))
                .py(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .text_size(p.text(10.6))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(st.codec.clone()),
        )
        .child(
            div()
                .id(SharedString::from(format!("radio-play-{is_saved_list}-{idx}")))
                .h(p.px(32.0))
                .px(p.px(13.0))
                .rounded(p.r(999.0))
                .bg(if active { p.accent } else { p.active_glass })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg(if active { "stop-fill" } else { "play-fill" }, 11.5 * p.m.zoom, if active { p.primary_ink } else { p.ink }))
                .child(
                    div()
                        .text_size(p.text(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active { p.primary_ink } else { p.ink })
                        .child(t(loc, if active { "radio.stop" } else { "radio.play" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_or_toggle_radio(&st_play);
                    cx.notify();
                })),
        )
        .child(if is_saved_list {
            div()
                .id(SharedString::from(format!("radio-del-{idx}")))
                .icon_tip(t(loc, "widgets.remove"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("trash-2", 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.remove_radio_station(&id_del, None);
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div()
                .id(SharedString::from(format!("radio-save-{idx}")))
                .h(p.px(30.0))
                .px(p.px(11.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .bg(if already_saved { p.badge_bg } else { rgba(0x00000000) })
                .border_color(if already_saved { p.badge_border } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(if already_saved { "check" } else { "plus" }, 12.5 * p.m.zoom, if already_saved { p.accent } else { p.ink }))
                .child(
                    div()
                        .text_size(p.text(11.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if already_saved { p.accent } else { p.ink })
                        .child(t(loc, if already_saved { "playlist.added_btn" } else { "playlist.add_btn" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if already_saved {
                        this.remove_radio_station(&st_save.id, Some(&st_save.stream_url));
                    } else {
                        this.save_radio_station(st_save.clone());
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .into_any_element()
}

pub fn render_add_station_form(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.radio_view;
    let field_box = |id: &'static str, field: RadioAddField, val: &str, ph: &'static str, cx: &mut Context<OrbisApp>| {
        let active = st.active_field == Some(field);
        div()
            .id(id)
            .flex_1()
            .min_w(p.px(160.0))
            .h(p.px(34.0))
            .px(p.px(11.0))
            .rounded(p.r(8.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_pointer()
            .child(crate::text_field::field_text(val, ph, active, 14.0, p).text_size(p.text(12.4)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.radio_view.filter_active = false;
                this.radio_view.active_field = Some(field);
                cx.notify();
            }))
    };

    div()
        .w_full()
        .mb(p.px(16.0))
        .p(p.px(16.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.add_station")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .child(field_box("radio-f-name", RadioAddField::Name, &st.draft_name, t(loc, "radio.name_placeholder"), cx))
                .child(field_box("radio-f-url", RadioAddField::Url, &st.draft_url, t(loc, "radio.url_placeholder"), cx))
                .child(field_box("radio-f-genre", RadioAddField::Genre, &st.draft_genre, t(loc, "radio.genre_placeholder"), cx)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .id("radio-submit-btn")
                        .h(p.px(32.0))
                        .px(p.px(15.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "settings.ai_save"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.submit_custom_radio_station();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("radio-cancel-btn")
                        .h(p.px(32.0))
                        .px(p.px(13.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(12.4))
                        .text_color(p.subtle)
                        .child(t(loc, "common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.radio_view.close_add_form();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

/// Empty "My Stations": a live broadcast hero plus one-tap curated stations so the page is never a dead end.
pub fn render_empty_hero(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
                                    cx.notify();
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
                    cx.notify();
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
