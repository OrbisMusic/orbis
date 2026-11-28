//! Materializes `orbis-shell` `UiNodeSpec` trees into native GPUI elements.

use crate::cover::render_cover_fill;
use crate::native_slots::{render_native_slot, render_waveform};
use crate::peq_canvas::render_peq_canvas;
use crate::shell_input::render_input;
use crate::shell_style::{apply_anims, apply_style};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{
    render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas,
};
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Transformation, div, px, radians, svg,
};
use orbis_shell::{UiNodeKind, UiNodeSpec};
use orbis_types::MeterTapSnapshot;
use serde_json::json;
use std::path::PathBuf;

/// Shared inputs for materializing one mounted mod tree.
pub struct MatCtx<'a> {
    pub app: &'a OrbisApp,
    pub p: Palette,
    pub meter: &'a MeterTapSnapshot,
    pub key: &'a str,
}

/// Renders `node` (and children) as GPUI elements; events dispatch back into `ShellRuntime`.
pub fn materialize_ui_node(
    c: &MatCtx,
    node: &UiNodeSpec,
    path: &str,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (p, colors) = (c.p, &c.app.shell.workspace.theme.colors);
    let id = SharedString::from(match &node.id {
        Some(id) => format!("{}#{id}", c.key),
        None => format!("{}/{path}", c.key),
    });
    let mut el = apply_style(div().id(id.clone()), &node.style, colors, p);
    if let Some(h) = node.style.hover.as_deref() {
        el = el.hover(|s| apply_style(s, h, colors, p));
    }
    let (text_frame, rotation) = apply_anims(&mut el, &node.anims, c.app.shell.elapsed_ms(), p);
    el = wire_events(el, node, c.key, cx);
    if path == "0" {
        let key = c.key.to_string();
        el = el.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, _| {
                this.shell.focused_mod = Some(key.clone());
            }),
        );
    }
    let leaf: Option<AnyElement> = match &node.kind {
        UiNodeKind::Div => None,
        UiNodeKind::VFlex => {
            el = el.flex().flex_col();
            None
        }
        UiNodeKind::HFlex => {
            el = el.flex().flex_row();
            None
        }
        UiNodeKind::Text { value } => Some(text_frame.unwrap_or(value.clone()).into_any_element()),
        UiNodeKind::Svg { path } => {
            let mut icon = svg().path(SharedString::from(path.clone())).size_full();
            if let Some(col) = node.style.text_color.as_deref() {
                icon = icon.text_color(crate::shell_style::color(col, colors).unwrap_or(p.ink));
            }
            if let Some(deg) = rotation {
                icon = icon.with_transformation(Transformation::rotate(radians(deg.to_radians())));
            }
            Some(icon.into_any_element())
        }
        UiNodeKind::Image { path, .. } => {
            // Same radius the node's box gets in apply_style; the box itself can't clip children round.
            let radius = if node.style.rounded_full == Some(true) { px(9999.0) } else { p.px(node.style.rounded.unwrap_or(0.0)) };
            Some(crate::cover::render_cover_image(PathBuf::from(path), radius))
        }
        UiNodeKind::Input {
            state_id,
            placeholder,
            value,
        } => {
            let (next, leaf) = render_input(
                el,
                c,
                state_id,
                placeholder,
                value,
                node.events.key_down,
                cx,
            );
            el = next;
            Some(leaf)
        }
        UiNodeKind::Button { label } => {
            el = el.cursor(CursorStyle::PointingHand);
            label.clone().map(|l| {
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(l)
                    .into_any_element()
            })
        }
        UiNodeKind::ScrollArea { handle_id, axis } => {
            let key = format!("{}:{}", c.key, handle_id.as_deref().unwrap_or(path));
            el = el.track_scroll(&c.app.shell.scroll_handle(&key));
            el = if axis.as_deref() == Some("x") {
                el.overflow_x_scroll()
            } else {
                el.overflow_y_scroll()
            };
            None
        }
        UiNodeKind::VirtualList {
            handle_id,
            item_height,
            ..
        } => {
            let key = format!("{}:{}", c.key, handle_id.as_deref().unwrap_or(path));
            let h = p.px(*item_height);
            el = el.flex().flex_col().overflow_y_scroll();
            el = el.track_scroll(&c.app.shell.scroll_handle(&key));
            let rows = node.children.iter().enumerate().map(|(i, ch)| {
                div().h(h).flex_shrink_0().child(materialize_ui_node(
                    c,
                    ch,
                    &format!("{path}.{i}"),
                    cx,
                ))
            });
            return el.children(rows.collect::<Vec<_>>()).into_any_element();
        }
        UiNodeKind::NativeSlot { slot } => render_native_slot(c.app, *slot, p, c.meter, cx),
        UiNodeKind::VuMeter { label, style } => Some(match style.as_deref() {
            Some("lcd" | "retro") => render_retro_lcd_strip(c.app, c.meter, p),
            _ => render_analog_vu_card(label.as_deref().unwrap_or("VU"), c.meter, p),
        }),
        UiNodeKind::Spectrum { bins } => Some(render_spectrum_canvas(
            c.meter.clone(),
            usize::from(bins.unwrap_or(48).max(4)),
            p,
        )),
        UiNodeKind::Waveform { .. } => Some(render_waveform(c.app, p, cx)),
        UiNodeKind::CoverArt { track_id, radius } => Some(render_cover(c, track_id, *radius)),
        UiNodeKind::PeqCanvas { .. } => Some(render_peq_canvas(
            &c.app.session.dsp.bands,
            c.app.engine_ui.peq_selected_band,
            c.app.audio.device_rate,
            p,
            cx,
        )),
        UiNodeKind::ErrorCard { title, detail } => Some(render_error_card(title, detail, p)),
    };
    let children: Vec<AnyElement> = node
        .children
        .iter()
        .enumerate()
        .map(|(i, ch)| materialize_ui_node(c, ch, &format!("{path}.{i}"), cx))
        .collect();
    el.children(leaf).children(children).into_any_element()
}

fn wire_events(
    mut el: gpui::Stateful<gpui::Div>,
    node: &UiNodeSpec,
    key: &str,
    cx: &mut Context<OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let ev = &node.events;
    if let Some(id) = ev.click {
        let key = key.to_string();
        el = el.on_click(cx.listener(move |this, _, _, cx| {
            this.shell_dispatch(&key, id, json!({}), cx);
            cx.notify();
        }));
    }
    if let Some(id) = ev.mouse_down {
        let key = key.to_string();
        let listener = cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            let pos = json!({ "x": f32::from(e.position.x), "y": f32::from(e.position.y) });
            this.shell_dispatch(&key, id, pos, cx);
            cx.notify();
        });
        el = el.on_mouse_down(MouseButton::Left, listener);
    }
    if let Some(id) = ev.hover {
        let key = key.to_string();
        el = el.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            this.shell_dispatch(&key, id, json!({ "hovered": *hovered }), cx);
            cx.notify();
        }));
    }
    if let Some(id) = ev.scroll_wheel {
        let key = key.to_string();
        el = el.on_scroll_wheel(cx.listener(move |this, e: &ScrollWheelEvent, _, cx| {
            let d = e.delta.pixel_delta(gpui::px(16.0));
            let delta = json!({ "dx": f32::from(d.x), "dy": f32::from(d.y) });
            this.shell_dispatch(&key, id, delta, cx);
            cx.notify();
        }));
    }
    // key_down / window_mouse_* / size_change are window-level: see `shell_input`.
    el
}

fn render_cover(c: &MatCtx, track_id: &Option<String>, radius: Option<f32>) -> AnyElement {
    let track = match track_id {
        Some(id) => c.app.track_index.get(id).and_then(|&i| c.app.tracks.get(i)),
        None => c.app.current_track(),
    };
    let r = c.p.r(radius.unwrap_or(8.0));
    match track {
        Some(t) => render_cover_fill(t.cover_path.as_deref(), &t.id, 28.0, r),
        None => render_cover_fill(None, "orbis", 28.0, r),
    }
}

/// Native isolation card shown when a mod fails or trips its runtime budget.
pub fn render_error_card(title: &str, detail: &str, p: Palette) -> AnyElement {
    div()
        .p(p.px(12.0))
        .rounded(p.r(10.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.danger)
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .child(
            div()
                .text_size(p.text(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.danger)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(p.text(11.0))
                .text_color(p.muted)
                .child(detail.to_string()),
        )
        .into_any_element()
}
