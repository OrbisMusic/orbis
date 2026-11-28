use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgb, rgba,
};

pub(super) fn render_playlist_rows(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let mut playlists_ui = Vec::with_capacity(app.session.playlists.len());
    for (idx, pl) in app.session.playlists.iter().enumerate() {
        let (key, name) = (pl.key.clone(), pl.name.clone());
        let active = app.nav == ActiveNav::Playlist(key.clone()) && app.modal.is_none();
        playlists_ui.push(
            div()
                .id(SharedString::from(format!("pl-nav-{key}")))
                .relative()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .w_full()
                .min_h(p.px(35.0))
                .px(p.px(13.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .cursor_pointer()
                .bg(if active {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .text_color(if active { p.accent } else { p.nav_ink })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .when(active, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(p.px(1.0))
                            .w(p.px(2.5))
                            .h(p.px(16.0))
                            .rounded(p.r(4.0))
                            .bg(p.accent),
                    )
                })
                .child(
                    div()
                        .size(p.px(16.5))
                        .rounded(p.r(4.0))
                        .bg(if idx % 2 == 1 {
                            rgb(0x416961)
                        } else {
                            rgb(0x504271)
                        })
                        .border(p.bw())
                        .border_color(rgb(0x6d5f8d)),
                )
                .child(div().text_size(p.text(13.2)).truncate().child(name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_playlist(key.clone());
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    playlists_ui
}
