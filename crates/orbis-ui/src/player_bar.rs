//! The player bar: a row the root pass lays out around four cached views (meta, transport, clock, right cluster), so
//! a position tick redraws only the clock. A view's box is fixed before its content renders, so the two
//! content-sized parts lie over an invisible copy of their boxes and text that lays the row out as before.
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::player_bar_right::{render_right, right_sizer};
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use controls::{clock_box, render_clock, render_transport, transport_box};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, StyleRefinement, Styled, div, prelude::*,
};
use orbis_types::Track;

mod controls;
mod skeleton;

pub fn render_player_bar(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let layout = app.layout;
    let compact = layout.player_compact();
    let Some(cur) = app.current_track() else {
        let m = MetaBox::new(app);
        return skeleton::render_player_skeleton(layout.player_h, compact, m.left_max, m.text_max, m.cover, p);
    };
    let over = || StyleRefinement::default().absolute().inset_0();
    let meta = MetaBox::new(app);
    div()
        .h(p.px(layout.player_h))
        .w_full()
        .px(p.px(if compact { 16.0 } else { 28.0 }))
        .bg(p.player)
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(if compact { 14.0 } else { 24.0 }))
        // Left: Cover + Track Info + Favorite tight beside info
        .child(meta_sizer(cur, meta, p).child(app.player_part(ViewKey::PlayerMeta, over(), p, cx)))
        // Center: Transport + Interactive Waveform (1-row wide, 2-row compact)
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_w(p.px(780.0))
                .flex()
                .when(compact, |el| el.flex_col().items_center().justify_center().gap(p.px(5.0)))
                .when(!compact, |el| el.items_center().gap(p.px(20.0)))
                .child(app.player_part(ViewKey::PlayerTransport, transport_box(compact, p), p, cx))
                .child(app.player_part(ViewKey::PlayerClock, clock_box(p), p, cx)),
        )
        .child(right_sizer(app, cur, p).child(app.player_part(ViewKey::PlayerRight, over(), p, cx)))
        .into_any_element()
}

/// The body of player bar part `key`; `None` with no current track.
pub(crate) fn render_part(app: &OrbisApp, key: &ViewKey, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let cur = app.current_track()?;
    Some(match key {
        ViewKey::PlayerMeta => render_meta(app, cur, p, cx),
        ViewKey::PlayerTransport => render_transport(app, p, cx).into_any_element(),
        ViewKey::PlayerClock => render_clock(app, cur.duration, p, cx).into_any_element(),
        ViewKey::PlayerRight => render_right(app, cur, p, cx),
        _ => return None,
    })
}

/// The left cluster's widths, which follow the window.
#[derive(Clone, Copy)]
struct MetaBox {
    compact: bool,
    left_max: f32,
    text_max: f32,
    cover: f32,
}

impl MetaBox {
    fn new(app: &OrbisApp) -> Self {
        let compact = app.layout.player_compact();
        let w = app.layout.win_w;
        let left_max: f32 = if w >= 1120.0 {
            268.0
        } else if w >= 860.0 {
            216.0
        } else {
            184.0
        };
        let text_max = (left_max - if compact { 82.0 } else { 104.0 }).max(74.0);
        Self { compact, left_max, text_max, cover: if compact { 42.0 } else { 50.0 } }
    }

    fn row(self, p: Palette) -> Div {
        div().min_w(p.px(0.0)).max_w(p.px(self.left_max)).flex().items_center().gap(p.px(if self.compact { 9.0 } else { 12.0 }))
    }

    fn text_col(self, p: Palette) -> Div {
        div().flex_1().min_w(p.px(0.0)).max_w(p.px(self.text_max)).flex().flex_col()
    }

    fn title(self, cur: &Track, p: Palette) -> Div {
        div().text_size(p.text(if self.compact { 13.4 } else { 14.4 })).font_weight(FontWeight::SEMIBOLD).truncate().child(cur.title.clone())
    }
}

fn artist_line(cur: &Track, p: Palette) -> Div {
    div().mt(p.px(2.0)).text_size(p.text(12.0)).truncate().child(cur.artist.clone())
}

/// The meta row's boxes with its text laid out but not painted: it sizes the row exactly as the drawn one.
fn meta_sizer(cur: &Track, m: MetaBox, p: Palette) -> Div {
    m.row(p)
        .child(div().size(p.px(m.cover)).flex_shrink_0())
        .child(m.text_col(p).invisible().child(m.title(cur, p)).child(artist_line(cur, p)))
        .child(div().size(p.px(30.0)).flex_shrink_0())
}

fn render_meta(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let m = MetaBox::new(app);
    let loc = app.session.locale;
    let liked = app.is_liked(&cur.id);
    let cur_id_album = cur.id.clone();
    let cur_id_like = cur.id.clone();
    let cur_id_detail = cur.id.clone();
    let cur_artist = cur.artist.clone();
    m.row(p)
        .size_full()
        .child(
            div()
                .id("now-cover-btn")
                .size(p.px(m.cover))
                .rounded(p.r(8.0))
                .overflow_hidden()
                .bg(p.card)
                .cursor_pointer()
                .flex_shrink_0()
                .child(render_track_cover(cur, p.r(8.0)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(cur_id_album.clone()));
                    this.invalidate_each(Dirty::modal(), cx);
                })),
        )
        .child(
            m.text_col(p)
                .child(m.title(cur, p).id("now-title-link").cursor_pointer().hover(|s| s.text_color(p.accent)).text_color(p.ink).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.open_track_detail(&cur_id_detail, cx);
                        this.invalidate(Dirty::Nav, cx);
                    },
                )))
                .child(artist_line(cur, p).id("now-artist-link").cursor_pointer().hover(|s| s.text_color(p.accent)).text_color(p.muted).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.open_artist_detail(&cur_artist, cx);
                        this.invalidate(Dirty::Nav, cx);
                    },
                ))),
        )
        .child(
            div()
                .id("now-like-btn")
                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&cur_id_like);
                    this.invalidate(Dirty::Track, cx);
                })),
        )
        .into_any_element()
}
