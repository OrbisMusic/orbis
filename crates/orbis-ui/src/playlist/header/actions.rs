use super::menu::render_playlist_menu_btn;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, rgba,
};
use orbis_types::Playlist;

/// Play / shuffle / add-tracks / overflow menu button row.
pub(super) fn render_hero_actions(
    app: &OrbisApp,
    pl: &Playlist,
    can_play: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> impl IntoElement {
    let loc = app.session.locale;
    let st = &app.playlist_view;
    let is_live = app.is_playing() && app.session.source == pl.name;
    let (key_play, key_shuf) = (pl.key.clone(), pl.key.clone());
    div()
        .mt(p.px(4.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .id("pl-play-now")
                .h(p.px(38.0))
                .px(p.px(18.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .opacity(if can_play { 1.0 } else { 0.45 })
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(play_pause_icon(
                    "pl-hero-morph",
                    is_live,
                    15.5 * p.m.zoom,
                    p.primary_ink,
                ))
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, if is_live { "hero.pause" } else { "hero.play" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_playlist(&key_play, None, false);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("pl-shuffle-all")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .opacity(if can_play { 1.0 } else { 0.45 })
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.ink))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "genres.shuffle")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_playlist(&key_shuf, None, true);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("pl-add-tracks-btn")
                .h(p.px(38.0))
                .px(p.px(15.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .bg(if st.add_drawer_open {
                    p.active_glass
                } else {
                    rgba(0x00000000)
                })
                .border_color(if st.add_drawer_open { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(7.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg(
                    if st.add_drawer_open { "check" } else { "plus" },
                    14.0 * p.m.zoom,
                    if st.add_drawer_open { p.accent } else { p.ink },
                ))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if st.add_drawer_open { p.accent } else { p.ink })
                        .child(t(
                            loc,
                            if st.add_drawer_open {
                                "playlist.done_adding"
                            } else {
                                "playlist.add_tracks"
                            },
                        )),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.playlist_view.close_menus();
                    this.playlist_view.filter_active = false;
                    this.playlist_view.add_drawer_open = !this.playlist_view.add_drawer_open;
                    if !this.playlist_view.add_drawer_open {
                        this.playlist_view.add_query.clear();
                    }
                    cx.notify();
                })),
        )
        .child(render_playlist_menu_btn(app, &pl.key, p, cx))
}
