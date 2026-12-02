use super::state::TAG_SWATCHES;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, rgb, rgba};

pub fn render_new_tag_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    let mut swatches = Vec::with_capacity(TAG_SWATCHES.len());
    for (idx, &hex) in TAG_SWATCHES.iter().enumerate() {
        let active = st.draft_color_idx % TAG_SWATCHES.len() == idx;
        swatches.push(
            div()
                .id(SharedString::from(format!("tag-swatch-{idx}")))
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .bg(rgb(hex))
                .cursor_pointer()
                .border_2()
                .border_color(if active { p.ink } else { rgba(0x00000000) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.user_tags_view.draft_color_idx = idx;
                    this.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), cx);
                }))
                .into_any_element(),
        );
    }
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(10.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .text_size(p.text(14.0))
                .flex()
                .child(crate::text_field::field_text(&st.draft_name, t(loc, "mytags.name_placeholder"), true, 16.0, p)),
        )
        .child(div().flex().items_center().gap(p.px(8.0)).children(swatches))
        .child(
            div()
                .id("tag-create-ok")
                .w(p.px(156.0))
                .h(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(p.text(13.2))
                .child(t(loc, "mytags.create_btn"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.create_user_tag_from_draft();
                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                    this.invalidate(crate::region_views::Dirty::Library, cx);
                })),
        )
        .into_any_element();
    (t(loc, "mytags.new_tag").into(), body)
}
