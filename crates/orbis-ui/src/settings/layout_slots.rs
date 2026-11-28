use super::{section_card, setting_row, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::LayoutSlots;

#[derive(Clone, Copy)]
pub struct LayoutSlotDef {
    pub id_suffix: &'static str,
    pub label_key: &'static str,
    pub desc_key: &'static str,
    pub get: fn(LayoutSlots) -> bool,
    pub toggle: fn(&mut LayoutSlots),
}

pub const LAYOUT_SLOT_DEFS: [LayoutSlotDef; 7] = [
    LayoutSlotDef {
        id_suffix: "side",
        label_key: "modal.slot_sidebar",
        desc_key: "settings.slot_sidebar_desc",
        get: |s| s.show_sidebar,
        toggle: |s| s.show_sidebar = !s.show_sidebar,
    },
    LayoutSlotDef {
        id_suffix: "blur",
        label_key: "modal.slot_sidebar_blur",
        desc_key: "settings.slot_sidebar_blur_desc",
        get: |s| s.sidebar_blur,
        toggle: |s| s.sidebar_blur = !s.sidebar_blur,
    },
    LayoutSlotDef {
        id_suffix: "menubar",
        label_key: "modal.slot_menubar",
        desc_key: "settings.slot_menubar_desc",
        get: |s| s.show_menubar_marquee,
        toggle: |s| s.show_menubar_marquee = !s.show_menubar_marquee,
    },
    LayoutSlotDef {
        id_suffix: "vu",
        label_key: "modal.slot_vu",
        desc_key: "settings.slot_vu_desc",
        get: |s| s.show_vu_strip,
        toggle: |s| s.show_vu_strip = !s.show_vu_strip,
    },
    LayoutSlotDef {
        id_suffix: "hero",
        label_key: "modal.slot_hero",
        desc_key: "settings.slot_hero_desc",
        get: |s| s.show_hero,
        toggle: |s| s.show_hero = !s.show_hero,
    },
    LayoutSlotDef {
        id_suffix: "shelf",
        label_key: "modal.slot_shelf",
        desc_key: "settings.slot_shelf_desc",
        get: |s| s.show_shelf,
        toggle: |s| s.show_shelf = !s.show_shelf,
    },
    LayoutSlotDef {
        id_suffix: "next",
        label_key: "modal.slot_up_next",
        desc_key: "settings.slot_next_desc",
        get: |s| s.show_up_next,
        toggle: |s| s.show_up_next = !s.show_up_next,
    },
];

pub(super) fn render_layout_card(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let slots = app.session.slots;
    let mut rows: Vec<AnyElement> = LAYOUT_SLOT_DEFS
        .into_iter()
        .map(|def| {
            let toggle = def.toggle;
            let sw = toggle_switch(
                format!("set-sl-{}", def.id_suffix),
                (def.get)(slots),
                p,
                move |a, _| {
                    toggle(&mut a.session.slots);
                    a.sync_menubar();
                    a.persist();
                },
                cx,
            );
            setting_row(t(loc, def.label_key), t(loc, def.desc_key), sw, false, p)
        })
        .collect();

    let reset_btn = div()
        .id("set-reset-deck")
        .h(p.px(32.0))
        .px(p.px(14.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg("repeat", 13.5 * p.m.zoom, p.subtle))
        .child(
            div()
                .text_size(p.text(12.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.ink)
                .child(t(loc, "settings.reset_btn")),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.reset_deck_safe();
            cx.notify();
        }))
        .into_any_element();

    rows.push(setting_row(
        t(loc, "settings.reset_layout"),
        t(loc, "settings.reset_layout_desc"),
        reset_btn,
        true,
        p,
    ));
    section_card(t(loc, "settings.sec.layout"), rows, p)
}
