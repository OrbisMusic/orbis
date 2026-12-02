use super::*;

/// Square shelf card: artwork with the title (or a Daily Mix's big number) over it, artist line beneath.
pub fn render_mix_card(app: &OrbisApp, idx: usize, mix: &Mix, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cols = app.layout.album_cols();
    let art_h = app.layout.album_card_h(cols, 18.0);
    let playing = app.is_playing() && app.session.mix_key.as_deref() == Some(mix.key.as_str());
    let saved = app.session.saved_mix_keys.contains(&mix.key);
    let seed = format!("mix-{}", mix_title(mix));
    let daily = mix_section(&mix.key) == MixSection::Daily;
    let white = crate::hero::backdrop_ink(p, 1.0);

    let overlay = if daily {
        div()
            .flex()
            .flex_col()
            .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(rgba(0xf4effcd0)).child(mix.first.to_uppercase()))
            .child(
                div().text_size(p.text(art_h * 0.40)).line_height(p.px(art_h * 0.40)).font_weight(FontWeight::BOLD).text_color(white).child(mix.last.clone()),
            )
    } else {
        div()
            .flex()
            .flex_col()
            .text_size(p.text((art_h * 0.115).clamp(14.0, 22.0)))
            .line_height(p.px((art_h * 0.13).clamp(16.0, 25.0)))
            .text_color(white)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(mix.first.clone()))
            .child(div().italic().text_color(crate::hero::backdrop_tints(p).0).child(mix.last.clone()))
    };

    div()
        .id(SharedString::from(format!("mfy-card-{idx}")))
        // A fixed square, not flex_1: flex sized these cards to their text (tall slivers with titles broken per syllable).
        .group("mfy-card")
        .w(p.px(art_h))
        .flex_none()
        .flex()
        .flex_col()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w_full()
                .h(p.px(art_h))
                .rounded(p.r(12.0))
                .overflow_hidden()
                .bg(p.card)
                .child(render_mix_art(mix, &seed, p.r(12.0)))
                .child(div().absolute().inset_0().rounded(p.r(12.0)).bg(linear_gradient(
                    180.0,
                    linear_color_stop(rgba(0x0b0a1400), 0.35),
                    linear_color_stop(rgba(0x0b0a14d8), 1.0),
                )))
                .child(div().absolute().left(p.px(12.0)).right(p.px(52.0)).bottom(p.px(11.0)).child(overlay))
                .when(playing || saved, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(p.px(9.0))
                            .left(p.px(9.0))
                            .size(p.px(24.0))
                            .rounded(p.r(999.0))
                            .bg(rgba(0x0c0b12b8))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_svg(if playing { "audio-lines" } else { "bookmark-check" }, 13.0 * p.m.zoom, p.accent)),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(12.0))
                        .border(p.bw())
                        .border_color(if playing { p.accent } else { rgba(0xffffff18) })
                        .hover(|s| s.border_color(p.accent)),
                )
                .child(div().absolute().top(p.px(8.0)).right(p.px(8.0)).child(mix_menu(app, idx, mix, "mfy-card", p, cx)))
                .child(
                    div()
                        .id(SharedString::from(format!("mfy-card-play-{idx}")))
                        .icon_tip(t(loc, if playing { "hero.pause" } else { "hero.play" }), p)
                        .absolute()
                        .right(p.px(10.0))
                        .bottom(p.px(10.0))
                        .size(p.px(38.0))
                        .rounded(p.r(999.0))
                        .bg(p.accent)
                        .shadow_lg()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.opacity(0.9))
                        .when(!playing, |el| el.opacity(0.0).group_hover("mfy-card", |s| s.opacity(1.0)))
                        .child(play_pause_icon(SharedString::from(format!("mfy-card-morph-{idx}")), playing, 16.0, p.primary_ink))
                        .on_click(play_listener(mix.key.clone(), cx)),
                ),
        )
        .child(
            div()
                .mt(p.px(9.0))
                .text_size(p.text(13.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if playing { p.accent } else { p.ink })
                .truncate()
                .child(mix_title(mix)),
        )
        .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).truncate().child(mix.genre.clone()))
        .on_click(open_listener(mix.key.clone(), cx))
        .into_any_element()
}
