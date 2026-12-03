pub mod avatar_view;
mod canvas;
pub mod state;
mod step_audio;
mod step_library;
pub mod step_profile;
mod step_ready;
mod step_welcome;

pub use state::{WizardState, WizardStep};

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, WindowControlArea, div,
    prelude::*,
};
use orbis_types::StoreWrite;

impl OrbisApp {
    pub fn save_user_profile(&mut self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.user_profile.updated_at_unix = now;
        self.store_write(StoreWrite::UserProfile(self.user_profile.clone()), |_, _| {});
    }

    pub fn open_wizard_reopened(&mut self, cx: &mut Context<'_, Self>) {
        self.wizard = WizardState::from_profile(&self.user_profile, true);
        self.wizard.reopened = true;
        self.wizard.touch();
        self.invalidate(Dirty::All, cx);
    }

    pub(crate) fn go_wizard_step(&mut self, step: WizardStep, cx: &mut Context<'_, Self>) {
        self.wizard.step = step;
        self.wizard.name_focused = step == WizardStep::Profile;
        self.wizard.touch();
        if step == WizardStep::Audio && self.output_picker.devices.is_empty() {
            self.audio.list_targets(|app, list, cx| {
                app.output_picker.devices = list;
                app.invalidate(Dirty::All, cx);
            });
        }
        self.invalidate(Dirty::All, cx);
    }

    pub(crate) fn finish_wizard(&mut self, nav: Option<ActiveNav>, cx: &mut Context<'_, Self>) {
        self.user_profile.display_name = self.wizard.name_buf.trim().to_string();
        self.user_profile.avatar = self.wizard.avatar.clone();
        self.user_profile.onboarding_completed = true;
        self.save_user_profile();
        self.persist();
        self.wizard.active = false;
        self.wizard.reopened = false;
        self.wizard.name_focused = false;
        if let Some(target) = nav {
            self.open_sidebar_page(target);
        }
        self.invalidate(Dirty::All, cx);
    }
}

pub fn render_wizard(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let step = app.wizard.step;

    let body = match step {
        WizardStep::Welcome => step_welcome::render_welcome_step(app, p, cx),
        WizardStep::Profile => step_profile::render_profile_step(app, p, cx),
        WizardStep::Audio => step_audio::render_audio_step(app, p, cx),
        WizardStep::Library => step_library::render_library_step(app, p, cx),
        WizardStep::Ready => step_ready::render_ready_step(app, p, cx),
    };

    let top_bar = div()
        .w_full()
        .h(p.px(44.0))
        .pl(p.px(84.0))
        .pr(p.px(20.0))
        .flex()
        .items_center()
        .justify_end()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |ev, window, _| {
            if ev.click_count >= 2 {
                window.zoom_window();
            }
        })
        .when(app.wizard.reopened, |el| {
            el.child(
                div()
                    .id("wiz-close")
                    .size(p.px(30.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("x", 14.0 * p.m.zoom, p.ink))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.wizard.active = false;
                        this.wizard.reopened = false;
                        this.wizard.name_focused = false;
                        this.invalidate(Dirty::All, cx);
                    })),
            )
        });

    let footer = div()
        .w_full()
        .pt(p.px(14.0))
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .child(match step.prev() {
            Some(prev) => div()
                .id("wiz-prev")
                .h(p.px(40.0))
                .px(p.px(16.0))
                .rounded(p.r(10.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.ink))
                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "wizard.back")))
                .on_click(cx.listener(move |this, _, _, cx| this.go_wizard_step(prev, cx)))
                .into_any_element(),
            None => div().into_any_element(),
        })
        .child(match step.next() {
            Some(next) => div()
                .id("wiz-next")
                .h(p.px(40.0))
                .px(p.px(20.0))
                .rounded(p.r(10.0))
                .bg(p.accent)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent_ink).child(t(loc, "wizard.next")))
                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, p.accent_ink))
                .on_click(cx.listener(move |this, _, _, cx| this.go_wizard_step(next, cx)))
                .into_any_element(),
            None => div().into_any_element(),
        });

    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(canvas::render_orbital_canvas(app.wizard.anim_t, step.index(), p))
        .child(top_bar)
        .child(
            div().flex_1().w_full().px(p.px(28.0)).pb(p.px(28.0)).flex().flex_col().items_center().justify_center().child(
                div()
                    .w_full()
                    .max_w(p.px(740.0))
                    .p(p.px(28.0))
                    .rounded(p.r(24.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .shadow_lg()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(p.px(22.0))
                    .child(body)
                    .child(footer),
            ),
        )
        .into_any_element()
}
