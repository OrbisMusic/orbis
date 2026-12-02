//! "Made for you" hub (daylist card + one shelf per section); the mix detail page lives in `detail`.
pub mod cards;
mod detail;
#[cfg(test)]
mod oracle_tests;

pub use detail::render_mix_page;

use crate::i18n::{t, tf};
use crate::mix_engine::{MixSection, mix_section};
use crate::state::OrbisApp;
use crate::theme::Palette;
use cards::{render_daylist_card, render_mix_card};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

/// Shelves in hub order, with their header keys.
const SHELVES: [(MixSection, &str); 6] = [
    (MixSection::Daily, "mfy.section.daily"),
    (MixSection::Top, "mfy.section.top"),
    (MixSection::Discover, "mfy.section.discover"),
    (MixSection::TimeCapsule, "mfy.section.time_capsule"),
    (MixSection::Moods, "mfy.section.moods"),
    (MixSection::Other, "mfy.section.more"),
];

pub fn render_made_for_you_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let visible: Vec<_> = app.visible_mixes().collect();
    let cols = app.layout.album_cols();

    let mut page = div()
        // 42 clears the top bar, + 8 like every other page header.
        .w_full()
        .pt(p.px(50.0))
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .gap(p.px(30.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(div().text_size(p.text(30.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "mfy.title")))
                .child(div().text_size(p.text(13.4)).text_color(p.muted).child(t(loc, "mfy.subtitle"))),
        );

    if let Some(&(idx, m)) = visible.iter().find(|(_, m)| mix_section(&m.key) == MixSection::Daylist) {
        page = page.child(render_daylist_card(app, idx, m, p, cx));
    }

    for (section, header) in SHELVES {
        let mixes: Vec<_> = visible.iter().filter(|(_, m)| mix_section(&m.key) == section).collect();
        if mixes.is_empty() {
            continue;
        }
        let rows: Vec<_> = mixes
            .chunks(cols)
            .map(|chunk| {
                let cards: Vec<AnyElement> = chunk.iter().map(|&&(idx, m)| render_mix_card(app, idx, m, p, cx)).collect();
                div().w_full().flex().gap(p.px(18.0)).children(cards)
            })
            .collect();
        page = page.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(14.0))
                .child(div().text_size(p.text(20.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, header)))
                .child(div().w_full().flex().flex_col().gap(p.px(22.0)).children(rows)),
        );
    }

    // Count only hidden keys that still have a mix, so the link never promises mixes that won't reappear.
    let hidden = app.mixes.iter().filter(|m| app.session.hidden_mix_keys.contains(&m.key)).count();
    page.when(hidden > 0, |el| {
        el.child(
            div().flex().justify_center().child(
                div()
                    .id("mfy-show-hidden")
                    .px(p.px(14.0))
                    .py(p.px(7.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(12.6))
                    .text_color(p.subtle)
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).text_color(p.accent))
                    .child(tf(loc, "mfy.show_hidden", &[("n", &hidden.to_string())]))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.unhide_all_mixes();
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    })),
            ),
        )
    })
    .into_any_element()
}
