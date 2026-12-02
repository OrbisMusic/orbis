use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::LocaleId;

/// The page when the library holds no work.
pub(super) fn render_empty_works(loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .w_full()
        .py(p.px(68.0))
        .flex()
        .justify_center()
        .child(
            div()
                .w(p.px(330.0))
                .p(p.px(28.0))
                .rounded(p.r(14.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .items_center()
                .gap(p.px(14.0))
                .child(icon_svg("composition", 28.0 * p.m.zoom, p.subtle))
                .child(div().text_size(p.text(13.4)).text_color(p.subtle).child(t(loc, "compositions.empty_title")))
                .child(
                    div()
                        .id("compo-add-music")
                        .h(p.px(38.0))
                        .px(p.px(20.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "composers.add_music"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.import_library_folders(cx);
                        })),
                ),
        )
        .into_any_element()
}
