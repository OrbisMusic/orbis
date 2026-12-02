use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::rating::{render_rating, track_key};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgba,
};
use orbis_types::library_query::LibraryQuery;
use orbis_types::{Track, format_clock};
use std::rc::Rc;
use std::sync::Arc;

/// What a row's play starts: the index's hits (a short list), or the whole text listing from the row.
#[allow(clippy::large_enum_variant)]
pub(super) enum PlayFrom {
    Hits(Arc<[String]>),
    Listing(LibraryQuery),
}

impl PlayFrom {
    fn play(&self, app: &mut OrbisApp, id: &str) {
        let source = t(app.session.locale, "search.title");
        match self {
            Self::Hits(ids) => {
                let pos = ids.iter().position(|x| x == id).unwrap_or(0);
                app.start_queue(ids.to_vec(), pos, source, None);
            }
            Self::Listing(q) => app.start_query_queue(q.clone(), Some(id.to_owned()), false, source),
        }
    }
}

/// A row not read yet: the height of `render_offline_row`.
pub(super) fn render_offline_placeholder(p: Palette) -> AnyElement {
    div().w_full().py(p.px(8.0)).border_b(p.bw()).border_color(p.row_border).child(div().h(p.px(40.0))).into_any_element()
}

pub(super) fn render_offline_row(app: &OrbisApp, tr: &Track, from: &Rc<PlayFrom>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let row_key = format!("srch-off-{}", tr.id);
    let hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
    let is_cur = tr.id == cur_id;
    let playing = is_cur && app.is_playing();
    let is_liked = app.is_liked(&tr.id);
    let (tid_play, tid_click, tid_like) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
    let (from_play, from_click) = (Rc::clone(from), Rc::clone(from));

    div()
        .id(SharedString::from(row_key.clone()))
        .relative()
        .w_full()
        .px(p.px(12.0))
        .py(p.px(8.0))
        .bg(if is_cur {
            Rgba { a: 0.13, ..p.accent }
        } else if hovered {
            Rgba { a: 0.08, ..p.accent }
        } else {
            rgba(0x00000000)
        })
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .cursor_pointer()
        .on_hover(bind_row_hover(row_key.clone(), cx))
        .on_click(cx.listener(move |this, _, _, cx| {
            from_click.play(this, &tid_click);
            this.invalidate(crate::region_views::Dirty::Queue, cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(11.0))
                .child(div().relative().size(p.px(40.0)).rounded(p.r(7.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(tr, p.r(7.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(1.5))
                        .child(
                            div()
                                .text_size(p.text(13.6))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_cur { p.accent } else { p.ink })
                                .truncate()
                                .child(tr.title.clone()),
                        )
                        .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .when(app.layout.content_w >= 640.0, |el| el.child(render_rating(app, track_key(&tr.id), 11.0, p, cx)))
                .child(
                    div()
                        .px(p.px(7.0))
                        .py(p.px(2.0))
                        .rounded(p.r(6.0))
                        .bg(p.badge_bg)
                        .text_size(p.text(10.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(tr.format.clone()),
                )
                .child(div().w(p.px(42.0)).text_size(p.text(11.8)).text_color(p.muted).child(format_clock(tr.duration)))
                .child(
                    div()
                        .id(SharedString::from(format!("srch-like-{}", tr.id)))
                        .icon_tip(t(loc, if is_liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                        .size(p.px(26.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if is_liked { "heart-fill" } else { "heart" }, 13.5 * p.m.zoom, if is_liked { p.accent } else { p.muted }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(&tid_like);
                            this.invalidate_each([crate::region_views::Dirty::Track, crate::region_views::Dirty::Library], cx);
                        })),
                ),
        )
        .when(hovered, |el| el.child(render_row_hover_actions(&row_key, &tr.id, playing, 46.0, move |a| from_play.play(a, &tid_play), app, p, cx)))
        .into_any_element()
}
