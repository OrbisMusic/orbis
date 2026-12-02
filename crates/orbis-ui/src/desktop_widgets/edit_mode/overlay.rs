use super::DragSource;
use super::drawer::{done, dot_grid, finish_drag_or_quick_add, render_drawer};
use crate::desktop_widgets::gallery::kind_label_key;
use crate::desktop_widgets::grid::{TOP_INSET, cell_rect, size_px};
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{
    Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Render,
    Rgba, StatefulInteractiveElement, Styled, Window, div, point, px, rgb, rgba,
};

pub struct EditOverlay {
    app: Entity<OrbisApp>,
    display: String,
    focus: FocusHandle,
}

impl EditOverlay {
    pub(super) fn new(app: Entity<OrbisApp>, display: String, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        window.focus(&focus);
        Self { app, display, focus }
    }
}

impl Render for EditOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let (handle, display) = (self.app.clone(), self.display.clone());
        let app = self.app.read(cx);
        let Some(edit) = app.desktop_widgets.edit.as_ref() else { return div().into_any_element() };
        let loc = app.session.locale;
        let vp = window.viewport_size();
        let (w, h) = (f32::from(vp.width), f32::from(vp.height));
        let light = app.session.color_mode.is_light();
        let ink = if light { rgb(0x16161a) } else { rgb(0xffffff) };
        let panel = if light { rgba(0xf4f4f7e6) } else { rgba(0x1c1c22e6) };
        let set_skin = app.desktop_widgets.file.skin;

        // Drag preview: dashed target + floating card under the pointer.
        let drag = edit.drag.as_ref().filter(|d| d.display == display).cloned();
        let target = drag.as_ref().and_then(|_| app.drag_target());
        let preview = drag.map(|d| {
            let (cw, ch) = size_px(d.size);
            let ghost = div()
                .absolute()
                .left(px(d.pos.0 - d.grab.0))
                .top(px(d.pos.1 - d.grab.1))
                .w(px(cw))
                .h(px(ch))
                .rounded(px(22.0))
                .bg(rgba(0xffffff2e))
                .border_1()
                .border_color(rgba(0xffffff80))
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0.0, 0.0, 0.0, 0.45),
                    offset: point(px(0.0), px(18.0)),
                    blur_radius: px(40.0),
                    spread_radius: px(0.0),
                }])
                .flex()
                .items_center()
                .justify_center()
                .text_color(ink)
                .font_weight(FontWeight::SEMIBOLD)
                .child(match &d.source {
                    DragSource::New(k) => t(loc, kind_label_key(*k)).to_string(),
                    DragSource::Existing(id) => app.desktop_widgets.spec(id).map(|s| t(loc, kind_label_key(s.kind)).to_string()).unwrap_or_default(),
                });
            let slot = target.as_ref().map(|(_, c, r)| {
                let (x, y, tw, th) = cell_rect(*c, *r, d.size);
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y + TOP_INSET))
                    .w(px(tw))
                    .h(px(th))
                    .rounded(px(22.0))
                    .border_2()
                    .border_dashed()
                    .border_color(rgb(0x7ef0ff))
                    .bg(rgba(0x7ef0ff14))
            });
            div().absolute().inset_0().children(slot).child(ghost)
        });

        let drawer = render_drawer(&handle, &display, edit.category, set_skin, w, light, ink, panel, loc);

        let (h_move, h_up, h_done, h_key) = (handle.clone(), handle.clone(), handle.clone(), handle.clone());
        div()
            .id("edit-overlay")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(rgba(0x00000026))
            .on_key_down(move |ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    done(&h_key, cx);
                }
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    let p = (f32::from(ev.position.x), f32::from(ev.position.y));
                    h_move.update(cx, |a, cx| {
                        a.move_widget_drag(p);
                        cx.notify();
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _, cx| finish_drag_or_quick_add(&h_up, cx))
            .child(dot_grid(w, h, Rgba { a: 0.35, ..ink }))
            .children(preview)
            .child(drawer)
            .child(
                div()
                    .id("edit-done")
                    .absolute()
                    .top(px(TOP_INSET + 14.0))
                    .right(px(24.0))
                    .px(px(18.0))
                    .py(px(7.0))
                    .rounded(px(99.0))
                    .bg(ink)
                    .text_color(if light { rgb(0xffffff) } else { rgb(0x111114) })
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(t(loc, "widgets.done"))
                    .on_click(move |_, _, cx| done(&h_done, cx)),
            )
            .into_any_element()
    }
}
