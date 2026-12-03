use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::LocaleId;

/// Title-bar "Refresh Sync" (left of the karaoke ✕): only while karaoke shows plain, unsynced lyrics.
pub fn render_refresh_sync_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let cur = app.current_track()?;
    let (_, parsed) = app.track_parsed_lyrics(&cur.id)?;
    if parsed.synced {
        return None;
    }
    let loc = app.session.locale;
    let busy = app.engine_ui.meta.busy_tracks.contains(&cur.id);
    if !app.is_ai_configured() && !busy {
        return None;
    }
    let tid = cur.id.clone();
    Some(
        div()
            .id("kar-sync-ai")
            .h(p.px(28.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(icon_svg(if busy { "stop-fill" } else { "sparkles" }, 11.5 * p.m.zoom, p.accent))
            .child(
                div()
                    .text_size(p.text(11.4))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.accent)
                    .child(t(loc, if busy { "radio.stop" } else { "karaoke.refresh_sync" })),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.engine_ui.meta.busy_tracks.contains(&tid) {
                    this.stop_track_metadata_ai(&tid, cx);
                } else {
                    this.generate_track_metadata_ai(tid.clone(), false, cx);
                    this.invalidate_each(Dirty::meta(), cx);
                }
            }))
            .into_any_element(),
    )
}

pub(super) fn render_no_lyrics(track_id: &str, busy: bool, ai_ready: bool, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let tid = track_id.to_string();
    div()
        .w_full()
        .py(p.px(48.0))
        .px(p.px(24.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(12.0))
        .child(icon_svg("mic-vocal", 30.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "karaoke.none")))
        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(t(loc, "karaoke.none_hint")))
        .when(ai_ready || busy, |el| {
            el.child(
                div()
                    .id("kar-fetch-btn")
                    .mt(p.px(4.0))
                    .h(p.px(36.0))
                    .px(p.px(18.0))
                    .rounded(p.r(999.0))
                    .bg(p.primary_btn)
                    .text_color(p.primary_ink)
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .child(icon_svg(if busy { "stop-fill" } else { "sparkles" }, 13.5 * p.m.zoom, p.primary_ink))
                    .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, if busy { "radio.stop" } else { "karaoke.fetch" })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.engine_ui.meta.busy_tracks.contains(&tid) {
                            this.stop_track_metadata_ai(&tid, cx);
                        } else {
                            this.generate_track_metadata_ai(tid.clone(), false, cx);
                            this.invalidate_each(Dirty::meta(), cx);
                        }
                    })),
            )
        })
        .into_any_element()
}
