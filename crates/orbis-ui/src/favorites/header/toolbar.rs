use super::super::state::FavoritesTab;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};

pub fn render_favorites_toolbar(app: &OrbisApp, counts: (usize, usize, usize), p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let (tr_n, alb_n, mix_n) = counts;

    let tab_btn = |id: &'static str, label: &'static str, badge: Option<usize>, tab: FavoritesTab, cx: &mut Context<'_, OrbisApp>| {
        let active = st.tab == tab;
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
                this.favorites_view.tab = tab;
                this.favorites_view.clear_filter();
                this.favorites_view.table.close_popovers();
                this.favorites_view.table.active_search = None;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
            }))
    };

    let filter_w = (app.layout.content_w - 40.0).clamp(140.0, 224.0);
    let filter_el = if st.filter_active || !st.filter.is_empty() {
        div()
            .id("favs-filter-box")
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
            .child(crate::text_field::field_text(&st.filter, t(loc, "favs.filter_placeholder"), st.filter_active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id("favs-filter-clear")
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
                        this.favorites_view.clear_filter();
                        this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.favorites_view.filter_active = true;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
            }))
            .into_any_element()
    } else {
        div()
            .id("favs-filter-btn")
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .text_size(p.text(12.8))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.favorites_view.filter_active = true;
                this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Favorites)), cx);
            }))
            .into_any_element()
    };

    div()
        .w_full()
        .mb(p.px(18.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .p(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(2.0))
                .child(tab_btn("fav-tab-all", t(loc, "favs.tab_all"), None, FavoritesTab::All, cx))
                .child(tab_btn("fav-tab-tracks", t(loc, "nav.tracks"), Some(tr_n), FavoritesTab::Tracks, cx))
                .child(tab_btn("fav-tab-albums", t(loc, "nav.albums"), Some(alb_n), FavoritesTab::Albums, cx))
                .child(tab_btn("fav-tab-mixes", t(loc, "favs.tab_mixes"), Some(mix_n), FavoritesTab::Mixes, cx)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(8.0))
                // Tracks sort and search in the table header, like the Tracks page.
                .when(matches!(st.tab, FavoritesTab::Albums | FavoritesTab::Mixes), |el| el.child(filter_el)),
        )
        .into_any_element()
}
