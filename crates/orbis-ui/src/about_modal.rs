use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_mcp::updater::UpdateStatus;
use orbis_types::{APP_VERSION, CHANGELOG_MD, parse_changelog_entries};

pub fn render_about_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let status = &app.engine_ui.update_status;

    let (status_txt, can_install, busy) = match status {
        // Idle = never checked / offline: no claim, just the check button.
        UpdateStatus::Idle => (String::new(), false, false),
        UpdateStatus::UpToDate => (tf(loc, "update.up_to_date", &[("version", APP_VERSION)]), false, false),
        UpdateStatus::Checking => (t(loc, "update.checking").into(), false, true),
        UpdateStatus::Available(info) => (tf(loc, "update.available_badge", &[("version", &info.version)]), true, false),
        UpdateStatus::Downloading(v) => (tf(loc, "update.downloading", &[("version", v)]), false, true),
        UpdateStatus::InstalledRelaunch(msg) => (msg.clone(), false, false),
        UpdateStatus::Error(err) => (err.clone(), false, false),
    };

    let primary_btn = if can_install {
        div()
            .id("about-install-update")
            .h(p.px(34.0))
            .px(p.px(14.0))
            .rounded(p.r(999.0))
            .bg(p.primary_btn)
            .text_color(p.primary_ink)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .text_size(p.text(12.2))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon_svg("download", 13.0 * p.m.zoom, p.primary_ink))
            .child(t(loc, "update.install_btn"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.install_available_update(cx);
                this.invalidate_each(
                    [
                        crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal),
                        crate::region_views::Dirty::Toast,
                        crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Titlebar),
                    ],
                    cx,
                );
            }))
    } else {
        div()
            .id("about-check-update")
            .h(p.px(34.0))
            .px(p.px(14.0))
            .rounded(p.r(999.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .when(!busy, |s| s.hover(|h| h.border_color(p.accent).bg(p.active_glass)))
            .text_size(p.text(12.2))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.ink)
            .child(icon_svg("download", 13.0 * p.m.zoom, p.accent))
            .child(t(loc, if busy { "update.checking_short" } else { "update.check_btn" }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.check_for_updates(true, cx);
                this.invalidate_each([crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Toast], cx);
            }))
    };

    let header_card = div()
        .w_full()
        .p(p.px(16.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(14.0))
                .flex_1()
                .min_w(p.px(0.0))
                .child(
                    div()
                        .size(p.px(52.0))
                        .rounded(p.r(14.0))
                        .bg(Rgba { a: 0.14, ..p.accent })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("orbit", 30.0 * p.m.zoom, p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(3.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(div().text_size(p.text(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child("Orbis Music"))
                                .child(
                                    div()
                                        .px(p.px(8.0))
                                        .py(p.px(2.0))
                                        .rounded(p.r(999.0))
                                        .bg(p.badge_bg)
                                        .border(p.bw())
                                        .border_color(p.badge_border)
                                        .text_size(p.text(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.accent)
                                        .child(format!("v{APP_VERSION}")),
                                ),
                        )
                        .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(t(loc, "settings.about_engine")))
                        .when(!status_txt.is_empty(), |el| {
                            el.child(div().text_size(p.text(11.6)).text_color(if can_install { p.accent } else { p.subtle }).truncate().child(status_txt))
                        }),
                ),
        )
        .child(primary_btn);

    let releases: Vec<AnyElement> = parse_changelog_entries(CHANGELOG_MD)
        .into_iter()
        .take(5)
        .enumerate()
        .map(|(i, entry)| {
            div()
                .id(("cl-entry", i))
                .w_full()
                .p(p.px(14.0))
                .rounded(p.r(12.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(p.text(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("v{}", entry.version)))
                        .child(div().text_size(p.text(11.2)).text_color(p.muted).child(entry.date)),
                )
                .child(crate::markdown::render_markdown(&entry.body, p))
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(header_card)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "about.changelog_heading")))
                .children(releases),
        )
        .into_any_element();

    (t(loc, "about.modal_title").into(), body)
}
