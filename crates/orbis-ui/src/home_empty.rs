//! Home before the library has any music: welcome card (hero slot) and the empty shelf tile.
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::skeleton::{skeleton_bar_pct, skeleton_box, skeleton_fade_row};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tracks::table_row::{action, orbit};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

pub fn render_welcome(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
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
                                .text_color(p.accent)
                                .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(p.accent))
                                .child(t(loc, "home.welcome_badge")),
                        )
                        .child(
                            div()
                                .text_size(p.text(40.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.ink)
                                .child(t(loc, "home.welcome_a"))
                                .child(div().text_color(p.accent).child(t(loc, "home.welcome_b"))),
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
        .into_any_element()
}

const SHELF_SKELETONS: [(f32, f32); 5] = [(72.0, 48.0), (58.0, 40.0), (80.0, 52.0), (64.0, 44.0), (50.0, 36.0)];

/// The dashed "first album" tile followed by fading album skeletons while the shelf has no albums.
pub fn render_shelf_empty(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let add_tile = div()
        .id("shelf-add-first")
        .w(p.px(190.0))
        .flex_shrink_0()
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
                .text_color(p.accent)
                .child(div().size(p.px(40.0)).rounded(p.r(999.0)).bg(p.active_bg).flex().items_center().justify_center().child(icon_svg(
                    "plus",
                    18.0 * p.m.zoom,
                    p.accent,
                )))
                .child(t(loc, "home.shelf_add")),
        )
        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "home.shelf_add_title")))
        .child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "home.shelf_add_sub")));

    let skeletons = SHELF_SKELETONS.iter().map(|&(title_w, artist_w)| {
        div()
            .w(p.px(190.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(p.px(8.0))
            .child(skeleton_box(p).w_full().h(p.px(190.0)).rounded(p.r(14.0)))
            .child(skeleton_bar_pct(title_w, 12.0, p))
            .child(skeleton_bar_pct(artist_w, 10.0, p))
            .into_any_element()
    });

    div().w_full().mt(p.px(14.0)).flex().items_start().gap(p.px(16.0)).child(add_tile).child(skeleton_fade_row(skeletons, 16.0, p)).into_any_element()
}
