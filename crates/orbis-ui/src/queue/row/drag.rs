use crate::assets::icon_svg;
use crate::theme::Palette;
use gpui::{Context, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, px};

#[derive(Clone)]
pub struct DraggedQueueSlot {
    pub slot: usize,
    pub track_id: String,
    pub title: SharedString,
    pub artist: SharedString,
    pub p: Palette,
}

impl Render for DraggedQueueSlot {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(10.0))
            .bg(self.p.modal)
            .border_1()
            .border_color(self.p.accent)
            .shadow_lg()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(icon_svg("grip-vertical", 14.0, self.p.accent))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(self.p.ink).child(self.title.clone()))
                    .child(div().text_size(px(11.0)).text_color(self.p.muted).child(self.artist.clone())),
            )
    }
}
