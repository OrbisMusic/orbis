//! Root view of one widget window: renders a widget from the shared `OrbisApp`.

use crate::state::OrbisApp;
use gpui::{Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, px, rgba};
use std::time::Instant;

pub struct WidgetHost {
    pub app: Entity<OrbisApp>,
    pub id: String,
    pub hovered: bool,
    pub hover_since: Option<Instant>,
}

impl WidgetHost {
    pub fn new(app: Entity<OrbisApp>, id: String, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, id, hovered: false, hover_since: None }
    }
}

impl Render for WidgetHost {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let label = app.desktop_widgets.spec(&self.id).map(|s| s.kind.slug()).unwrap_or("?");
        div()
            .size_full()
            .rounded(px(22.0))
            .bg(rgba(0xffffff1f))
            .border_1()
            .border_color(rgba(0xffffff40))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgba(0xffffffff))
            .child(label.to_string())
    }
}
