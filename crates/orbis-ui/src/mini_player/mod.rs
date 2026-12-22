mod actions;
mod boombox;
mod faceplate;
mod head;
mod lcd;
pub(crate) mod page;
mod state;
#[cfg(test)]
mod tests;
mod widgets;
mod window_ctl;

pub(crate) use boombox::cone_push;
pub use state::{Look, MINI_HEIGHT, MINI_WIDTH, MiniPlayerState};
pub use window_ctl::{WindowFrame, resize_main_window, set_traffic_lights_visible};

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use faceplate::{render_base_strip, render_fx_row, render_transport_row};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, ScrollWheelEvent, StatefulInteractiveElement, Styled,
    div, linear_color_stop, linear_gradient, rgb,
};
use lcd::{render_info_column, render_lcd};
use orbis_types::format_clock;
use std::time::Instant;
use widgets::{render_mini_titlebar, render_volume_knob};

pub fn render_mini_player(app: &OrbisApp, p: Palette, now: Instant, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    match app.mini_player.look {
        Look::Steel => {}
        Look::Head => return head::render(app, p, now, cx),
        _ => return boombox::render(app, p, now, cx),
    }
    let cur = app.current_track().cloned();
    let hud_label = if app.wave_dragging {
        cur.as_ref().map(|tr| format!("{} / {}", format_clock(app.session.elapsed), format_clock(tr.duration)))
    } else {
        app.mini_player.active_hud(now).map(str::to_string)
    };
    let ink = lcd_ink(p.accent);

    div()
        .id("orbis-mini-shell")
        .relative()
        .size_full()
        .bg(rgb(0x000000))
        .text_color(ink)
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, _, cx| {
            this.handle_mini_scroll(ev);
            this.invalidate(Dirty::Volume, cx);
        }))
        .child(render_mini_titlebar(app, hud_label, p, cx))
        .child(
            div()
                .w_full()
                .h(p.px(DISPLAY_H))
                .flex_shrink_0()
                .flex()
                .bg(linear_gradient(180.0, linear_color_stop(rgb(0x05070a), 0.0), linear_color_stop(rgb(0x000000), 1.0)))
                .child(div().flex_1().min_w(p.px(0.0)).pl(p.px(14.0)).pr(p.px(8.0)).py(p.px(6.0)).child(match cur.as_ref() {
                    Some(tr) => render_lcd(app, tr, p, cx),
                    None => render_empty_mini(app, p, cx),
                }))
                .child(div().w(p.px(KNOB_GAP_W)).flex_shrink_0())
                .child(render_info_column(cur.as_ref(), &app.mini_player.size_label, p, cx)),
        )
        .child(render_transport_row(app, p, cx))
        .child(render_fx_row(app, p, cx))
        .child(render_base_strip(p))
        .child(render_volume_knob(app, p, cx))
        .into_any_element()
}

pub(crate) const TITLE_H: f32 = 24.0;
const DISPLAY_H: f32 = 78.0;
pub(super) const ROW_H: f32 = 25.0;
pub(super) const INFO_W: f32 = 100.0;
const KNOB_GAP_W: f32 = 128.0;

/// LCD text/wave colour: the theme accent lifted toward white so it reads on the black screen.
pub(super) fn lcd_ink(a: Rgba) -> Rgba {
    Rgba { r: a.r + (1.0 - a.r) * 0.35, g: a.g + (1.0 - a.g) * 0.35, b: a.b + (1.0 - a.b) * 0.35, a: 1.0 }
}

fn render_empty_mini(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // The library size comes from the facets read; until it lands the empty screen offers to leave.
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let has_tracks = app.pages.facets().is_some_and(|f| f.total > 0);
    let ink = lcd_ink(p.accent);
    div()
        .id("mini-empty-cta")
        .size_full()
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(if has_tracks { "play-fill" } else { "orbit" }, 18.0 * p.m.zoom, ink))
        .child(
            div()
                .text_size(p.text(17.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .child(t(loc, if has_tracks { "queue.play_library" } else { "mini.nothing_playing" })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if has_tracks {
                let library = orbis_types::library_query::LibraryQuery { sort: orbis_types::library_query::QuerySort::Index, ..Default::default() };
                this.start_query_queue(library, None, false, "Your Shelf");
                this.invalidate(Dirty::Queue, cx);
            } else {
                this.toggle_mini_player(cx);
                this.invalidate(Dirty::All, cx);
            }
        }))
        .into_any_element()
}
