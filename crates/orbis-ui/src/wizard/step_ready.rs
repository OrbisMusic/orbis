use super::avatar_view::render_avatar_badge;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::UserProfile;

pub(super) fn render_ready_step(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let loc = app.session.locale;
    let name = if app.wizard.name_buf.trim().is_empty() { t(loc, "wizard.ready.default_name") } else { app.wizard.name_buf.trim() };
    let preview = UserProfile {
        id: app.user_profile.id.clone(),
        display_name: app.wizard.name_buf.clone(),
        avatar: app.wizard.avatar.clone(),
        onboarding_completed: true,
        updated_at_unix: app.user_profile.updated_at_unix,
    };
    let track_count = app.pages.facets().map_or(0, |f| f.total);

    let pill_row = |ico: &'static str, label: String| {
        div()
            .px(p.px(14.0))
            .py(p.px(10.0))
            .rounded(p.r(12.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(icon_svg(ico, 15.0 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(13.0)).text_color(p.ink).child(label))
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(18.0))
                .child(div().p(p.px(4.0)).rounded(p.r(999.0)).border(p.px(2.0)).border_color(p.accent).child(render_avatar_badge(&preview, 68.0, p)))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(4.0))
                        .child(div().text_size(p.text(26.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(tf(
                            loc,
                            "wizard.ready.title",
                            &[("name", name)],
                        )))
                        .child(div().text_size(p.text(14.0)).text_color(p.muted).child(t(loc, "wizard.ready.subtitle"))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(pill_row(
                    "palette",
                    format!(
                        "{} · {}",
                        app.session.theme.name(),
                        if app.session.color_mode.is_light() { t(loc, "settings.light") } else { t(loc, "settings.dark") }
                    ),
                ))
                .child(pill_row("volume-2", format!("{} · {}%", app.audio.current_target().name, app.session.volume)))
                .child(pill_row("music-2", tf(loc, "wizard.ready.tracks_summary", &[("n", &track_count.to_string())]))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(12.0))
                .pt(p.px(4.0))
                .child(
                    div()
                        .id("wiz-enter-app")
                        .h(p.px(46.0))
                        .px(p.px(22.0))
                        .rounded(p.r(12.0))
                        .bg(p.accent)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .child(icon_svg("check-check", 16.0 * p.m.zoom, p.accent_ink))
                        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::BOLD).text_color(p.accent_ink).child(t(loc, "wizard.ready.enter")))
                        .on_click(cx.listener(|this, _, _, cx| this.finish_wizard(None, cx))),
                )
                .child(
                    div()
                        .id("wiz-enter-radio")
                        .h(p.px(46.0))
                        .px(p.px(18.0))
                        .rounded(p.r(12.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("radio", 16.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "home.radio_cta")))
                        .on_click(cx.listener(|this, _, _, cx| this.finish_wizard(Some(ActiveNav::LiveRadio), cx))),
                ),
        )
        .into_any_element()
}
