use super::state::{MINI_DRAWER_HEIGHT, MiniDrawer};
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::output_picker::device_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use orbis_types::{AudioTargetInfo, format_clock};

pub fn render_mini_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let drawer = app.mini_player.drawer;
    let queue_len = app.session.queue.len();
    let slot = app.session.slot.min(queue_len.saturating_sub(1));
    let up_next = queue_len.saturating_sub(slot + 1);
    let rate_khz = format!("{:.1}k", f64::from(app.audio.device_rate) / 1000.0);

    let tab = |id: &'static str, ico: &'static str, label: &'static str, meta: String, active: bool, target: MiniDrawer, cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .h(px(24.0)).px(px(8.0)).rounded(px(999.0))
            .bg(if active { p.active_glass } else { rgba(0x00000000) })
            .border_1().border_color(if active { p.badge_border } else { rgba(0x00000000) })
            .flex().items_center().gap(px(5.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 11.5, if active { p.accent } else { p.muted }))
            .child(div().text_size(px(11.0)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(if active { p.ink } else { p.subtle }).child(label))
            .child(div().text_size(px(9.8)).text_color(if active { p.accent } else { p.muted }).child(meta))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_mini_drawer_tab(target);
                cx.notify();
            }))
    };

    let body = match drawer {
        MiniDrawer::Queue => render_queue_drawer(app, slot, p, cx),
        MiniDrawer::Output => render_output_drawer(app, p, cx),
        MiniDrawer::None => div().into_any_element(),
    };

    div()
        .id("mini-drawer")
        .w_full().h(px(MINI_DRAWER_HEIGHT)).flex_shrink_0()
        .bg(p.canvas).border_t_1().border_color(p.edge)
        .flex().flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(36.0)).px(px(12.0)).flex_shrink_0()
                .border_b_1().border_color(p.row_border)
                .flex().items_center().justify_between()
                .child(
                    div().flex().items_center().gap(px(4.0))
                        .child(tab("mini-tab-queue", "list-music", t(loc, "upnext.title"), up_next.to_string(), drawer == MiniDrawer::Queue, MiniDrawer::Queue, cx))
                        .child(tab("mini-tab-output", device_icon(&app.audio.device_name), t(loc, "mini.output"), rate_khz, drawer == MiniDrawer::Output, MiniDrawer::Output, cx)),
                )
                .child(
                    div()
                        .id("mini-drawer-close")
                        .size(px(22.0)).rounded(px(999.0))
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 12.0, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_mini_drawer();
                            cx.notify();
                        })),
                ),
        )
        .child(body)
        .into_any_element()
}

fn render_queue_drawer(app: &OrbisApp, slot: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mut rows: Vec<AnyElement> = Vec::new();
    for idx in (slot + 1)..app.session.queue.len() {
        let Some(tr) = app.track_by_id(&app.session.queue[idx]) else { continue };
        rows.push(
            div()
                .id(SharedString::from(format!("mini-q-row-{idx}")))
                .w_full().h(px(42.0)).px(px(8.0)).rounded(px(8.0))
                .flex().items_center().gap(px(9.0)).cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(
                    div()
                        .size(px(30.0)).rounded(px(6.0)).overflow_hidden().bg(p.card).flex_shrink_0()
                        .child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 14.0, 6.0)),
                )
                .child(
                    div().flex_1().min_w(px(0.0)).flex().flex_col()
                        .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                        .child(div().text_size(px(10.5)).text_color(p.muted).truncate().child(tr.artist.clone())),
                )
                .child(div().flex_shrink_0().text_size(px(10.2)).text_color(p.muted).child(format_clock(tr.duration)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if idx < this.session.queue.len() {
                        this.session.slot = idx;
                        this.load_current(true, 0.0);
                        cx.notify();
                    }
                }))
                .into_any_element(),
        );
    }

    if rows.is_empty() {
        let has_queue = !app.session.queue.is_empty();
        return div()
            .flex_1().px(px(16.0)).flex().flex_col().items_center().justify_center().gap(px(8.0))
            .child(div().text_size(px(11.8)).text_color(p.muted).child(t(loc, "upnext.empty")))
            .when(has_queue, |el| {
                el.child(
                    div()
                        .id("mini-q-restart")
                        .h(px(26.0)).px(px(11.0)).rounded(px(999.0))
                        .bg(p.badge_bg).border_1().border_color(p.badge_border)
                        .flex().items_center().gap(px(5.0)).cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("repeat", 11.5, p.accent))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "mini.replay_queue")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.slot = 0;
                            this.load_current(true, 0.0);
                            cx.notify();
                        })),
                )
            })
            .into_any_element();
    }

    div()
        .id("mini-queue-scroll")
        .flex_1().min_h(px(0.0)).overflow_y_scroll()
        .px(px(8.0)).py(px(6.0)).flex().flex_col().gap(px(2.0))
        .children(rows)
        .into_any_element()
}

fn render_output_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let rows: Vec<AnyElement> = app
        .mini_player
        .output_devices
        .iter()
        .enumerate()
        .map(|(i, d)| render_output_row(i, d, d.name.eq_ignore_ascii_case(&app.audio.device_name), p, cx))
        .collect();

    div()
        .id("mini-output-scroll")
        .flex_1().min_h(px(0.0)).overflow_y_scroll()
        .px(px(8.0)).py(px(6.0)).flex().flex_col().gap(px(3.0))
        .children(rows)
        .into_any_element()
}

fn render_output_row(idx: usize, dev: &AudioTargetInfo, active: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let dev_name = dev.name.clone();
    let khz = format!("{:.1} kHz", f64::from(dev.nominal_rate) / 1000.0);
    let meta = if dev.dop_capable { format!("{khz} · DoP") } else if dev.integer_mode { format!("{khz} · INT") } else { format!("{khz} · CoreAudio") };
    let active_border = Rgba { a: 0.45, ..p.accent };
    let icon_bg = if active { Rgba { a: 0.24, ..p.accent } } else { p.card };

    div()
        .id(SharedString::from(format!("mini-out-{idx}")))
        .w_full().h(px(42.0)).px(px(8.0)).rounded(px(8.0))
        .bg(if active { p.active_glass } else { rgba(0x00000000) })
        .border_1().border_color(if active { active_border } else { rgba(0x00000000) })
        .flex().items_center().gap(px(9.0)).cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(div().size(px(26.0)).rounded(px(7.0)).flex_shrink_0().bg(icon_bg).flex().items_center().justify_center().child(icon_svg(device_icon(&dev.name), 13.5, if active { p.accent } else { p.subtle })))
        .child(
            div().flex_1().min_w(px(0.0)).flex().flex_col()
                .child(div().text_size(px(12.0)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(if active { p.ink } else { p.nav_ink }).truncate().child(dev.name.clone()))
                .child(div().text_size(px(10.0)).text_color(p.muted).truncate().child(meta)),
        )
        .when(active, |el| el.child(icon_svg("check", 13.5, p.accent)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_output_device(&dev_name);
            this.mini_player.output_devices = this.audio.list_targets();
            cx.notify();
        }))
        .into_any_element()
}
