//! Mix cards for the "Made for you" hub: the shelf card and the wide daylist card.
use crate::assets::icon_svg;
use crate::cover::render_mix_art;
use crate::i18n::t;
use crate::mix_engine::{MixSection, mix_section};
use crate::play_morph::play_pause_icon;
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::Mix;

pub(crate) fn mix_title(m: &Mix) -> String {
    format!("{} {}", m.first, m.last)
}

/// Dawn → night tints for the daylist card, indexed by `day_slot`.
const SLOT_TINTS: [(u32, u32); 6] = [
    (0x17153a, 0x3b2470), // late night
    (0x3a2a5c, 0xc97f78), // early morning
    (0x2c5677, 0xd9a85e), // morning
    (0x22636b, 0xc7954a), // afternoon
    (0x4f2658, 0xd2705a), // evening
    (0x131c3a, 0x55368a), // night
];

/// Plays the mix, or toggles play/pause when it is already the playing mix (same as the hero button).
fn play_listener(key: String, cx: &mut Context<OrbisApp>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        this.play_mix(&key);
        cx.notify();
    })
}

/// On Repeat is an unshuffled chart and `seed:` demo mixes aren't built by the engine: Refresh can't change them.
pub(crate) fn can_refresh(key: &str) -> bool {
    key != "repeat" && !key.starts_with("seed:")
}

fn open_listener(key: String, cx: &mut Context<OrbisApp>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        this.open_mix(key.clone());
        cx.notify();
    })
}

/// "⋯" trigger on a dark pill (it sits over artwork) plus its Save / Refresh / Hide menu when open.
fn mix_menu(app: &OrbisApp, idx: usize, mix: &Mix, group: &'static str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let open = app.mfy_menu.as_deref() == Some(mix.key.as_str());
    let saved = app.session.saved_mix_keys.contains(&mix.key);
    let key = mix.key.clone();
    let btn = menu_btn(SharedString::from(format!("mfy-menu-btn-{idx}")), 30.0, false, open, p, cx, move |this| this.mfy_menu = Some(key.clone()));
    let item = |id: &str, ico: &'static str, label: &'static str, act: fn(&mut OrbisApp, &str), key: &str, cx: &mut Context<OrbisApp>| {
        let key = key.to_string();
        menu_item(
            format!("mfy-{id}-{idx}"),
            ico,
            t(loc, label),
            false,
            p,
            move |this, _| {
                this.mfy_menu = None;
                act(this, &key)
            },
            cx,
        )
    };
    let menu = open.then(|| {
        let mut items = vec![item(
            "save",
            if saved { "bookmark-check" } else { "bookmark" },
            if saved { "modal.remove_favorite" } else { "modal.add_favorite" },
            OrbisApp::toggle_save_mix,
            &mix.key,
            cx,
        )];
        if can_refresh(&mix.key) {
            items.push(item("refresh", "refresh-cw", "mfy.menu.refresh", OrbisApp::refresh_mix, &mix.key, cx));
        }
        items.push(menu_sep(p));
        items.push(item("hide", "eye-off", "mfy.menu.hide", OrbisApp::hide_mix, &mix.key, cx));
        anchored_menu(30.0, menu_card(SharedString::from(format!("mfy-menu-{idx}")), p, cx).children(items), p)
    });
    div()
        .relative()
        .rounded(p.r(999.0))
        .bg(rgba(0x0c0b12b8))
        .when(!open, |el| el.opacity(0.0).group_hover(group, |s| s.opacity(1.0)))
        .child(btn)
        .children(menu)
        .into_any_element()
}

/// Square shelf card: artwork with the title (or a Daily Mix's big number) over it, artist line beneath.
pub fn render_mix_card(app: &OrbisApp, idx: usize, mix: &Mix, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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

/// Full-width daylist card, tinted by the current time-of-day slot.
pub fn render_daylist_card(app: &OrbisApp, idx: usize, mix: &Mix, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
