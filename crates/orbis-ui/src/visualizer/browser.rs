use super::{VisualizerState, preset_label};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, Styled, div};

/// Rows shown at most; a refined search finds the rest without painting thousands of rows.
const BROWSE_MAX_ROWS: usize = 200;

/// The preset list under the group cards: search, play (locks it on screen), favourite.
pub(super) fn render_browser(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>) -> Option<AnyElement> {
    use crate::album_card::{FilterControlSpec, render_filter_control};
    use crate::assets::icon_svg;
    use crate::i18n::t;
    use crate::tooltip::IconTip;
    use gpui::{FontWeight, StatefulInteractiveElement, prelude::FluentBuilder};

    let group = app.visualizer.browse?;
    let loc = app.session.locale;
    let st = &app.visualizer;
    let q = st.filter.to_lowercase();
    let current = app.viz_current();
    let locked = app.session.visualizer_locked.as_deref();
    let favs = &app.session.visualizer_favorites;
    let matches: Vec<&String> = st.browse_list.iter().filter(|r| q.is_empty() || preset_label(r).to_lowercase().contains(&q)).collect();
    let total = matches.len();
    let title = if group == VisualizerState::FAVORITES { t(loc, "viz.favorites").to_string() } else { group.to_string() };

    let rows = matches
        .into_iter()
        .take(BROWSE_MAX_ROWS)
        .enumerate()
        .map(|(i, rel)| {
            let on_screen = current.as_deref() == Some(rel.as_str());
            let is_locked = locked == Some(rel.as_str());
            let fav = favs.contains(rel);
            let (play_rel, fav_rel) = (rel.clone(), rel.clone());
            div()
                .id(("viz-row", i))
                .w_full()
                .h(p.px(34.0))
                .px(p.px(8.0))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .bg(if on_screen { p.active_bg } else { gpui::rgba(0x00000000) })
                .hover(|s| s.bg(p.active_glass))
                .cursor_pointer()
                .child(
                    div()
                        .size(p.px(24.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if on_screen { p.accent } else { p.badge_bg })
                        .child(icon_svg(if is_locked { "lock" } else { "play-fill" }, 11.0 * p.m.zoom, if on_screen { p.primary_ink } else { p.accent })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .truncate()
                        .text_size(p.text(12.4))
                        .font_weight(if on_screen { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(if on_screen { p.accent } else { p.ink })
                        .child(preset_label(rel).to_string()),
                )
                .when(group == VisualizerState::FAVORITES, |el| {
                    el.child(div().flex_shrink_0().text_size(p.text(10.6)).text_color(p.subtle).child(rel.split('/').next().unwrap_or("").to_string()))
                })
                .child(
                    div()
                        .id(("viz-row-fav", i))
                        .icon_tip(t(loc, "viz.favorite"), p)
                        .size(p.px(26.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if fav { "heart-fill" } else { "heart" }, 13.0 * p.m.zoom, if fav { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.viz_toggle_favorite(&fav_rel);
                            this.invalidate_each(Dirty::settings(), cx);
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viz_play(play_rel.clone());
                    this.invalidate_each([Dirty::settings_page(), Dirty::Layer(LayerKind::VizOverlay), Dirty::player_right(), Dirty::Toast], cx);
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();

    let empty_key = if st.browse_list.is_empty() {
        if group == VisualizerState::FAVORITES { Some("viz.no_favorites") } else { Some("viz.loading") }
    } else if total == 0 {
        Some("viz.no_match")
    } else {
        None
    };

    Some(
        div()
            .w_full()
            .rounded(p.r(12.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(p.px(12.0))
                    .py(p.px(10.0))
                    .border_b(p.bw())
                    .border_color(p.row_border)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(p.px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(p.px(8.0))
                            .child(div().text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(title))
                            .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(format!("{total} {}", t(loc, "viz.presets")))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .child(render_filter_control(
                                app,
                                FilterControlSpec {
                                    id_prefix: "viz",
                                    placeholder_key: "viz.filter_placeholder",
                                    active: st.filter_active,
                                    query: &st.filter,
                                    on_activate: |a| a.visualizer.filter_active = true,
                                    on_clear: |a| a.visualizer.clear_filter(),
                                },
                                p,
                                cx,
                            ))
                            .child(
                                div()
                                    .id("viz-browse-close")
                                    .icon_tip(t(loc, "tip.close"), p)
                                    .size(p.px(28.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("x", 13.0 * p.m.zoom, p.subtle))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.viz_browse(group, cx);
                                        this.invalidate_each(Dirty::settings(), cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("viz-browse-list")
                    .max_h(p.px(360.0))
                    .overflow_y_scroll()
                    .p(p.px(6.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(1.0))
                    .children(rows)
                    .when_some(empty_key, |el, k| {
                        el.child(div().py(p.px(18.0)).flex().justify_center().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, k)))
                    })
                    .when(total > BROWSE_MAX_ROWS, |el| {
                        el.child(div().py(p.px(10.0)).flex().justify_center().text_size(p.text(11.4)).text_color(p.subtle).child(format!(
                            "+{} · {}",
                            total - BROWSE_MAX_ROWS,
                            t(loc, "viz.refine")
                        )))
                    }),
            )
            .into_any_element(),
    )
}
