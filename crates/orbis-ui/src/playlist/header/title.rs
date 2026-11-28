use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::Playlist;

/// Playlist name with inline rename affordance, or the rename editor.
pub(super) fn render_hero_title(
    app: &OrbisApp,
    pl: &Playlist,
    stacked: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let key_ren = pl.key.clone();
    if st.renaming {
        let key_save = pl.key.clone();
        div()
            .flex()
            .items_center()
            .gap(p.px(8.0))
            .child(
                div()
                    .flex_1()
                    .max_w(p.px(360.0))
                    .h(p.px(38.0))
                    .px(p.px(12.0))
                    .rounded(p.r(9.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.accent)
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(p.text(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if st.rename_buf.is_empty() {
                                p.muted
                            } else {
                                p.ink
                            })
                            .truncate()
                            .child(if st.rename_buf.is_empty() {
                                t(loc, "playlist.rename_hint").to_string()
                            } else {
                                st.rename_buf.clone()
                            }),
                    )
                    .child(
                        div()
                            .ml(p.px(1.5))
                            .w(p.px(1.5))
                            .h(p.px(18.0))
                            .bg(p.accent)
                            .flex_shrink_0(),
                    ),
            )
            .child(
                div()
                    .id("pl-rename-ok")
                    .size(p.px(32.0))
                    .rounded(p.r(999.0))
                    .bg(p.primary_btn)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child(icon_svg("check", 15.0 * p.m.zoom, p.primary_ink))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.commit_playlist_rename(&key_save);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("pl-rename-cancel")
                    .size(p.px(32.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 14.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.playlist_view.renaming = false;
                        this.playlist_view.rename_buf.clear();
                        cx.notify();
                    })),
            )
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(
                div()
                    .text_size(p.text(if stacked { 24.0 } else { 30.0 }))
                    .line_height(p.text(if stacked { 28.0 } else { 35.0 }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .truncate()
                    .child(pl.name.clone()),
            )
            .child(
                div()
                    .id("pl-rename-inline")
                    .size(p.px(26.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(0.6)
                    .hover(|s| s.opacity(1.0).bg(p.active_glass))
                    .child(icon_svg("pencil", 13.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.begin_playlist_rename(&key_ren);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
