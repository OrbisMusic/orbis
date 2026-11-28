use super::choice_btn;
use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::library_logic::tracks_in_album;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::ListenLaterKind;

mod track_options;

pub use track_options::render_track_options_body;

pub fn render_album_detail_body(
    app: &OrbisApp,
    id: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let album_tracks = tracks_in_album(&app.tracks, id);
    let Some(&lead) = album_tracks.first() else {
        return (
            t(loc, "modal.album_details").into(),
            div().into_any_element(),
        );
    };
    let album_ids: Vec<String> = album_tracks.iter().map(|t| t.id.clone()).collect();
    let album_name = lead.album.clone();
    let tid_pl = lead.id.clone();
    let cluster_key = lead.cluster_key();
    let cluster_key_ai = cluster_key.clone();
    let ai_meta_busy = app.engine_ui.meta.busy_albums.contains(&cluster_key);
    let ai_meta_section =
        crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);
    let in_later = app.is_in_listen_later(ListenLaterKind::Album, &cluster_key);
    let (later_alb, later_art) = (lead.album.clone(), lead.artist.clone());
    let spec_line = format!(
        "{} {}-bit / {:.1} kHz · {}",
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0,
        t(loc, "signal.stereo")
    );
    let mut rows = Vec::with_capacity(album_tracks.len());
    for (idx, tr) in album_tracks.iter().enumerate() {
        rows.push(render_track_row(
            tr,
            &format!("alb-tr-{idx}-{}", tr.id),
            None,
            false,
            false,
            p,
            cx,
        ));
    }

    let z = p.m.zoom;
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(16.0))
                .child(
                    div()
                        .size(p.px(88.0))
                        .rounded(p.r(10.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .child(render_cover_fill(
                            lead.cover_path.as_deref(),
                            &lead.id,
                            42.0 * z,
                            f32::from(p.r(10.0)),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(10.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(t(loc, "modal.album_edition")),
                        )
                        .child(
                            div()
                                .mt(p.px(3.0))
                                .text_size(p.text(21.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(lead.album.clone()),
                        )
                        .child(
                            div()
                                .mt(p.px(2.0))
                                .text_size(p.text(13.2))
                                .text_color(p.subtle)
                                .child(format!("{} · {}", lead.artist, lead.genre)),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("alb-play-btn")
                        .h(p.px(38.0))
                        .px(p.px(18.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .child(icon_svg("play-fill", 14.0 * z, p.primary_ink))
                        .child(
                            div()
                                .text_size(p.text(13.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(loc, "modal.play_album")),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.close_modal();
                            this.start_queue(album_ids.clone(), 0, album_name.clone(), None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-add-pl")
                        .h(p.px(38.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("plus", 14.0 * z, p.ink))
                        .child(
                            div()
                                .text_size(p.text(13.2))
                                .text_color(p.ink)
                                .child(t(loc, "modal.add_to_playlist")),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AddToPlaylist(tid_pl.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-modal-later")
                        .size(p.px(38.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .bg(if in_later {
                            p.active_glass
                        } else {
                            rgba(0x00000000)
                        })
                        .border_color(if in_later { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg(
                            "clock-check",
                            15.5 * z,
                            if in_later { p.accent } else { p.subtle },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_listen_later_album(&cluster_key, &later_alb, &later_art);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("alb-modal-ai-meta")
                        .h(p.px(38.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 13.5 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(if ai_meta_busy {
                                    "Generating..."
                                } else {
                                    "AI Metadata"
                                }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.generate_album_metadata_ai(cluster_key_ai.clone(), cx);
                            cx.notify();
                        })),
                ),
        )
        .when_some(ai_meta_section, |el, sec| el.child(sec))
        .child(div().flex().flex_col().children(rows))
        .child(
            div()
                .font_family(app.engine_ui.theme_metrics.mono_font.clone())
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .child(spec_line),
        )
        .into_any_element();
    (t(loc, "modal.album_details").into(), body)
}
