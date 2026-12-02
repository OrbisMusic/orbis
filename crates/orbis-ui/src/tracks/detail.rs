use super::detail_tabs::{render_credits_tab, render_tracks_tab};
use super::state::{TrackDetailTab, format_spec_label};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, rgba};
use orbis_types::{Track, format_clock};

mod header;

pub fn render_track_detail(app: &OrbisApp, tr: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|c| c.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let active_tab = app.tracks_view.detail_tab;
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);

    let (fmt_tag, fmt_detail) = format_spec_label(tr);
    let spec_line = format!("{fmt_tag} · {fmt_detail}");
    let genre = crate::genre_catalog::resolve_track_genre(tr);

    let mut strip_items: Vec<String> = vec![format_clock(tr.duration), spec_line.clone(), genre];
    if let Some(m) = meta {
        if let Some(bpm) = m.bpm {
            strip_items.push(format!("{bpm:.0} BPM"));
        }
        if let Some(ref k) = m.musical_key
            && !k.trim().is_empty()
        {
            strip_items.push(k.clone());
        }
        if let Some(yr) = m.release_year {
            strip_items.push(yr.to_string());
        }
    } else if let Some((_, bpm, key)) = app.engine_ui.meta.measured.as_ref().filter(|(id, ..)| *id == tr.id) {
        // No AI metadata yet: the analyzer's own BPM/key still show.
        strip_items.extend(bpm.map(|b| format!("{b:.0} BPM")).into_iter().chain(key.clone()));
    }

    let header_card = header::render_track_detail_header(app, tr, spec_line, cur_id, is_live, p, cx);

    let tab_btn = |id: &'static str, label: &'static str, tab: TrackDetailTab, cx: &mut Context<'_, OrbisApp>| {
        let on = active_tab == tab;
        div()
            .id(id)
            .px(p.px(14.0))
            .py(p.px(8.0))
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(6.0))
            .text_size(p.text(12.0))
            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if on { p.ink } else { p.muted })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .child(div().w(p.px(28.0)).h(p.px(2.5)).rounded(p.r(999.0)).bg(if on { p.accent } else { rgba(0x00000000) }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tracks_view.detail_tab = tab;
                this.invalidate(crate::region_views::Dirty::Pages, cx);
            }))
    };

    let tab_body = match active_tab {
        TrackDetailTab::Tracks => render_tracks_tab(app, tr, cur_id, is_live, p, cx),
        TrackDetailTab::Credits => render_credits_tab(app, tr, p, cx),
    };

    div()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        // No w_full: a % width here collapsed to content width on the tall Credits tab; column stretch fills instead.
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(p.px(10.0))
                .text_size(p.text(12.2))
                .text_color(p.muted)
                .child(strip_items.join("  ·  ")),
        )
        .child(
            div()
                .border_b(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_center()
                .gap(p.px(12.0))
                .child(tab_btn("trd-tab-tracks", crate::i18n::t(loc, "track.tab_tracks"), TrackDetailTab::Tracks, cx))
                .child(tab_btn("trd-tab-credits", crate::i18n::t(loc, "track.tab_credits"), TrackDetailTab::Credits, cx)),
        )
        .child(tab_body)
        .into_any_element()
}
