use super::*;
use gpui::Div;

pub(super) fn genre_hero(app: &OrbisApp, name: &str, facts: Option<&GenreFacts>, has_tracks: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Div {
    let loc = app.session.locale;
    let seed = format!("genre-{}", name.to_lowercase());
    let lead_cover = facts.and_then(|f| f.cover.as_deref());
    // The counts show once the facts are read.
    let meta_counts = facts.map_or_else(String::new, |f| {
        let tracks_lbl = tf(loc, "modal.tracks_count", &[("n", &f.tracks.to_string())]);
        if f.albums == 0 { tracks_lbl } else { format!("{} · {tracks_lbl}", tf(loc, "shelf.albums_count", &[("n", &f.albums.to_string())])) }
    });

    let hero_actions = if has_tracks {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(p.px(10.0))
            .child(render_play_shuffle_pill(
                "genre",
                None,
                t(loc, "hero.play"),
                t(loc, "genres.shuffle"),
                true,
                p,
                |this| this.play_genre(false),
                |this| this.play_genre(true),
                cx,
            ))
            .child(div().ml(p.px(6.0)).text_size(p.text(12.4)).text_color(rgba(0xf4f2f8cc)).child(meta_counts))
            .into_any_element()
    } else {
        div().text_size(p.text(13.0)).text_color(rgba(0xf4f2f8b8)).child(t(loc, "genres.empty_meta")).into_any_element()
    };

    let compact_hero = app.layout.content_w < 680.0;
    let pad = p.px(if compact_hero { 20.0 } else { 28.0 });
    // Content stays in flow (like the album hero): an absolute box with left/right insets measured the
    // truncated title at zero width and drew only "…".
    div()
        .relative()
        .w_full()
        .mt(p.px(46.0))
        .min_h(p.px(if compact_hero { 268.0 } else { 340.0 }))
        .rounded(p.r(14.0))
        .overflow_hidden()
        .bg(p.card)
        .flex()
        .flex_col()
        .justify_end()
        .child(div().absolute().inset_0().child(render_genre_cover(name, lead_cover, &seed, p.r(14.0))))
        .child(div().absolute().inset_0().rounded(p.r(14.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x09080f2e), 0.0),
            linear_color_stop(rgba(0x09080fea), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(14.0)).border(p.bw()).border_color(rgba(0xffffff1c)))
        .child(
            div()
                .relative()
                .w_full()
                .pt(p.px(48.0))
                .px(pad)
                .pb(p.px(22.0))
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(rgba(0xffffffb3)).child(t(loc, "nav.genres").to_uppercase()))
                .child(
                    div()
                        .w_full()
                        .text_size(p.text(if compact_hero { 32.0 } else { 56.0 }))
                        .line_height(p.px(if compact_hero { 38.0 } else { 62.0 }))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(0xf8f6fc))
                        .line_clamp(2)
                        .child(name.to_owned()),
                )
                .child(hero_actions),
        )
}
