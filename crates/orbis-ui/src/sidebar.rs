use crate::assets::icon_svg;
use crate::i18n::t;
use crate::shortcuts::{DISCOVER_PAGES, LIBRARY_PAGES};
use crate::sidebar_logo::render_logo;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};

pub fn render_sidebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
                   cx: &mut Context<OrbisApp>| {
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
            .bg(if active {
                p.active_glass
            } else {
                rgba(0x00000000)
            })
            .text_color(if active { p.accent } else { p.nav_ink })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .when(active, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(p.px(1.0))
                        .w(p.px(2.5))
                        .h(p.px(18.0))
                        .rounded(p.r(4.0))
                        .bg(p.accent),
                )
            })
            .child(icon_svg(
                icon,
                18.0 * p.m.zoom,
                if active { p.accent } else { p.nav_ink },
            ))
            .child(
                div()
                    .text_size(p.text(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            )
            .when_some(hint(shortcut_id), |el, badge| el.child(badge))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_sidebar_page(target_nav.clone());
                cx.notify();
            }))
    };

    // Icon + label come from the shared page table, so the sidebar and bookmarks never disagree.
    let page_btn = |id: &'static str, nav: &ActiveNav, cx: &mut Context<OrbisApp>| {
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
    let section_label = |text: &'static str| {
        div()
            .mx(p.px(13.0))
            .mb(p.px(8.0))
            .text_size(p.text(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .child(text)
    };

    let mut playlists_ui = Vec::with_capacity(app.session.playlists.len());
    for (idx, pl) in app.session.playlists.iter().enumerate() {
        let key = pl.key.clone();
        let name = pl.name.clone();
        let active = app.nav == ActiveNav::Playlist(key.clone()) && app.modal.is_none();
        playlists_ui.push(
            div()
                .id(SharedString::from(format!("pl-nav-{key}")))
                .relative()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .w_full()
                .min_h(p.px(35.0))
                .px(p.px(13.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .cursor_pointer()
                .bg(if active {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .text_color(if active { p.accent } else { p.nav_ink })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(p.px(1.0))
                            .w(p.px(2.5))
                            .h(p.px(16.0))
                            .rounded(p.r(4.0))
                            .bg(p.accent),
                    )
                })
                .child(match &pl.smart {
                    Some(rules) => crate::smart_playlist::smart_tile(rules, 16.5, p),
                    None => div()
                        .size(p.px(16.5))
                        .rounded(p.r(4.0))
                        .bg(if idx % 2 == 1 {
                            rgb(0x416961)
                        } else {
                            rgb(0x504271)
                        })
                        .border(p.bw())
                        .border_color(rgb(0x6d5f8d)),
                })
                .child(div().text_size(p.text(13.2)).truncate().child(name))
                .when_some(
                    (idx < crate::shortcuts::PLAYLIST_SLOTS).then(|| hint(&format!("nav.playlist.{}", idx + 1))).flatten(),
                    |el, badge| el.child(badge),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_playlist(key.clone());
                    cx.notify();
                }))
                .into_any_element(),
        );
    }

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
        .child(
            div()
                .id("brand-home")
                .mt(p.px(40.0))
                .pb(p.px(4.0))
                .px(p.px(24.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .child(render_logo(app, p))
                .child(
                    div()
                        .text_size(p.text(19.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(crate::theme::lerp_rgba(p.ink, p.accent, 0.2))
                        .child("O R B I S"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.go_home();
                    cx.notify();
                })),
        )
        .child(
            div().relative().flex_1().min_h(p.px(0.0)).child(
            div()
                .id("sidebar-nav")
                .size_full()
                .pt(p.px(10.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child({
                    let search_active = app.nav == ActiveNav::Search && app.modal.is_none();
                    div()
                        .id("sidebar-search")
                        .mx(p.px(14.0))
                        .mb(p.px(6.0))
                        .h(p.px(32.0))
                        .flex_shrink_0()
                        // The nav column overflows and scrolls, so without this flex shrinks the box below its height.
                        .flex_shrink_0()
                        .px(p.px(12.0))
                        .rounded(p.r(10.0))
                        .bg(if search_active {
                            p.active_glass
                        } else {
                            card_bg
                        })
                        .border(p.bw())
                        .border_color(if search_active { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg(
                            "search",
                            15.5 * p.m.zoom,
                            if search_active { p.accent } else { p.muted },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .text_size(p.text(13.6))
                                .line_height(p.px(20.0))
                                .text_color(if search_active { p.ink } else { p.muted })
                                .truncate()
                                .child(t(loc, "topbar.search_placeholder")),
                        )
                        .when_some(app.shortcut_chord("nav.search"), |el, chord| el.child(
                            div()
                                .h(p.px(18.0))
                                .px(p.px(5.0))
                                .flex()
                                .items_center()
                                .rounded(p.r(4.0))
                                .border(p.bw())
                                .border_color(p.edge)
                                .flex_shrink_0()
                                .text_size(p.text(9.8))
                                .line_height(p.px(12.0))
                                .text_color(p.subtle)
                                .child(crate::shortcuts::display(&chord)),
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_search(None, cx);
                            cx.notify();
                        }))
                })
                .child(
                    div()
                        .px(p.px(14.0))
                        .py(p.px(8.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(22.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(section_label(t(loc, "nav.discover")))
                                .children(discover),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(section_label(t(loc, "nav.library")))
                                .children(library),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(p.px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .pr(p.px(8.0))
                                        .child(section_label(t(loc, "nav.playlists")))
                                        .child(div().flex_1())
                                        .child(
                                            div()
                                                .id("btn-new-smart-playlist")
                                                .icon_tip(t(loc, "smart.title"), p)
                                                .size(p.px(24.0))
                                                .rounded(p.r(6.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(p.active_glass))
                                                .child(icon_svg("sparkles", 13.0 * p.m.zoom, p.muted))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.open_smart_editor(None);
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .id("btn-new-playlist")
                                                .icon_tip(t(loc, "modal.create_playlist_title"), p)
                                                .size(p.px(24.0))
                                                .rounded(p.r(6.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .hover(|s| s.bg(p.active_glass))
                                                .child(icon_svg("plus", 14.0 * p.m.zoom, p.muted))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.input_text.clear();
                                                    this.modal = Some(ModalKind::NewPlaylist(None));
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .children(playlists_ui),
                        ),
                ),
            )
            // Nav scrolls under the sticky logo + search and fades out, like the main titlebar.
            .child(
                div().absolute().top_0().left_0().right_0().h(p.px(10.0))
                    .bg(linear_gradient(180.0, linear_color_stop(rail_bg, 0.0), linear_color_stop(Rgba { a: 0.0, ..rail_bg }, 1.0))),
            ),
        )
        .child(div().h(p.px(70.0)).flex_shrink_0())
        .child(
            div()
                .id("sidebar-resize-handle")
                .absolute()
                .top(p.px(42.0))
                .bottom_0()
                .right_0()
                .w(p.px(5.0))
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.resizing_sidebar = true;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
        )
        .into_any_element()
}

/// Faint keycap pill with the key of a `⌘<key>` shortcut (`1`), at the right edge of a sidebar row while ⌘ is held.
fn shortcut_hint(key: String, p: Palette) -> AnyElement {
    div()
        .absolute()
        .right(p.px(8.0))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .child(
            div()
                .h(p.px(18.0))
                .min_w(p.px(18.0))
                .px(p.px(5.0))
                .rounded(p.r(5.0))
                .border(p.bw())
                .border_color(p.hairline)
                .flex()
                .items_center()
                .justify_center()
                .text_size(p.text(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.dim)
                .child(key),
        )
        .into_any_element()
}
