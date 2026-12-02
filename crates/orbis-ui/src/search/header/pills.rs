use super::super::state::{SearchScope, SearchViewState, SourceFilter};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::Div;
use gpui::{Context, FontWeight, InteractiveElement, ParentElement, Rgba, Stateful, StatefulInteractiveElement, Styled, div, rgba};
use orbis_types::LocaleId;

pub(super) fn scope_pill(p: Palette, id: &'static str, label: String, active: bool, target: SearchScope, cx: &mut Context<'_, OrbisApp>) -> Stateful<Div> {
    div()
        .id(id)
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(if active { p.primary_btn } else { p.card })
        .border(p.bw())
        .border_color(if active { p.primary_btn } else { p.edge })
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|s| if active { s.opacity(0.92) } else { s.border_color(p.accent).bg(p.active_glass) })
        .text_size(p.text(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { p.primary_ink } else { p.subtle })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.search_view.scope = target;
            if target != SearchScope::Offline && !this.search_view.query.trim().is_empty() && this.search_view.online_items.is_empty() {
                this.on_search_query_changed(true, cx);
            }
            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
        }))
}

pub(super) fn src_pill(
    p: Palette,
    st: &SearchViewState,
    id: &'static str,
    label: &'static str,
    target: SourceFilter,
    cx: &mut Context<'_, OrbisApp>,
) -> Stateful<Div> {
    let active = st.source == target;
    div()
        .id(id)
        .h(p.px(28.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .bg(if active { p.badge_bg } else { rgba(0x00000000) })
        .border(p.bw())
        .border_color(if active { p.badge_border } else { p.edge })
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .text_size(p.text(11.4))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active { p.accent } else { p.muted })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.search_view.source != target {
                this.search_view.source = target;
                this.on_search_query_changed(true, cx);
                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
            }
        }))
}

pub(super) fn lossless_btn(p: Palette, st: &SearchViewState, loc: LocaleId, cx: &mut Context<'_, OrbisApp>) -> Stateful<Div> {
    div()
        .id("search-lossless-toggle")
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .bg(if st.lossless_only { Rgba { a: 0.22, ..p.accent } } else { rgba(0x00000000) })
        .border(p.bw())
        .border_color(if st.lossless_only { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(icon_svg("disc-3", 12.0 * p.m.zoom, if st.lossless_only { p.accent } else { p.muted }))
        .child(
            div()
                .text_size(p.text(11.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if st.lossless_only { p.accent } else { p.subtle })
                .child(t(loc, "search.lossless_only")),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.search_view.lossless_only = !this.search_view.lossless_only;
            this.on_search_query_changed(true, cx);
            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
        }))
}
