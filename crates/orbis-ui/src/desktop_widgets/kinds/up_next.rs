//! Up Next: upcoming queue entries; click to jump, arrows to nudge order.

use super::WidgetCtx;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::desktop_widgets::model::WidgetSize;
use crate::i18n::t;
use gpui::{AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use orbis_types::format_clock;

/// Queue slots after the current one, at most `n`.
pub fn upcoming_slots(queue_len: usize, current: usize, n: usize) -> Vec<usize> {
    ((current + 1)..queue_len).take(n).collect()
}

/// One queue row: cover, title, artist, duration; used by Up Next and Orbit Radio.
pub fn row(ctx: &WidgetCtx<'_>, slot: usize, w: f32, compact: bool) -> Option<AnyElement> {
    let app = ctx.app;
    let tr = app.queue.get(slot as u64).and_then(|id| app.track_by_id(&id))?;
    let k = ctx.ink;
    let cover = if compact { 30.0 } else { 36.0 };
    let text_w = w - cover - 10.0 - 44.0;
    let tid = tr.id.clone();
    Some(
        div()
            .id(SharedString::from(format!("q-{slot}-{}", tr.id)))
            .w(px(w))
            .flex()
            .items_center()
            .gap(px(10.0))
            .p(px(3.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .hover(|s| s.bg(k.track))
            .on_click(ctx.act(move |a| a.jump_to_queue_row(slot, tid.clone())))
            .child(div().size(px(cover)).rounded(px(6.0)).overflow_hidden().flex_shrink_0().child(render_track_cover(tr, px(6.0))))
            .child(
                div()
                    .w(px(text_w))
                    .flex()
                    .flex_col()
                    .child(div().w(px(text_w)).text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(k.ink).truncate().child(tr.title.clone()))
                    .child(div().w(px(text_w)).text_size(px(10.5)).text_color(k.subtle).truncate().child(tr.artist.clone())),
            )
            .child(div().text_size(px(10.0)).text_color(k.subtle).child(format_clock(tr.duration)))
            .into_any_element(),
    )
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let k = ctx.ink;
    let app = ctx.app;
    let n = match ctx.size() {
        WidgetSize::S => 2,
        WidgetSize::M => 3,
        WidgetSize::L => 7,
    };
    let slots = upcoming_slots(app.queue.len as usize, app.queue.slot as usize, n);
    let w = ctx.w - 24.0;
    let header = div()
        .w(px(w))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(icon_svg("list-music", 13.0, k.accent))
                .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(k.subtle).child(t(app.session.locale, "widgets.up_next"))),
        )
        .child(div().text_size(px(10.0)).text_color(k.subtle).child(format!("{}", app.queue.len.saturating_sub(app.queue.slot + 1))));
    let body: AnyElement = if slots.is_empty() {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .text_color(k.subtle)
            .child(t(app.session.locale, "widgets.queue_empty"))
            .into_any_element()
    } else {
        div().flex().flex_col().gap(px(2.0)).children(slots.into_iter().filter_map(|s| row(ctx, s, w, ctx.size() == WidgetSize::S))).into_any_element()
    };
    div().size_full().p(px(12.0)).flex().flex_col().gap(px(8.0)).child(header).child(body).into_any_element()
}
