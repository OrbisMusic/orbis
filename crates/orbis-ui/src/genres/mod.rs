mod mosaic;

use crate::assets::icon_svg;
use crate::genre_detail::render_genre_detail;
use crate::i18n::{t, tf};
use crate::library_logic::group_genres;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, rgba,
};
use mosaic::render_genres_mosaic;

pub fn render_genres_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    if let Some(selected) = app.selected_genre.as_deref() {
        let all_groups = group_genres(&app.tracks, app.genre_sort, true);
        if let Some(group) = all_groups
            .iter()
            .find(|g| g.name.eq_ignore_ascii_case(selected))
        {
            return render_genre_detail(app, group, p, cx);
        }
    }
    let groups = group_genres(&app.tracks, app.genre_sort, !app.genre_only_library);
    render_genres_mosaic(app, &groups, p, cx)
}

fn scope_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    only_lib: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(p.text(12.2))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active { p.ink } else { p.muted })
        .bg(if active {
            p.active_glass
        } else {
            rgba(0x00000000)
        })
        .border(p.bw())
        .border_color(if active {
            p.badge_border
        } else {
            rgba(0x00000000)
        })
        .hover(|s| s.text_color(p.ink))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.genre_only_library = only_lib;
            cx.notify();
        }))
        .into_any_element()
}

pub(super) fn render_genres_header(
    app: &OrbisApp,
    sort_key: &'static str,
    count_str: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let scope_bar = div()
        .p(p.px(2.5))
        .rounded(p.r(999.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(2.0))
        .child(scope_pill(
            "genres-scope-all",
            t(loc, "genres.scope_all"),
            !app.genre_only_library,
            false,
            p,
            cx,
        ))
        .child(scope_pill(
            "genres-scope-lib",
            t(loc, "genres.scope_library"),
            app.genre_only_library,
            true,
            p,
            cx,
        ));

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(20.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "genres.title")),
                )
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent)
                        .child("."),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(scope_bar)
                .child(
                    div()
                        .id("genres-sort-btn")
                        .h(p.px(30.0))
                        .px(p.px(10.0))
                        .rounded(p.r(8.0))
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(t(loc, sort_key))
                        .child(icon_svg("chevron-down", 13.5 * z, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.genre_sort = this.genre_sort.toggle();
                            cx.notify();
                        })),
                )
                .child(div().text_size(p.text(12.2)).text_color(p.muted).child(tf(
                    loc,
                    "genres.count",
                    &[("n", count_str)],
                ))),
        )
        .into_any_element()
}
