use super::super::state::ListenLaterFilterKind;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item, menu_sep};
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::ListenLaterKind;

pub fn render_listen_later_toolbar(app: &OrbisApp, total: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.listen_later_view;

    let kind_n = |k: ListenLaterKind| app.session.listen_later.iter().filter(|i| i.kind == k).count();
    let kind_pill = |id: &'static str, label: &'static str, kind: ListenLaterFilterKind, badge: Option<usize>, cx: &mut Context<'_, OrbisApp>| {
        let active = st.kind_filter == kind;
        div()
            .id(id)
            .h(p.px(27.0))
            .px(p.px(11.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border(p.bw())
            .border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .hover(|s| s.text_color(p.ink))
            .child(
                div()
                    .text_size(p.text(12.2))
                    .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(if active { p.ink } else { p.muted })
                    .child(label),
            )
            .when_some(badge, |el, n| el.child(div().text_size(p.text(10.8)).text_color(if active { p.accent } else { p.muted }).child(n.to_string())))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.listen_later_view.kind_filter = kind;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::ListenLater)), cx);
            }))
    };

    let filter_w = (app.layout.content_w - 220.0).clamp(140.0, 210.0);
    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("later-filter-box")
            .w(p.px(filter_w))
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(if st.filter_active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if st.filter_active { p.accent } else { p.muted }))
            .child(crate::text_field::field_text(&st.filter, t(loc, "later.filter_placeholder"), st.filter_active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id("later-filter-clear")
                    .icon_tip(t(loc, "tip.clear_filter"), p)
                    .size(p.px(18.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.listen_later_view.clear_filter();
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::ListenLater)), cx);
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::ListenLater)), cx);
            }))
            .into_any_element()
    } else {
        div()
            .id("later-filter-btn")
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .text_size(p.text(12.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.listen_later_view.close_menus();
                this.listen_later_view.filter_active = true;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::ListenLater)), cx);
            }))
            .into_any_element()
    };

    let menu_open = st.header_menu_open;
    let menu_btn = div()
        .relative()
        .child(menu_btn("later-menu-btn", 30.0, false, menu_open, p, cx, |this| this.listen_later_view.header_menu_open = true).icon_tip(t(loc, "tip.more"), p))
        .when(menu_open, |el| {
            let pop = menu_card("later-header-popover", p, cx)
                .child(menu_item("later-m-play", "play-fill", t(loc, "hero.play"), false, p, |this, _| this.play_all_listen_later(false), cx))
                .child(menu_item("later-m-shuf", "shuffle", t(loc, "genres.shuffle"), false, p, |this, _| this.play_all_listen_later(true), cx))
                .child(menu_item(
                    "later-m-q",
                    "list-music",
                    t(loc, "tracks.add_all_queue"),
                    false,
                    p,
                    |this, _| {
                        this.enqueue_all_listen_later();
                        this.listen_later_view.close_menus();
                    },
                    cx,
                ))
                .child(menu_item("later-m-pl", "plus", t(loc, "later.save_playlist"), false, p, |this, _| this.save_listen_later_as_playlist(), cx))
                .child(menu_sep(p))
                .child(menu_item(
                    "later-m-clear",
                    "trash-2",
                    t(loc, "later.clear_all"),
                    true,
                    p,
                    |this, _| {
                        this.listen_later_view.close_menus();
                        this.modal = Some(ModalKind::Confirm(ConfirmAction::ClearListenLater))
                    },
                    cx,
                ));
            el.child(anchored_menu(30.0, pop, p))
        });

    div()
        .w_full()
        .mb(p.px(18.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(div().flex().flex_wrap().items_center().gap(p.px(10.0)).when(total > 0, |el| {
            el.child(
                div()
                    .p(p.px(2.5))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(2.0))
                    .child(kind_pill("later-k-all", t(loc, "genres.scope_all"), ListenLaterFilterKind::All, None, cx))
                    .child(kind_pill("later-k-tr", t(loc, "nav.tracks"), ListenLaterFilterKind::Track, Some(kind_n(ListenLaterKind::Track)), cx))
                    .child(kind_pill("later-k-alb", t(loc, "nav.albums"), ListenLaterFilterKind::Album, Some(kind_n(ListenLaterKind::Album)), cx))
                    .child(kind_pill("later-k-art", t(loc, "later.kind_artists"), ListenLaterFilterKind::Artist, Some(kind_n(ListenLaterKind::Artist)), cx)),
            )
        }))
        .child(div().flex().items_center().gap(p.px(6.0)).child(filter_el).child(menu_btn))
        .into_any_element()
}
