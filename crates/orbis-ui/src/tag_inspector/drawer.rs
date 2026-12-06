use super::InspectorTab;
use super::artwork_tab::render_artwork_tab;
use super::drawer_chrome::{render_drawer_banners, render_drawer_footer, render_drawer_header, render_preview_diffs};
use super::extended_tab::render_extended_tab;
use super::online_tab::render_online_tab;
use super::tags_tab::render_tags_tab;
use super::tools_tab::render_tools_tab;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point, px,
};

const DRAWER_COMPACT_W: f32 = 396.0;
const DRAWER_EXPANDED_W: f32 = 640.0;

pub fn render_tag_inspector_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let st = &app.engine_ui.tag_inspector;
    let t_anim = if st.open && st.anim_started_at.is_none() { 1.0 } else { st.progress };
    if !st.open && t_anim < 0.002 {
        return None;
    }
    let loc = app.session.locale;
    let layout = app.layout;
    let width = if st.expanded { DRAWER_EXPANDED_W } else { DRAWER_COMPACT_W }.min((layout.content_w - 24.0).max(320.0));
    let tab_dirty = match st.tab {
        InspectorTab::Tags => st.has_dirty_edits() || st.art.staged.is_some(),
        InspectorTab::Extended => st.ext.has_dirty(),
        InspectorTab::Artwork => st.art.staged.is_some(),
        InspectorTab::Tools => st.tools.has_dirty(),
        InspectorTab::Online => false,
    };
    let can_apply = tab_dirty && st.active_job.is_none() && st.summary.as_ref().is_some_and(|s| s.writable_count > 0);
    let can_preview = tab_dirty && !st.preview_busy && st.target.is_some();

    let tab_btn = |id: &'static str, lbl: &'static str, tab: InspectorTab| {
        let active = st.tab == tab;
        div()
            .id(id)
            .px(p.px(10.0))
            .py(p.px(5.0))
            .rounded(p.r(999.0))
            .bg(if active { p.active_glass } else { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } })
            .cursor_pointer()
            .text_size(p.text(11.4))
            .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if active { p.accent } else { p.subtle })
            .child(lbl)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine_ui.tag_inspector.tab = tab;
                this.engine_ui.tag_inspector.focus = None;
                this.engine_ui.tag_inspector.preview = None;
                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }))
    };
    let tabs = div()
        .px(p.px(12.0))
        .py(p.px(7.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .gap(p.px(4.0))
        .child(tab_btn("tab-tags", t(loc, "tags.tab_tags"), InspectorTab::Tags))
        .child(tab_btn("tab-ext", t(loc, "tags.tab_extended"), InspectorTab::Extended))
        .child(tab_btn("tab-art", t(loc, "tags.tab_artwork"), InspectorTab::Artwork))
        .child(tab_btn("tab-tools", t(loc, "tags.tab_tools"), InspectorTab::Tools))
        .child(tab_btn("tab-onl", t(loc, "tags.tab_online"), InspectorTab::Online));

    let body = if st.loading {
        div().flex_1().flex().items_center().justify_center().text_size(p.text(12.5)).text_color(p.muted).child(t(loc, "tags.loading")).into_any_element()
    } else if st.target.is_none() {
        div()
            .flex_1()
            .px(p.px(20.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(p.text(12.8))
            .text_color(p.muted)
            .child(t(loc, "tags.empty_selection"))
            .into_any_element()
    } else {
        let tab_body = match st.tab {
            InspectorTab::Tags => render_tags_tab(app, p, cx),
            InspectorTab::Extended => render_extended_tab(app, p, cx),
            InspectorTab::Artwork => render_artwork_tab(app, p, cx),
            InspectorTab::Tools => render_tools_tab(app, p, cx),
            InspectorTab::Online => render_online_tab(app, p, cx),
        };
        div()
            .id("tag-insp-scroll")
            .flex_1()
            .min_h(p.px(0.0))
            .overflow_y_scroll()
            .px(p.px(16.0))
            .py(p.px(12.0))
            .child(tab_body)
            .children(render_preview_diffs(st, loc, p))
            .into_any_element()
    };

    let shadow: gpui::Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.28 * t_anim }.into();
    let alpha = ((t_anim - 0.08) / 0.92).clamp(0.0, 1.0);
    Some(
        div()
            .id("tag-inspector-drawer")
            .occlude()
            .absolute()
            .top_0()
            .right(p.px(-(width * (1.0 - t_anim))))
            .bottom(p.px(layout.player_h))
            .w(p.px(width))
            .bg(p.rail)
            .border_l(p.bw())
            .border_color(p.badge_border)
            .opacity(alpha)
            .shadow(vec![gpui::BoxShadow { color: shadow, offset: point(px(-6.0), px(0.0)), blur_radius: px(22.0 * t_anim), spread_radius: px(-2.0) }])
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(render_drawer_header(st, loc, p, cx))
            .child(tabs)
            .children(render_drawer_banners(st, loc, p, cx))
            .child(body)
            .child(render_drawer_footer(st, can_preview, can_apply, loc, p, cx))
            .into_any_element(),
    )
}
