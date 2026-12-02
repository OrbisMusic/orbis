//! Mix cards for the "Made for you" hub: the shelf card and the wide daylist card.
mod daylist;
mod mix;

pub use daylist::render_daylist_card;
pub use mix::render_mix_card;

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
fn play_listener(key: String, cx: &mut Context<'_, OrbisApp>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        this.play_mix(&key);
        this.invalidate(crate::region_views::Dirty::Queue, cx);
    })
}

/// On Repeat is an unshuffled chart and `seed:` demo mixes aren't built by the engine: Refresh can't change them.
pub(crate) fn can_refresh(key: &str) -> bool {
    key != "repeat" && !key.starts_with("seed:")
}

fn open_listener(key: String, cx: &mut Context<'_, OrbisApp>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        this.open_mix(key.clone());
        this.invalidate(crate::region_views::Dirty::Nav, cx);
    })
}

/// "⋯" trigger on a dark pill (it sits over artwork) plus its Save / Refresh / Hide menu when open.
fn mix_menu(app: &OrbisApp, idx: usize, mix: &Mix, group: &'static str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let open = app.mfy_menu.as_deref() == Some(mix.key.as_str());
    let saved = app.session.saved_mix_keys.contains(&mix.key);
    let key = mix.key.clone();
    let btn = menu_btn(SharedString::from(format!("mfy-menu-btn-{idx}")), 30.0, false, open, p, cx, move |this| this.mfy_menu = Some(key.clone()));
    let item = |id: &str, ico: &'static str, label: &'static str, act: fn(&mut OrbisApp, &str), key: &str, cx: &mut Context<'_, OrbisApp>| {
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
