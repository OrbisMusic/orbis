use crate::album_logic::AlbumSort;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::view_controls::render_sort_select;
use gpui::{Context, Div, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, rgba};

pub(super) fn render_shelf_header(app: &OrbisApp, count_str: &str, offset: usize, max_offset: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Div {
    let loc = app.session.locale;
    div()
        .mb(p.px(14.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(div().text_size(p.text(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "shelf.title")))
                .child(div().text_size(p.text(12.5)).text_color(p.muted).child(tf(loc, "shelf.albums_count", &[("n", count_str)]))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(render_sort_select(
                    "shelf-sort",
                    app.shelf_sort,
                    AlbumSort::next,
                    AlbumSort::label_key,
                    |a, v| {
                        a.shelf_sort = v;
                        a.shelf_offset = 0;
                    },
                    29.0,
                    app,
                    p,
                    cx,
                ))
                .child(
                    div()
                        .id("shelf-prev")
                        .icon_tip(t(loc, "tip.previous"), p)
                        .size(p.px(29.0))
                        .rounded(p.r(999.0))
                        .bg(rgba(0x00000000))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .opacity(if offset == 0 { 0.38 } else { 1.0 })
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.step_shelf(-1, max_offset) {
                                this.invalidate_each(
                                    [
                                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Shelf)),
                                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                                    ],
                                    cx,
                                );
                            }
                        })),
                )
                .child(
                    div()
                        .id("shelf-next")
                        .icon_tip(t(loc, "tip.next"), p)
                        .size(p.px(29.0))
                        .rounded(p.r(999.0))
                        .bg(rgba(0x00000000))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .opacity(if offset >= max_offset { 0.38 } else { 1.0 })
                        .child(icon_svg("chevron-right", 14.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.step_shelf(1, max_offset) {
                                this.invalidate_each(
                                    [
                                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Shelf)),
                                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                                    ],
                                    cx,
                                );
                            }
                        })),
                ),
        )
}
