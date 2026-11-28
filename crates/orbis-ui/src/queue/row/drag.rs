use crate::assets::icon_svg;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Window, div,
};

#[derive(Clone)]
pub struct DraggedQueueSlot {
    pub slot: usize,
    pub title: SharedString,
    pub artist: SharedString,
    pub p: Palette,
}

impl Render for DraggedQueueSlot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(self.p.px(12.0))
            .py(self.p.px(8.0))
            .rounded(self.p.r(10.0))
            .bg(self.p.modal)
            .border(self.p.bw())
            .border_color(self.p.accent)
            .shadow_lg()
            .flex()
            .items_center()
            .gap(self.p.px(8.0))
            .child(icon_svg(
                "grip-vertical",
                14.0 * self.p.m.zoom,
                self.p.accent,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(self.p.text(12.8))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.p.ink)
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(self.p.text(11.0))
                            .text_color(self.p.muted)
                            .child(self.artist.clone()),
                    ),
            )
    }
}
