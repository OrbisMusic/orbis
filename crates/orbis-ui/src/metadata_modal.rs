mod details;

pub(crate) use details::{render_empty_prompt, render_lyrics_preview, render_rich_details};

use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{Track, format_clock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MetaActionHost {
    Modal,
    Detail,
}

pub(crate) fn render_track_meta_actions(app: &OrbisApp, tr: &Track, host: MetaActionHost, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let busy = app.engine_ui.meta.busy_tracks.contains(&tr.id);
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);
    let has_lyrics = app.track_parsed_lyrics(&tr.id).is_some();
    let can_apply_tag = meta.and_then(|m| m.genre.as_deref()).is_some_and(|g| !g.trim().is_empty() && g != tr.genre);
    let (tid_gen, tid_apply, tid_kar) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
    let (pfx, h, primary) = match host {
        MetaActionHost::Modal => ("tr-meta", 34.0, true),
        MetaActionHost::Detail => ("trd", 32.0, false),
    };
    let fg = if primary { p.primary_ink } else { p.accent };
    let loc = app.session.locale;

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(8.0))
        .when(app.is_ai_configured() || busy, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{pfx}-ai-gen")))
                    .h(p.px(h))
                    .px(p.px(13.5))
                    .rounded(p.r(999.0))
                    .bg(if primary { p.primary_btn } else { p.badge_bg })
                    .when(!primary, |el| el.border(p.bw()).border_color(p.badge_border))
                    .text_color(fg)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(move |s| if primary { s.opacity(0.9) } else { s.border_color(p.accent) })
                    .child(icon_svg(if busy { "stop-fill" } else { "sparkles" }, 13.0 * p.m.zoom, fg))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).child(if busy {
                        t(loc, "radio.stop")
                    } else if meta.is_some() {
                        t(loc, "meta.regenerate_ai")
                    } else {
                        t(loc, "meta.generate_track")
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.engine_ui.meta.busy_tracks.contains(&tid_gen) {
                            this.stop_track_metadata_ai(&tid_gen, cx);
                        } else {
                            this.generate_track_metadata_ai(tid_gen.clone(), false, cx);
                            this.invalidate_each(Dirty::meta(), cx);
                        }
                    })),
            )
        })
        .when(has_lyrics, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{pfx}-karaoke")))
                    .h(p.px(h))
                    .px(p.px(13.5))
                    .rounded(p.r(999.0))
                    .bg(if primary { p.badge_bg } else { p.canvas })
                    .border(p.bw())
                    .border_color(if primary { p.badge_border } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("mic-vocal", 13.0 * p.m.zoom, p.accent))
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if primary { p.accent } else { p.ink })
                            .child(t(loc, "meta.play_karaoke")),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.current_track().is_some_and(|c| c.id == tid_kar) {
                            this.play_track_in_album(&tid_kar);
                        } else if !this.is_playing() {
                            this.toggle_play();
                        }
                        if host == MetaActionHost::Modal {
                            this.close_modal();
                        }
                        this.karaoke_open = true;
                        this.invalidate_each(
                            [
                                crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Karaoke),
                                crate::region_views::Dirty::player_right(),
                                crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Titlebar),
                            ],
                            cx,
                        );
                    })),
            )
        })
        .when(can_apply_tag, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("{pfx}-apply-tag")))
                    .h(p.px(h))
                    .px(p.px(12.5))
                    .rounded(p.r(999.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("tag", 12.5 * p.m.zoom, p.ink))
                    .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "meta.apply_genre_tag")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_track_metadata_tags(&tid_apply);
                        this.invalidate_each(Dirty::meta(), cx);
                    })),
            )
        })
        .into_any_element()
}

/// Renders `ModalKind::TrackMetadata(track_id)`: full track credits, musical specs, liner notes, and lyrics.
pub fn render_track_metadata_body(app: &OrbisApp, track_id: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(tr) = app.track_by_id(track_id).cloned() else {
        return (t(loc, "meta.track_title").into(), div().into_any_element());
    };
    let busy = app.engine_ui.meta.busy_tracks.contains(track_id);
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let meta = app.engine_ui.meta.track_meta.get(track_id).cloned();
    let parsed_lyrics = app.track_parsed_lyrics(track_id);
    let spec = format!("{} · {}-bit / {:.1} kHz · {}", tr.format, tr.bit_depth, f64::from(tr.sample_rate) / 1000.0, format_clock(tr.duration));

    let header = div()
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .child(div().size(p.px(64.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(&tr, p.r(10.0))))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(div().text_size(p.text(17.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tr.title.clone()))
                .child(div().text_size(p.text(12.8)).text_color(p.subtle).truncate().child(format!("{} · {}", tr.artist, tr.album)))
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(spec)),
        );

    let actions = render_track_meta_actions(app, &tr, MetaActionHost::Modal, p, cx);

    let details = match meta {
        Some(ref m) => render_rich_details(m, loc, p, cx),
        None => render_empty_prompt(&tr, busy, anim_secs, loc, p),
    };
    let lyrics_card = parsed_lyrics.map(|(src, parsed)| render_lyrics_preview(parsed, src, loc, p));

    let body = div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(header)
        .child(actions)
        .child(details)
        .when_some(lyrics_card, |el, card| el.child(card))
        .into_any_element();
    (t(loc, "meta.track_lyrics_title").into(), body)
}
