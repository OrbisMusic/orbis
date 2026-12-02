use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::rating::{render_rating, track_key};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use crate::tracks::table_row::{FilterLinkStyle, render_filter_link_cell};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{Track, format_clock};

fn filter_tracks_by(app: &mut OrbisApp, artist: Option<String>, album: Option<String>) {
    app.close_modal();
    app.open_tracks();
    app.tracks_view.clear_filters();
    app.tracks_view.artist_query = artist.unwrap_or_default();
    app.tracks_view.album_query = album.unwrap_or_default();
}

#[allow(clippy::too_many_arguments)]
pub fn render_track_row(
    app: &OrbisApp,
    t: &Track,
    row_key: &str,
    slot: Option<usize>,
    show_album: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    render_track_row_with(app, t, row_key, slot, show_album, None, p, cx)
}

/// `trailing`: an extra button after the options menu, inside the row (and its hover background).
#[allow(clippy::too_many_arguments)]
pub fn render_track_row_with(
    app: &OrbisApp,
    t: &Track,
    row_key: &str,
    slot: Option<usize>,
    show_album: bool,
    trailing: Option<AnyElement>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    // Only Up Next passes a queue slot; its rows drop the AI + options buttons.
    let row_buttons = slot.is_none();
    // Keep the AI + options buttons uncovered by the hover action bar.
    let hover_right = if trailing.is_some() {
        118.0
    } else if row_buttons {
        78.0
    } else {
        6.0
    };
    let is_playing = app.is_playing() && app.current_track().is_some_and(|c| c.id == t.id);
    let loc = app.session.locale;
    let (tid_play, tid_detail, tid_ai, tid_opt) = (t.id.clone(), t.id.clone(), t.id.clone(), t.id.clone());
    let (art_f, art_d, alb_f, alb_k) = (t.artist.clone(), t.artist.clone(), t.album.clone(), t.cluster_key());
    let full_key = format!("tr-row-{row_key}");
    let is_hovered = app.hovered_track_row.as_deref() == Some(full_key.as_str());

    div()
        .id(SharedString::from(full_key.clone()))
        .relative()
        .min_h(p.px(56.0))
        .py(p.px(7.0))
        .px(p.px(6.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .cursor_pointer()
        .hover(move |s| s.bg(Rgba { a: 0.08, ..p.accent }))
        .on_hover(bind_row_hover(full_key.clone(), cx))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(div().size(p.px(39.0)).rounded(p.r(7.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(t, p.r(7.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_playing { p.accent } else { p.ink })
                                .truncate()
                                .child(if is_playing { format!("{}  ♪", t.title) } else { t.title.clone() }),
                        )
                        .child(div().mt(p.px(2.0)).min_w(p.px(0.0)).child(render_filter_link_cell(
                            &format!("tr-row-art-{row_key}"),
                            t.artist.clone(),
                            self::t(loc, "modal.view_artist"),
                            FilterLinkStyle { size: 11.8, max_h: None, color: p.muted },
                            move |this| filter_tracks_by(this, Some(art_f.clone()), None),
                            move |this, cx| {
                                this.close_modal();
                                this.open_artist_detail(&art_d, cx);
                            },
                            p,
                            cx,
                        ))),
                ),
        )
        .when(show_album, |el| {
            el.child(div().w(p.px(164.0)).min_w(p.px(0.0)).child(render_filter_link_cell(
                &format!("tr-row-alb-{row_key}"),
                t.album.clone(),
                self::t(loc, "modal.view_album"),
                FilterLinkStyle { size: 12.6, max_h: None, color: p.subtle },
                move |this| filter_tracks_by(this, None, Some(alb_f.clone())),
                move |this, _| {
                    this.close_modal();
                    this.open_albums();
                    this.selected_album = Some(alb_k.clone());
                },
                p,
                cx,
            )))
        })
        .when(app.layout.content_w >= 720.0, |el| el.child(div().flex_shrink_0().child(render_rating(app, track_key(&t.id), 11.0, p, cx))))
        .child(div().w(p.px(44.0)).text_size(p.text(11.5)).text_color(p.muted).child(format_clock(t.duration)))
        .when(row_buttons && !app.engine_ui.meta.track_meta.contains_key(&t.id), |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("row-ai-meta-{row_key}")))
                    .icon_tip(crate::i18n::t(app.session.locale, "meta.ai_track_option"), p)
                    .size(p.px(28.0))
                    .rounded(p.r(999.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("sparkles", 14.0 * p.m.zoom, p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.generate_track_metadata_ai(tid_ai.clone(), true, cx);
                        cx.notify();
                    })),
            )
        })
        .when(row_buttons, |el| {
            el.child(
                crate::popover_menu::ellipsis_btn(format!("row-opt-{row_key}"), 30.0, false, false, p)
                    .icon_tip(crate::i18n::t(app.session.locale, "tip.more"), p)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                        cx.notify();
                    })),
            )
        })
        .children(trailing)
        .when(is_hovered, |el| {
            el.child(render_row_hover_actions(
                &full_key,
                &t.id,
                is_playing,
                hover_right,
                move |this| {
                    if let Some(s) = slot {
                        this.jump_to_queue_slot(s);
                    } else if this.current_track().is_some_and(|c| c.id == tid_play) {
                        this.toggle_play();
                    } else {
                        this.close_modal();
                        this.start_track_from_shelf(&tid_play);
                    }
                },
                app,
                p,
                cx,
            ))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_track_detail(&tid_detail, cx);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_up_next(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let first = app.queue.slot as usize + 1;
    let next_slots: Vec<(usize, Track)> =
        app.queue.upcoming.iter().take(3).enumerate().filter_map(|(i, id)| app.track_by_id(id).cloned().map(|t| (first + i, t))).collect();
    let show_album = app.layout.show_track_row_album();
    let mut rows = Vec::with_capacity(next_slots.len());
    for (slot, t) in &next_slots {
        rows.push(render_track_row(app, t, &format!("up-{slot}"), Some(*slot), show_album, p, cx));
    }

    let loc = app.session.locale;
    div()
        .w_full()
        .min_w(p.px(0.0))
        .mt(p.px(28.0))
        .pb(p.px(32.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(p.px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(12.0))
                        .child(div().text_size(p.text(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "upnext.title")))
                        .child(
                            div().text_size(p.text(12.5)).text_color(p.muted).child(crate::i18n::localize_queue_source(loc, &app.session.source).to_string()),
                        ),
                )
                .child(
                    div()
                        .id("btn-open-queue")
                        .px(p.px(10.0))
                        .py(p.px(5.0))
                        .rounded(p.r(6.0))
                        .cursor_pointer()
                        .text_size(p.text(12.5))
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_bg).text_color(p.ink))
                        .child(t(loc, "upnext.open_queue"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_queue();
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .border_t(p.bw())
                .border_color(p.edge)
                .when(next_slots.is_empty(), |el| el.child(div().py(p.px(18.0)).text_size(p.text(13.5)).text_color(p.subtle).child(t(loc, "upnext.empty"))))
                .children(rows),
        )
        .into_any_element()
}
