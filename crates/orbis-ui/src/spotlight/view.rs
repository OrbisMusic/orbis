mod strip;

use super::{ROW_H, STRIP_DELAY_MS, STRIP_HOLD, STRIP_SLIDE_MS, SpotlightState, VISIBLE_ROWS};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{
    Animation, AnimationExt, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window, div, ease_out_quint, prelude::FluentBuilder, px,
};
use std::time::Duration;
use strip::render_strip;

pub struct SpotlightView {
    app: Entity<OrbisApp>,
    focus: FocusHandle,
    /// ⌘ is down: each hit shows its ⌘1…⌘9 shortcut.
    cmd_held: bool,
    scroll: gpui::ScrollHandle,
    /// Selection last scrolled into view (arrow keys move it past the visible rows).
    shown_sel: usize,
}

impl SpotlightView {
    pub(super) fn new(app: Entity<OrbisApp>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        // The card draws its own shadow; AppKit's would outline the whole transparent frame.
        crate::desktop_widgets::window_ctl::drop_shadow(window);
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        // Clicking anywhere else closes it, as Spotlight does.
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.app.update(cx, |a, cx| a.close_spotlight(cx));
            }
        })
        .detach();
        // However the window goes away (⌘W too), the query must stop being the active text field.
        let me = window.window_handle().window_id();
        cx.on_release(move |this, cx| {
            this.app.update(cx, |a, cx| {
                if a.spotlight.window.is_some_and(|h| h.window_id() == me) {
                    a.spotlight = SpotlightState::default();
                    cx.notify();
                }
            });
        })
        .detach();
        Self { app, focus, cmd_held: false, scroll: gpui::ScrollHandle::new(), shown_sel: 0 }
    }
}

impl Render for SpotlightView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let handle = self.app.clone();
        let cmd_held = self.cmd_held;
        let app = self.app.read(cx);
        let p = app.render_palette();
        let loc = app.session.locale;
        let s = &app.spotlight;
        if s.sel != self.shown_sel {
            self.shown_sel = s.sel;
            self.scroll.scroll_to_item(s.sel);
        }
        crate::text_field::sync_field(Some(&s.query));

        let input = div()
            .h(px(60.0))
            .px(px(20.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(icon_svg("orbit", 24.0, p.accent))
            .child(crate::text_field::field_text(&s.query, t(loc, "spotlight.placeholder"), true, 22.0, p).text_size(px(20.0)))
            // Route the macOS input method (Vietnamese Telex/VNI…) to the query.
            .child({
                let (focus, entity) = (self.focus.clone(), handle.clone());
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .size_0()
            });

        let rows: Vec<_> = s
            .hits
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let tr = app.track_by_id(id)?;
                let (h, id) = (handle.clone(), id.clone());
                Some(
                    div()
                        .id(SharedString::from(format!("spot-{i}")))
                        .h(px(ROW_H))
                        .flex_shrink_0()
                        .px(px(12.0))
                        .mx(px(8.0))
                        .rounded(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .cursor_pointer()
                        .when(i == s.sel, |el| el.bg(Rgba { a: 0.18, ..p.accent }))
                        .hover(|el| el.bg(Rgba { a: 0.10, ..p.accent }))
                        .child(div().size(px(36.0)).flex_shrink_0().child(crate::cover::render_track_cover(tr, px(6.0))))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(div().w_full().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                                .child(div().w_full().text_size(px(12.0)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                        )
                        .when(cmd_held, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(6.0))
                                    .bg(p.badge_bg)
                                    .border_1()
                                    .border_color(p.badge_border)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.subtle)
                                    .child(format!("⌘{}", i + 1)),
                            )
                        })
                        .on_click(move |_, _, cx| {
                            h.update(cx, |a, cx| {
                                a.spotlight.sel = i;
                                a.start_track_from_shelf(&id);
                                cx.notify();
                            })
                        }),
                )
            })
            .collect();
        let no_hits = rows.is_empty() && s.searched;

        let panel = div()
            .w_full()
            .rounded(px(16.0))
            .bg(p.modal)
            .border_1()
            .border_color(p.edge)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(input)
            .when(!rows.is_empty() || no_hits, |el| el.child(div().h(px(1.0)).bg(p.hairline)))
            // Scrolls past VISIBLE_ROWS; a plain overflow div draws no scrollbar.
            .when(!rows.is_empty(), |el| {
                el.child(
                    div()
                        .id("spot-list")
                        .max_h(px(ROW_H * VISIBLE_ROWS + 16.0))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .children(rows),
                )
            })
            .when(no_hits, |el| el.child(div().px(px(20.0)).py(px(14.0)).text_size(px(13.0)).text_color(p.muted).child(t(loc, "spotlight.empty"))));

        let strip = render_strip(app, &handle, p, loc);

        div()
            .id("spotlight-root")
            .track_focus(&self.focus)
            .key_context("Spotlight")
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| {
                this.cmd_held = ev.modifiers.platform;
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.app.update(cx, |a, cx| a.spotlight_key(ev, cx))))
            .size_full()
            .p(px(16.0))
            .font_family(app.engine_ui.theme_metrics.ui_font.clone())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| handle.update(cx, |a, cx| a.close_spotlight(cx)))
            .child(
                // Reversed so the panel paints last: the strip slides down from underneath it once Spotlight is up.
                div()
                    .id("spotlight-card")
                    .flex()
                    .flex_col_reverse()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when_some(strip, |el, s| {
                        el.child(s.with_animation(
                            "spot-strip-in",
                            Animation::new(Duration::from_millis(STRIP_DELAY_MS + STRIP_SLIDE_MS)),
                            // Stays tucked in for STRIP_DELAY_MS, then slides.
                            |el, t| {
                                let k = ease_out_quint()(((t - STRIP_HOLD) / (1.0 - STRIP_HOLD)).clamp(0.0, 1.0));
                                el.mt(px(-1.0 - 47.0 * (1.0 - k))).opacity(k)
                            },
                        ))
                    })
                    .child(panel),
            )
    }
}
