use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::shortcuts::{DISCOVER_PAGES, LIBRARY_PAGES};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::*, rgba,
};
use sections::{render_brand_header, render_playlists_section, render_sidebar_search, section_label, shortcut_hint};

mod sections;

pub fn render_sidebar(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let blur = app.session.slots.sidebar_blur;
    let card_bg = if blur { p.card_glass } else { p.card };
    let rail_bg = if blur { p.rail_glass } else { p.rail };
    // Holding ⌘ shows each item's shortcut at its right edge (Settings ▸ Shortcuts edits them).
    let show_hints = app.cmd_hint_visible();
    let hint = |shortcut_id: &str| -> Option<AnyElement> {
        let key = show_hints.then(|| app.shortcut_chord(shortcut_id)).flatten().and_then(|c| crate::shortcuts::cmd_only_key(&c))?;
        Some(shortcut_hint(key, p))
    };
    let nav_btn = |id: &'static str,
                   icon: &'static str,
                   label: &'static str,
                   active: bool,
                   target_nav: ActiveNav,
                   shortcut_id: &'static str,
                   cx: &mut Context<'_, OrbisApp>| {
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(p.px(12.0))
            .w_full()
            .min_h(p.px(39.0))
            .px(p.px(13.0))
            .py(p.px(8.0))
            .rounded(p.r(8.0))
            .cursor_pointer()
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .text_color(if active { p.accent } else { p.nav_ink })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .when(active, |el| el.child(div().absolute().left(p.px(1.0)).w(p.px(2.5)).h(p.px(18.0)).rounded(p.r(4.0)).bg(p.accent)))
            .child(icon_svg(icon, 18.0 * p.m.zoom, if active { p.accent } else { p.nav_ink }))
            .child(div().text_size(p.text(14.0)).font_weight(FontWeight::MEDIUM).child(label))
            .when_some(hint(shortcut_id), |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_sidebar_page(target_nav.clone());
                this.invalidate(Dirty::Nav, cx);
            }))
    };

    // Icon + label come from the shared page table, so the sidebar and bookmarks never disagree.
    let page_btn = |id: &'static str, nav: &ActiveNav, cx: &mut Context<'_, OrbisApp>| {
        let (icon, key) = crate::bookmarks::list_page(nav);
        nav_btn(
            id,
            icon,
            t(loc, key),
            // A mix's detail page lives under the Made for you hub.
            (app.nav == *nav || (*nav == ActiveNav::MadeForYou && matches!(app.nav, ActiveNav::Mix(_)))) && app.modal.is_none(),
            nav.clone(),
            id,
            cx,
        )
    };
    let discover: Vec<_> = DISCOVER_PAGES.iter().map(|(id, nav)| page_btn(id, nav, cx)).collect();
    let library: Vec<_> = LIBRARY_PAGES.iter().map(|(id, nav)| page_btn(id, nav, cx)).collect();

    div()
        .relative()
        .w(p.px(app.layout.sidebar_w))
        .h_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(rail_bg)
        .border_r(p.bw())
        .border_color(if blur { p.hairline } else { p.edge })
        .child(render_brand_header(app, p, cx))
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(p.px(0.0))
                .child(
                    div()
                        .id("sidebar-nav")
                        .size_full()
                        .pt(p.px(10.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .child(render_sidebar_search(app, p, card_bg, cx))
                        .child(
                            div()
                                .px(p.px(14.0))
                                .py(p.px(8.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(22.0))
                                .child(div().flex().flex_col().gap(p.px(2.0)).child(section_label(t(loc, "nav.discover"), p)).children(discover))
                                .child(div().flex().flex_col().gap(p.px(2.0)).child(section_label(t(loc, "nav.library"), p)).children(library))
                                .child(render_playlists_section(app, p, show_hints, cx)),
                        ),
                )
                // Nav scrolls under the sticky logo + search and fades out, like the main titlebar.
                .child(div().absolute().top_0().left_0().right_0().h(p.px(10.0)).bg(linear_gradient(
                    180.0,
                    linear_color_stop(rail_bg, 0.0),
                    linear_color_stop(Rgba { a: 0.0, ..rail_bg }, 1.0),
                ))),
        )
        .child(div().h(p.px(70.0)).flex_shrink_0())
        .child(
            div().id("sidebar-resize-handle").absolute().top(p.px(42.0)).bottom_0().right_0().w(p.px(5.0)).cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.resizing_sidebar = true;
                    cx.stop_propagation();
                    // The root pass shows the resize cursor.
                    this.invalidate(Dirty::Local(ViewKey::Root), cx);
                }),
            ),
        )
        .into_any_element()
}
