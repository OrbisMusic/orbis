use super::avatar_view::{PRESET_SPECS, pick_and_save_avatar, render_avatar_badge};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::text_field::field_text;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::{AvatarKind, UserProfile};

pub fn render_profile_fields(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let preview = UserProfile {
        id: app.user_profile.id.clone(),
        display_name: app.wizard.name_buf.clone(),
        avatar: app.wizard.avatar.clone(),
        onboarding_completed: app.user_profile.onboarding_completed,
        updated_at_unix: app.user_profile.updated_at_unix,
    };

    let presets = PRESET_SPECS.iter().enumerate().map(|(i, &(ico, hex))| {
        let idx = i as u8;
        let active = app.wizard.avatar == AvatarKind::Preset(idx);
        div()
            .id(("wiz-av-preset", i))
            .size(p.px(44.0))
            .rounded(p.r(999.0))
            .bg(gpui::rgb(hex))
            .border(p.px(if active { 2.5 } else { 1.0 }))
            .border_color(if active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(icon_svg(ico, 20.0 * p.m.zoom, gpui::rgb(0xFFFFFF)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.wizard.touch();
                this.wizard.avatar = AvatarKind::Preset(idx);
                this.invalidate(Dirty::All, cx);
            }))
    });

    let initials_active = app.wizard.avatar == AvatarKind::Initials;
    let initials_btn = div()
        .id("wiz-av-initials")
        .size(p.px(44.0))
        .rounded(p.r(999.0))
        .bg(p.active_glass)
        .border(p.px(if initials_active { 2.5 } else { 1.0 }))
        .border_color(if initials_active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .text_size(p.text(16.0))
        .font_weight(FontWeight::BOLD)
        .text_color(p.accent)
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(preview.initial_char())
        .on_click(cx.listener(|this, _, _, cx| {
            this.wizard.touch();
            this.wizard.avatar = AvatarKind::Initials;
            this.invalidate(Dirty::All, cx);
        }));

    let custom_btn = div()
        .id("wiz-av-photo")
        .h(p.px(44.0))
        .px(p.px(14.0))
        .rounded(p.r(12.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if matches!(app.wizard.avatar, AvatarKind::CustomFile(_)) { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("upload", 15.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "wizard.profile.choose_photo")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.wizard.touch();
            pick_and_save_avatar(cx, t(this.session.locale, "wizard.profile.choose_photo"));
        }));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(20.0))
                .child(div().p(p.px(5.0)).rounded(p.r(999.0)).border(p.px(2.0)).border_color(p.accent).child(render_avatar_badge(&preview, 84.0, p)))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(8.0))
                        .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.profile.name_label")))
                        .child(
                            div()
                                .id("wiz-name-input")
                                .w_full()
                                .h(p.px(44.0))
                                .px(p.px(14.0))
                                .rounded(p.r(12.0))
                                .bg(p.canvas)
                                .border(p.bw())
                                .border_color(if app.wizard.name_focused { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .text_size(p.text(15.0))
                                .font_weight(FontWeight::MEDIUM)
                                .cursor_text()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.wizard.touch();
                                        this.wizard.name_focused = true;
                                        this.invalidate(Dirty::All, cx);
                                    }),
                                )
                                .child(field_text(&app.wizard.name_buf, t(loc, "wizard.profile.name_placeholder"), app.wizard.name_focused, 18.0, p)),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.profile.avatar_label")))
                .child(div().flex().flex_wrap().items_center().gap(p.px(10.0)).child(initials_btn).children(presets).child(custom_btn)),
        )
        .into_any_element()
}

pub(super) fn render_profile_step(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(26.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "wizard.profile.title")))
                .child(div().text_size(p.text(14.0)).line_height(p.px(21.0)).text_color(p.muted).child(t(loc, "wizard.profile.subtitle"))),
        )
        .child(render_profile_fields(app, p, cx))
        .into_any_element()
}
