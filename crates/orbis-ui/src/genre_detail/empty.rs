use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::GenreGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div,
};

use gpui::Div;

pub(super) fn render_empty_import(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let (loc, z) = (app.session.locale, p.m.zoom);
    div()
        .w_full()
        .max_w(p.px(860.0))
        .p(p.px(20.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(14.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .text_size(p.text(13.0))
                .text_color(p.muted)
                .child(tf(loc, "genres.empty_hint", &[("name", &group.name)])),
        )
        .child(
            div()
                .id("genre-empty-import")
                .h(p.px(34.0))
                .px(p.px(14.0))
                .rounded(p.r(999.0))
                .bg(p.active_glass)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .flex_shrink_0()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg("folder", 14.0 * z, p.accent))
                .child(
                    div()
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "genres.import_cta")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.import_default_music_folder(cx);
                })),
        )
}
