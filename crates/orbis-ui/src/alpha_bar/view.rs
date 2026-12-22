use super::context::{AlphaJump, alpha_context, jump_to_slot};
use super::dock_weight;
use crate::library_view::after_render;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, ParentElement, Rgba, ScrollHandle,
    StatefulInteractiveElement, Styled, canvas, div, prelude::*,
};
use orbis_types::alpha::{ALPHA_BUCKETS, bucket_at_slot};

fn blend_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

pub(crate) fn render_alpha_bar(app: &OrbisApp, scroll: &ScrollHandle, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let ctx = alpha_context(app, scroll, p)?;
    let target = ctx.target.clone();
    after_render(cx, move |pages, cx| pages.want_alpha_index(target, cx));

    let entity = cx.entity();
    let scroll_watch = scroll.clone();
    let scroll_track = app.alpha_bar.scroll_track.clone();
    let scroll_key = ctx.scroll_key;
    let grid_window = ctx.grid_window.clone();
    let rendered_top = ctx.grid_top;
    let detector = canvas(
        move |_, window, _| {
            let y = f32::from(scroll_watch.offset().y);
            let prev = scroll_track.get();
            let scrolled = prev != Some((scroll_key, y)) && prev.is_some_and(|(k, py)| k == scroll_key && (py - y).abs() > 0.5);
            if prev != Some((scroll_key, y)) {
                scroll_track.set(Some((scroll_key, y)));
            }
            let top_moved = (grid_window.get().0 - rendered_top).abs() > 0.5;
            if scrolled || top_moved {
                let entity = entity.clone();
                window.on_next_frame(move |_, cx| {
                    entity.update(cx, |app, cx| {
                        if scrolled {
                            app.bump_alpha_bar(cx);
                        } else {
                            app.invalidate(Dirty::stage_page(), cx);
                        }
                    });
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0();

    let scrollable = f32::from(scroll.max_offset().height) > 1.0;
    if !scrollable && !app.alpha_bar.visible() {
        return Some(detector.into_any_element());
    }

    let opacity = app.alpha_bar.opacity;
    let interactive = app.alpha_bar.visible();
    let zoom = app.alpha_bar.hover_zoom;
    let focus = app.alpha_bar.anim_focus.or(app.alpha_bar.hover_pos);
    let bar_bounds = app.alpha_bar.bar_bounds.clone();
    let jump =
        AlphaJump { asc: ctx.asc, offsets: ctx.offsets, scroll_key, cols: ctx.cols, row_h: ctx.row_h, grid_window: ctx.grid_window, stretched: ctx.stretched };
    let jump_move = jump.clone();
    let scroll_move = scroll.clone();
    let scroll_click = scroll.clone();

    let bar_w = if app.alpha_bar.hovering { 36.0 } else { (app.layout.main_pad_x - 2.0).clamp(14.0, 28.0) };

    let mut bar = div()
        .id("alpha-index-bar")
        .relative()
        .w(p.px(bar_w))
        .flex()
        .flex_col()
        .gap_0()
        .items_end()
        .opacity(opacity)
        .when(interactive, |el| el.cursor_pointer())
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.alpha_bar.hovering = *hovered;
            if !*hovered {
                this.alpha_bar.hover_pos = None;
                this.bump_alpha_bar(cx);
            } else {
                this.invalidate(Dirty::stage_page(), cx);
            }
        }))
        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
            let (top, h) = this.alpha_bar.bar_bounds.get();
            if h <= 1.0 {
                return;
            }
            let pos = (((f32::from(ev.position.y) - top) / h) * 27.0 - 0.5).clamp(0.0, 26.0);
            this.alpha_bar.hover_pos = Some(pos);
            if ev.pressed_button == Some(MouseButton::Left) {
                let slot = (pos.round() as usize).min(26);
                jump_to_slot(this, slot, &jump_move, &scroll_move, cx);
            } else {
                this.invalidate(Dirty::stage_page(), cx);
            }
        }))
        .child(canvas(move |b, _, _| bar_bounds.set((f32::from(b.origin.y), f32::from(b.size.height))), |_, _, _, _| {}).absolute().size_full());

    for slot in 0..27 {
        let i = bucket_at_slot(slot, jump.asc);
        let ch = ALPHA_BUCKETS[i];
        let w = if zoom > 0.01 { focus.map_or(0.0, |f| dock_weight(slot as f32 - f)) * zoom } else { 0.0 };
        let populated = jump.offsets[i].is_some();
        let is_active = ctx.active_bucket == Some(i);
        let size = p.text(10.0 + w * 8.0);
        let weight = if w > 0.55 || is_active {
            FontWeight::BOLD
        } else if w > 0.2 {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        };
        let color = if w > 0.65 {
            blend_rgba(p.ink, p.accent, (w - 0.65) / 0.35)
        } else if is_active {
            p.ink
        } else {
            blend_rgba(p.muted, p.ink, w)
        };
        let item_alpha = if !populated {
            0.24
        } else if is_active {
            1.0
        } else {
            0.48 + 0.52 * w
        };
        let (scroll_btn, jump_btn) = (scroll_click.clone(), jump.clone());
        let row = div()
            .id(("alpha-bucket", slot))
            .w_full()
            .h(p.px(15.0 + w * 4.0))
            .pr(p.px(8.0 + w * 10.0))
            .flex()
            .items_center()
            .justify_end()
            .text_size(size)
            .font_weight(weight)
            .text_color(color)
            .opacity(item_alpha)
            .when(interactive, |el| {
                el.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        jump_to_slot(this, slot, &jump_btn, &scroll_btn, cx);
                    }),
                )
            })
            .child(ch.to_string());
        bar = bar.child(row);
    }

    Some(div().absolute().top_0().bottom_0().right_0().flex().items_center().child(detector).child(bar).into_any_element())
}
