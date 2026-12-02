//! Home before the library has any music: welcome card (hero slot) and the empty shelf tile.
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tracks::table_row::{action, orbit};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

pub fn render_welcome(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let step = |n: u32, key: &'static str, on: bool| {
        div()
            .h(p.px(40.0))
            .pl(p.px(6.0))
            .pr(p.px(16.0))
            .gap(p.px(10.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .text_size(p.text(13.0))
            .when(on, |d| d.bg(p.active_bg).text_color(p.ink).font_weight(FontWeight::SEMIBOLD))
            .when(!on, |d| d.border(p.bw()).border_color(p.edge).text_color(p.muted))
            .child(
                div()
                    .size(p.px(28.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(p.text(12.0))
                    .when(on, |d| d.bg(p.accent).text_color(p.primary_ink))
                    .when(!on, |d| d.border(p.bw()).border_color(p.edge))
                    .child(n.to_string()),
            )
            .child(t(loc, key))
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(22.0))
        .px(p.px(48.0))
        .py(p.px(30.0))
        .rounded(p.r(22.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(44.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(p.px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .text_size(p.text(11.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent_ink)
                                .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(p.accent))
                                .child(t(loc, "home.welcome_badge")),
                        )
                        .child(
                            div()
                                .text_size(p.text(40.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.ink)
                                .child(t(loc, "home.welcome_a"))
                                .child(div().text_color(p.accent_ink).child(t(loc, "home.welcome_b"))),
                        )
                        .child(div().text_size(p.text(15.0)).line_height(p.px(24.0)).text_color(p.muted).child(t(loc, "home.welcome_body")))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(10.0))
                                .mt(p.px(6.0))
                                .child(
                                    action("home-import", "download", t(loc, "nav.import_music"), true, p)
                                        .on_click(cx.listener(|this, _, _, cx| this.import_library_folders(cx))),
                                )
                                .child(
                                    action("home-choose", "folder", t(loc, "tracks.choose_folder"), false, p)
                                        .on_click(cx.listener(|this, _, _, cx| this.add_library_folders(cx))),
                                )
                                .child(
                                    div()
                                        .id("home-radio")
                                        .h(p.px(44.0))
                                        .px(p.px(14.0))
                                        .gap(p.px(8.0))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .text_size(p.text(14.0))
                                        .text_color(p.muted)
                                        .hover(|s| s.text_color(p.ink))
                                        .child(icon_svg("radio", 16.0 * p.m.zoom, p.muted))
                                        .child(t(loc, "home.radio_cta"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_sidebar_page(ActiveNav::LiveRadio);
                                            this.invalidate(crate::region_views::Dirty::Nav, cx);
                                        })),
                                ),
                        ),
                )
                .child(orbit(p, "house")),
        )
        .child(div().flex().flex_wrap().gap(p.px(10.0)).child(step(1, "home.step1", true)).child(step(2, "home.step2", false)).child(step(
            3,
            "home.step3",
            false,
        )))
        .into_any_element()
}

/// The dashed "first album" tile shown under the shelf header while the shelf has no albums.
pub fn render_shelf_empty(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .id("shelf-add-first")
        .w(p.px(190.0))
        .mt(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.add_library_folders(cx)))
        .child(
            div()
                .w_full()
                .h(p.px(190.0))
                .rounded(p.r(14.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(p.px(10.0))
                .text_size(p.text(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent_ink)
                .child(div().size(p.px(40.0)).rounded(p.r(999.0)).bg(p.active_bg).flex().items_center().justify_center().child(icon_svg(
                    "plus",
                    18.0 * p.m.zoom,
                    p.accent_ink,
                )))
                .child(t(loc, "home.shelf_add")),
        )
        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "home.shelf_add_title")))
        .child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "home.shelf_add_sub")))
        .into_any_element()
}
