mod cockpit;
mod empty;
mod mod_override;
mod ops;
mod state;
mod titlebar;
mod widgets;
mod window_ctl;

pub use mod_override::{MiniView, resolve_mini_view};
pub use state::{MINI_HEIGHT, MINI_WIDTH, MiniPlayerState};
pub use window_ctl::set_traffic_lights_visible;

use crate::cover::cover_palette;
use crate::state::OrbisApp;
use crate::theme::Palette;
use cockpit::render_mini_cockpit;
use empty::render_empty_mini;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba, ScrollWheelEvent,
    Styled, div, linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::format_clock;
use std::time::Instant;
use widgets::{render_mini_titlebar, render_progress_filament};

pub fn render_mini_player(
    app: &OrbisApp,
    p: Palette,
    now: Instant,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    if let Some(custom) = mod_override::render_mini_override(app, p, cx) {
        return custom;
    }
    let cur = app.current_track().cloned();
    let is_light = app.session.color_mode.is_light();
    let hud_label = if app.wave_dragging {
        cur.as_ref().map(|tr| {
            format!(
                "{} / {}",
                format_clock(app.session.elapsed),
                format_clock(tr.duration)
            )
        })
    } else {
        app.mini_player.active_hud(now).map(str::to_string)
    };
    let aura_col = cur.as_ref().map(|tr| {
        let (c1, _, _) = cover_palette(&tr.id);
        Rgba {
            a: if is_light { 0.14 } else { 0.26 },
            ..rgb(c1)
        }
    });
    let progress = cur
        .as_ref()
        .map(|tr| (app.session.elapsed / tr.duration.max(0.1)).clamp(0.0, 1.0) as f32)
        .unwrap_or(0.0);
    let top_rim = if is_light {
        rgba(0xffffffb0)
    } else {
        rgba(0xffffff18)
    };

    div()
        .id("orbis-mini-shell")
        .relative()
        .size_full()
        .bg(p.rail_glass)
        .text_color(p.ink)
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
            this.handle_mini_scroll(ev);
            cx.notify();
        }))
        .when_some(aura_col, |el, glow| {
            el.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(p.px(220.0))
                    .bg(linear_gradient(
                        105.0,
                        linear_color_stop(glow, 0.0),
                        linear_color_stop(Rgba { a: 0.0, ..glow }, 1.0),
                    )),
            )
        })
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(p.px(1.0))
                .bg(top_rim),
        )
        .child(render_mini_titlebar(app, hud_label, p, cx))
        .child(match cur.as_ref() {
            Some(tr) => render_mini_cockpit(app, tr, p, cx),
            None => render_empty_mini(app, p, cx),
        })
        .when(cur.is_some(), |el| {
            el.child(render_progress_filament(
                progress,
                app.wave_dragging,
                is_light,
                p,
                cx,
            ))
        })
        .into_any_element()
}
