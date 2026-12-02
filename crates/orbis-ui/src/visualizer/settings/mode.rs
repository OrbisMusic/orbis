use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::settings::{segment_btn, segment_group};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::visualizer::preset_label;
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

pub(super) fn mode_ctrl(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let favs_n = app.session.visualizer_favorites.len();
    let fav_only = app.session.visualizer_favorites_only;
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .when_some(app.session.visualizer_locked.clone(), |el, rel| {
            el.child(
                div()
                    .id("set-viz-locked")
                    .icon_tip(t(loc, "viz.unlock"), p)
                    .h(p.px(28.0))
                    .max_w(p.px(220.0))
                    .pl(p.px(9.0))
                    .pr(p.px(7.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("lock", 12.0 * p.m.zoom, p.accent))
                    .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(11.8)).text_color(p.accent).child(preset_label(&rel).to_string()))
                    .child(icon_svg("x", 11.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viz_toggle_lock();
                        this.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
                    })),
            )
        })
        .child(segment_group(
            vec![
                segment_btn(
                    "set-viz-rot-all",
                    t(loc, "viz.rot_all"),
                    !fav_only,
                    p,
                    |a, _| {
                        a.session.visualizer_favorites_only = false;
                        a.persist();
                    },
                    cx,
                ),
                segment_btn(
                    "set-viz-rot-fav",
                    format!("{} ({favs_n})", t(loc, "viz.rot_fav")),
                    fav_only,
                    p,
                    |a, _| {
                        a.session.visualizer_favorites_only = true;
                        a.persist();
                    },
                    cx,
                ),
            ],
            p,
        ))
        .into_any_element()
}
