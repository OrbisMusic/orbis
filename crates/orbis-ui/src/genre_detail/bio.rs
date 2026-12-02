use super::*;
use gpui::Div;

pub(super) fn genre_bio_block(app: &OrbisApp, name: &str, has_tracks: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Div {
    let loc = app.session.locale;
    let genre_meta = lookup_genre_meta(name);
    let summary = genre_meta.map(|m| t(loc, m.summary).to_string()).unwrap_or_else(|| tf(loc, "genres.fallback_bio", &[("name", name)]));
    let detail = genre_meta.map(|m| t(loc, m.detail));
    let traits = genre_meta.map(|m| m.traits).unwrap_or(&[]);
    // shortcut: estimates line count from ~0.5em glyph width instead of measuring text; swap for a measured
    // height if the toggle shows up wrongly on unusual fonts or scripts.
    let chars_per_line = ((app.layout.content_w - 51.0).min(860.0) / (13.6 * 0.5)).max(1.0) as usize;
    let can_toggle = has_tracks && detail.is_some_and(|d| d.chars().count() > 2 * chars_per_line);
    let expanded = !can_toggle || app.genre_bio_expanded;

    // About card: accent rail, lead summary, collapsible detail and trait chips, text "Show more / less" toggle.
    div()
        .w_full()
        .relative()
        .rounded(p.r(14.0))
        .overflow_hidden()
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(div().absolute().top_0().bottom_0().left_0().w(p.px(3.0)).bg(p.accent))
        .child(
            div()
                .w_full()
                .px(p.px(24.0))
                .py(p.px(20.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("sparkles", 13.0 * p.m.zoom, p.accent)).child(
                    div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(format!(
                        "{} {}",
                        t(loc, "artists.about").to_uppercase(),
                        name.to_uppercase()
                    )),
                ))
                .child(
                    div().max_w(p.px(860.0)).text_size(p.text(17.0)).line_height(p.px(26.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(summary),
                )
                .when_some(detail, |el, txt| {
                    el.child(
                        div()
                            .max_w(p.px(860.0))
                            .text_size(p.text(13.6))
                            .line_height(p.px(21.0))
                            .text_color(p.muted)
                            .when(!expanded, |d| d.line_clamp(2))
                            .child(txt),
                    )
                })
                .when(!traits.is_empty(), |el| {
                    el.child(div().flex().flex_wrap().gap(p.px(8.0)).children(traits.iter().map(|tag| {
                        div()
                            .px(p.px(10.0))
                            .py(p.px(4.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .text_size(p.text(11.4))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent)
                            .child(t(loc, tag))
                    })))
                })
                .when(can_toggle, |el| {
                    el.child(
                        div()
                            .id("genre-bio-toggle")
                            .flex()
                            .items_center()
                            .gap(p.px(5.0))
                            .cursor_pointer()
                            .text_size(p.text(12.6))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .hover(|s| s.underline())
                            .child(t(loc, if expanded { "tip.show_less" } else { "tip.show_more" }))
                            .child(icon_svg(if expanded { "chevron-up" } else { "chevron-down" }, 13.0 * p.m.zoom, p.accent))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.genre_bio_expanded = !this.genre_bio_expanded;
                                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Genres)), cx);
                            })),
                    )
                }),
        )
}
