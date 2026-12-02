//! Titlebar volume: a round button that springs open into a slider pill on hover,
//! and briefly "peeks" open with a glow when the volume changes from elsewhere.
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba,
    StatefulInteractiveElement, Styled, canvas, div, fill, point, prelude::*, px, size,
};
use std::time::{Duration, Instant};

const BTN: f32 = 28.0;
const EXTRA_W: f32 = 132.0;
const PEEK: Duration = Duration::from_millis(1400);
const LEAVE_GRACE: Duration = Duration::from_millis(280);
const FLASH_SECS: f32 = 0.7;
/// Keeps the pill open briefly after a wheel step so it can't collapse under the pointer mid-scroll.

#[derive(Default, Clone, Copy)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    /// Semi-implicit Euler in fixed substeps; returns true while still moving.
    fn step(&mut self, target: f32, dt: f32, stiffness: f32, damping: f32) -> bool {
        let n = (dt / 0.004).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += (stiffness * (target - self.x) - damping * self.v) * h;
            self.x += self.v * h;
        }
        let moving = (target - self.x).abs() > 1e-3 || self.v.abs() > 1e-3;
        if !moving {
            *self = Spring { x: target, v: 0.0 };
        }
        moving
    }
}

pub struct VolumeMorph {
    open: Spring,
    vol: Spring,
    pub hovered: bool,
    pub dragging: bool,
    left_at: Option<Instant>,
    peek_until: Option<Instant>,
    flash_at: Option<Instant>,
    last_target: Option<u8>,
    last_step: Instant,
}

impl Default for VolumeMorph {
    fn default() -> Self {
        Self {
            open: Spring::default(),
            vol: Spring::default(),
            hovered: false,
            dragging: false,
            left_at: None,
            peek_until: None,
            flash_at: None,
            last_target: None,
            last_step: Instant::now(),
        }
    }
}

impl VolumeMorph {
    /// Advances the springs toward `target_vol` (0..=100); returns true while a frame is still needed.
    pub fn step(&mut self, target_vol: u8) -> bool {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_step).as_secs_f32().min(0.05);
        self.last_step = now;
        match self.last_target {
            None => self.vol.x = f32::from(target_vol) / 100.0,
            Some(prev) if prev != target_vol && !self.hovered && !self.dragging => {
                // Changed from outside (keyboard, remote, media keys): peek open + flash.
                self.peek_until = Some(now + PEEK);
                self.flash_at = Some(now);
            }
            _ => {}
        }
        self.last_target = Some(target_vol);
        if self.peek_until.is_some_and(|t| now >= t) {
            self.peek_until = None;
        }
        if self.left_at.is_some_and(|t| now.duration_since(t) >= LEAVE_GRACE) {
            self.left_at = None;
        }
        if self.flash_at.is_some_and(|t| now.duration_since(t).as_secs_f32() >= FLASH_SECS) {
            self.flash_at = None;
        }

        let want_open = self.hovered || self.dragging || self.peek_until.is_some() || self.left_at.is_some();
        let target = f32::from(target_vol) / 100.0;
        // Slightly under-damped open spring gives the elastic "morph" overshoot.
        let a = self.open.step(if want_open { 1.0 } else { 0.0 }, dt, 260.0, 21.0);
        let b = if self.dragging {
            self.vol = Spring { x: target, v: 0.0 };
            false
        } else {
            self.vol.step(target, dt, 320.0, 34.0)
        };
        a || b || self.peek_until.is_some() || self.left_at.is_some() || self.flash_at.is_some()
    }

    fn flash(&self) -> f32 {
        self.flash_at.map_or(0.0, |t| (1.0 - t.elapsed().as_secs_f32() / FLASH_SECS).clamp(0.0, 1.0).powi(2))
    }
}

impl OrbisApp {
    fn set_volume_at_x(&mut self, x: Pixels) {
        if let Some(b) = self.vol_bounds
            && b.size.width > px(0.0)
        {
            let ratio = (x - b.origin.x) / b.size.width;
            if ratio.is_finite() {
                let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u8;
                if pct != self.session.volume || self.session.muted {
                    self.set_volume(pct);
                }
            }
        }
    }

    pub(crate) fn drag_volume_at(&mut self, x: Pixels) {
        self.set_volume_at_x(x);
    }
}

pub fn render_volume_morph(app: &OrbisApp, eff_vol: u8, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let m = &app.vol_ui;
    let o = m.open.x.max(0.0);
    let oc = o.min(1.0);
    let flash = m.flash();
    let active = if m.dragging { 1.0 } else { 0.0 };
    let disp = m.vol.x.clamp(0.0, 1.0);
    let icon = if eff_vol == 0 {
        "volume-x"
    } else if eff_vol < 50 {
        "volume-1"
    } else {
        "volume-2"
    };
    let glow = (0.35 * flash + 0.22 * active).max(0.0);
    let entity = cx.entity().downgrade();
    // Pressed (clicking or dragging): brightest fill and a solid accent border.
    let (pressed_bg, pressed_border) = (Rgba { a: 0.26, ..p.accent }, p.accent);

    div()
        .id("vol-morph")
        .relative()
        .h(p.px(BTN))
        .w(p.px(BTN + EXTRA_W * o))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .overflow_hidden()
        .flex()
        .items_center()
        .map(|el| {
            if m.dragging {
                el.bg(pressed_bg).border(p.bw()).border_color(pressed_border)
            } else {
                el.bg(Rgba { a: p.active_glass.a * oc, ..p.active_glass })
                    .border(p.bw())
                    .border_color(Rgba { a: (0.35 * oc + 0.6 * flash).min(1.0), ..p.accent })
            }
        })
        .active(move |s| s.bg(pressed_bg).border_color(pressed_border))
        .when(glow > 0.01, |el| {
            el.shadow(vec![BoxShadow {
                color: Rgba { a: glow, ..p.accent }.into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(14.0),
                spread_radius: px(1.0),
            }])
        })
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.vol_ui.hovered = *hovered;
            this.vol_ui.left_at = (!*hovered).then(Instant::now);
            cx.notify();
        }))
        .child(
            div()
                .id("titlebar-mute")
                .icon_tip(crate::i18n::t(app.session.locale, if eff_vol == 0 { "tip.unmute" } else { "tip.mute" }), p)
                .size(p.px(BTN - 2.0))
                .flex_shrink_0()
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(icon, 15.0 * p.m.zoom, if oc > 0.5 { p.accent } else { p.subtle }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_mute();
                    cx.notify();
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .h_full()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .pl(p.px(2.0))
                .pr(p.px(10.0))
                .opacity(((oc - 0.25) / 0.75).clamp(0.0, 1.0))
                .child(
                    div()
                        .id("vol-hitbox")
                        .flex_1()
                        .min_w(p.px(0.0))
                        .h(p.px(22.0))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                this.vol_ui.dragging = true;
                                this.set_volume_at_x(ev.position.x);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    let _ = entity.update(cx, |app, _| app.vol_bounds = Some(bounds));
                                },
                                move |bounds: Bounds<Pixels>, _, window, _| {
                                    let w = f32::from(bounds.size.width);
                                    let x = f32::from(bounds.origin.x);
                                    let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                                    let th = 3.0 + 1.5 * active;
                                    let fw = w * disp;
                                    let bar = |x0: f32, bw: f32, c: Rgba| {
                                        fill(Bounds { origin: point(px(x0), px(cy - th / 2.0)), size: size(px(bw), px(th)) }, c).corner_radii(p.px(th / 2.0))
                                    };
                                    window.paint_quad(bar(x, w, p.vol_track));
                                    window.paint_quad(bar(x, fw, p.accent));
                                    let dot = |r: f32, c: Rgba| {
                                        fill(Bounds { origin: point(px(x + fw - r), px(cy - r)), size: size(px(r * 2.0), px(r * 2.0)) }, c)
                                            .corner_radii(p.px(r))
                                    };
                                    let halo = 0.18 + 0.3 * active.max(flash);
                                    window.paint_quad(dot((7.0 + 4.0 * active) * oc, Rgba { a: halo, ..p.accent }));
                                    window.paint_quad(dot((4.5 + 1.0 * active) * oc, p.accent));
                                },
                            )
                            .size_full(),
                        ),
                )
                .child(
                    div()
                        .w(p.px(24.0))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .text_size(p.text(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if flash > 0.05 || m.dragging { p.accent } else { p.subtle })
                        .child(format!("{}", (disp * 100.0).round() as u8)),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_on_target() {
        let mut s = Spring::default();
        for _ in 0..200 {
            s.step(1.0, 1.0 / 60.0, 260.0, 21.0);
        }
        assert_eq!(s.x, 1.0);
    }

    #[test]
    fn external_change_peeks_open_but_hover_edit_does_not() {
        let mut m = VolumeMorph::default();
        m.step(40);
        assert!(m.peek_until.is_none());
        m.step(55);
        assert!(m.peek_until.is_some() && m.flash_at.is_some());
        let mut h = VolumeMorph { hovered: true, ..Default::default() };
        h.step(40);
        h.step(55);
        assert!(h.peek_until.is_none());
    }
}
