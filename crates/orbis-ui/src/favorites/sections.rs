use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::Mix;

pub fn render_mixes_section(app: &OrbisApp, mixes: &[(usize, &Mix)], show_heading: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let is_live = app.is_playing();
    let cols = app.layout.genre_cols().clamp(1, 3);
    let mut rows: Vec<AnyElement> = Vec::new();

    for (r_idx, chunk) in mixes.chunks(cols).enumerate() {
        let mut cards: Vec<AnyElement> = chunk
            .iter()
            .map(|&(mix_idx, m)| {
                let title = crate::made_for_you::cards::mix_title(m);
                let seed = format!("mix-{title}");
                let n = m.ids.len().to_string();
                let meta = format!("{} · {}", m.genre, tf(loc, "modal.tracks_count", &[("n", &n)]));
                let playing = is_live && app.session.mix_key.as_deref() == Some(m.key.as_str());
                let key = m.key.clone();
                let unsave_key = m.key.clone();
                let open_key = m.key.clone();
                div()
                    .id(SharedString::from(format!("fav-mix-card-{mix_idx}")))
                    .group("fav-mix-card")
                    .flex_1()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(if playing { p.accent } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(
                        div().relative().size(p.px(58.0)).rounded(p.r(9.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(crate::cover::render_mix_art(
                            m,
                            &seed,
                            p.r(9.0),
                        )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(2.5))
                            .child(
                                div()
                                    .text_size(p.text(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if playing { p.accent } else { p.ink })
                                    .truncate()
                                    .child(title),
                            )
                            .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(meta)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-play-{mix_idx}")))
                            .icon_tip(t(loc, if playing { "hero.pause" } else { "hero.play" }), p)
                            .size(p.px(32.0))
                            .rounded(p.r(999.0))
                            .bg(p.primary_btn)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .when(!playing, |el| el.opacity(0.0).group_hover("fav-mix-card", |s| s.opacity(1.0)))
                            .child(play_pause_icon(SharedString::from(format!("fav-mix-morph-{mix_idx}")), playing, 14.5, p.primary_ink))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.play_mix(&key);
                                this.invalidate(crate::region_views::Dirty::Queue, cx);
                            })),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("fav-mix-unsave-{mix_idx}")))
                            .icon_tip(t(loc, "modal.remove_favorite"), p)
                            .size(p.px(28.0))
                            .rounded(p.r(999.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("bookmark-check", 14.5 * p.m.zoom, p.accent))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_save_mix(&unsave_key);
                                this.invalidate(crate::region_views::Dirty::Library, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_mix(open_key.clone());
                        this.invalidate(crate::region_views::Dirty::Nav, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        rows.push(div().id(SharedString::from(format!("fav-mix-row-{r_idx}"))).w_full().flex().gap(p.px(12.0)).children(cards).into_any_element());
    }

    div()
        .w_full()
        .mb(p.px(24.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .when(show_heading, |el| {
            el.child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "favs.saved_mixes").to_uppercase()))
        })
        .children(rows)
        .into_any_element()
}
