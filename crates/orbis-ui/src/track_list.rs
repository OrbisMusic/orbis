use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px,
};
use orbis_types::{Track, format_clock};
use std::path::Path;
use std::sync::Arc;

pub fn render_track_row(
    t: &Track,
    row_key: &str,
    slot: Option<usize>,
    is_playing: bool,
    show_album: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let tid = t.id.clone();
    let tid_opt = t.id.clone();
    let cover = t.cover_path.as_deref().map(Arc::<Path>::from);

    div()
        .min_h(px(56.0))
        .py(px(7.0))
        .px(px(6.0))
        .border_b_1()
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .id(SharedString::from(format!("row-main-{row_key}")))
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(
                    div()
                        .size(px(39.0))
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_playing { p.accent } else { p.ink })
                                .truncate()
                                .child(if is_playing { format!("{}  ♪", t.title) } else { t.title.clone() }),
                        )
                        .child(div().mt(px(2.0)).text_size(px(11.8)).text_color(p.muted).truncate().child(t.artist.clone())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = slot {
                        if s == this.session.slot {
                            this.toggle_play();
                        } else {
                            this.session.slot = s;
                            this.load_current(true, 0.0);
                        }
                    } else {
                        this.close_modal();
                        this.start_track_from_shelf(&tid);
                    }
                    cx.notify();
                })),
        )
        .when(show_album, |el| {
            el.child(div().w(px(190.0)).text_size(px(12.6)).text_color(p.subtle).truncate().child(t.album.clone()))
        })
        .child(div().w(px(44.0)).text_size(px(11.5)).text_color(p.muted).child(format_clock(t.duration)))
        .child(
            div()
                .id(SharedString::from(format!("row-opt-{row_key}")))
                .size(px(30.0))
                .rounded(px(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(icon_svg("ellipsis", 16.0, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                    cx.notify();
                })),
        )
        .into_any_element()
}

pub fn render_up_next(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let next_slots: Vec<(usize, Track)> = app
        .session
        .queue
        .iter()
        .enumerate()
        .skip(app.session.slot + 1)
        .take(3)
        .filter_map(|(slot, id)| app.track_by_id(id).cloned().map(|t| (slot, t)))
        .collect();
    let mut rows = Vec::with_capacity(next_slots.len());
    for (slot, t) in &next_slots {
        rows.push(render_track_row(t, &format!("up-{slot}"), Some(*slot), false, true, p, cx));
    }

    let loc = app.session.locale;
    div()
        .mt(px(28.0))
        .pb(px(32.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(12.0))
                        .child(div().text_size(px(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "upnext.title")))
                        .child(div().text_size(px(12.5)).text_color(p.muted).child(app.session.source.clone())),
                )
                .child(
                    div()
                        .id("btn-open-queue")
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_bg).text_color(p.ink))
                        .child(t(loc, "upnext.open_queue"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::Queue);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .border_t_1()
                .border_color(p.edge)
                .when(next_slots.is_empty(), |el| {
                    el.child(div().py(px(18.0)).text_size(px(13.5)).text_color(p.subtle).child(t(loc, "upnext.empty")))
                })
                .children(rows),
        )
        .into_any_element()
}
