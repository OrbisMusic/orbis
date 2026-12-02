use super::*;

/// Full-width daylist card, tinted by the current time-of-day slot.
pub fn render_daylist_card(app: &OrbisApp, idx: usize, mix: &Mix, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cw = app.layout.content_w;
    let compact = cw < 680.0;
    let title_sz = if cw >= 820.0 {
        54.0
    } else if cw >= 620.0 {
        40.0
    } else {
        30.0
    };
    let art = if compact { 112.0 } else { 168.0 };
    let slot = app.mixes_stamp.map_or(0, |s| usize::from(s.2)).min(SLOT_TINTS.len() - 1);
    let (c1, c2) = SLOT_TINTS[slot];
    let playing = app.is_playing() && app.session.mix_key.as_deref() == Some(mix.key.as_str());
    let seed = format!("mix-{}", mix_title(mix));

    div()
        .id("mfy-daylist")
        .group("mfy-daylist")
        .relative()
        .w_full()
        .rounded(p.r(18.0))
        .overflow_hidden()
        .cursor_pointer()
        .bg(linear_gradient(115.0, linear_color_stop(rgb(c1), 0.0), linear_color_stop(rgb(c2), 1.0)))
        .child(div().absolute().right(p.px(-30.0)).top(p.px(-40.0)).child(icon_svg(
            if slot == 0 || slot == 5 { "moon" } else { "sun" },
            260.0 * p.m.zoom,
            rgba(0xffffff14),
        )))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).border(p.bw()).border_color(if playing { p.accent } else { rgba(0xffffff1f) }))
        .child(
            div()
                .relative()
                .w_full()
                .p(p.px(if compact { 18.0 } else { 26.0 }))
                .flex()
                .items_center()
                .gap(p.px(if compact { 16.0 } else { 26.0 }))
                .child(div().relative().size(p.px(art)).flex_shrink_0().rounded(p.r(12.0)).overflow_hidden().shadow_lg().child(render_mix_art(
                    mix,
                    &seed,
                    p.r(12.0),
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(7.0))
                                .text_size(p.text(11.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgba(0xfff6ecdd))
                                .child(icon_svg("sparkles", 13.0 * p.m.zoom, rgb(0xfff2e0)))
                                .child(t(loc, "mfy.daylist")),
                        )
                        .child(
                            div()
                                .mt(p.px(6.0))
                                .text_size(p.text(title_sz))
                                .line_height(p.px(title_sz * 1.12))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xfffaf4))
                                .child(crate::hero::mix_title_text(
                                    &mix.first,
                                    &mix.last,
                                    app.engine_ui.theme_metrics.ui_font.clone(),
                                    rgb(0xfffaf4),
                                    rgba(0xfff1e4e6),
                                )),
                        )
                        .child(
                            div()
                                .mt(p.px(4.0))
                                .text_size(p.text(if compact { 13.0 } else { 14.2 }))
                                .text_color(rgba(0xfff6eee0))
                                .child(mix.description.clone()),
                        )
                        .child(div().mt(p.px(4.0)).text_size(p.text(12.0)).text_color(rgba(0xffffffa8)).truncate().child(mix.genre.clone()))
                        .child(
                            div()
                                .mt(p.px(14.0))
                                .flex()
                                .items_center()
                                .gap(p.px(10.0))
                                .child(
                                    div()
                                        .id("mfy-daylist-play")
                                        .h(p.px(40.0))
                                        .px(p.px(18.0))
                                        .rounded(p.r(999.0))
                                        .bg(rgb(0xfffaf4))
                                        .text_color(rgb(c1))
                                        .flex()
                                        .items_center()
                                        .gap(p.px(8.0))
                                        .cursor_pointer()
                                        .hover(|s| s.opacity(0.92))
                                        .child(play_pause_icon(SharedString::from("mfy-daylist-morph"), playing, 16.0, rgb(c1)))
                                        .child(
                                            div()
                                                .text_size(p.text(13.4))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(t(loc, if playing { "hero.pause" } else { "hero.play" })),
                                        )
                                        .on_click(play_listener(mix.key.clone(), cx)),
                                )
                                .child(mix_menu(app, idx, mix, "mfy-daylist", p, cx)),
                        ),
                ),
        )
        .on_click(open_listener(mix.key.clone(), cx))
        .into_any_element()
}
