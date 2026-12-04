//! Extra Listening Room modules (library stats, recently played, top artists, top rated),
//! each toggled from Settings > Home modules (`LayoutSlots::home_*`).
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{PlayHistoryEntry, Track};
use std::collections::HashSet;

mod artists;
mod stats;

const RECENT_MAX: usize = 12;
const RECENT_CARD_MIN_W: f32 = 200.0;
const ARTISTS_N: usize = 8;
const RATED_N: usize = 6;

/// Renders the enabled modules (in display order) for the Home stage.
pub fn render_home_modules(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let s = app.session.slots;
    let mut out = Vec::new();
    if s.home_artists || s.home_stats {
        want_facts(app, cx);
    }
    let facts = app.pages.home_facts();
    if facts.is_some_and(|f| f.tracks == 0) {
        return out;
    }
    if s.home_recent
        && let Some(el) = render_recent(app, p, cx)
    {
        out.push(el);
    }
    if s.home_artists
        && let Some(el) = facts.and_then(|f| artists::render_top_artists(app, f, p, cx))
    {
        out.push(el);
    }
    if s.home_rated
        && let Some(el) = render_top_rated(app, p, cx)
    {
        out.push(el);
    }
    if s.home_stats
        && let Some(f) = facts
    {
        out.push(stats::render_stats(app, f, p));
    }
    if !out.is_empty() {
        out.push(div().h(px(56.0)).flex_shrink_0().into_any_element());
    }
    out
}

/// Asks for the library facts once per catalog change and per new play (the top artists rank by the history).
fn want_facts(app: &OrbisApp, cx: &mut Context<'_, OrbisApp>) {
    let h = &app.session.play_history;
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (h.len(), h.first().map(|e| e.id), h.last().map(|e| e.id)).hash(&mut hasher);
        hasher.finish()
    };
    if !app.pages.home_facts_stale(key) {
        return;
    }
    let played: Vec<String> = h.iter().map(|e| e.track_id.clone()).collect();
    after_render(cx, move |pages, cx| pages.want_home_facts(key, played, ARTISTS_N, cx));
}

fn section(title: &'static str, sub: Option<String>, p: Palette, body: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .flex_shrink_0()
        .mt(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(div().text_size(px(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(title))
                .when_some(sub, |el, s| el.child(div().text_size(px(12.5)).text_color(p.muted).child(s))),
        )
        .child(body)
        .into_any_element()
}

/// Most recent first, one entry per track.
fn recent_track_ids(history: &[PlayHistoryEntry], n: usize) -> Vec<&str> {
    let mut sorted: Vec<&PlayHistoryEntry> = history.iter().collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.played_at_unix));
    let mut seen = HashSet::new();
    sorted.into_iter().map(|e| e.track_id.as_str()).filter(|id| seen.insert(*id)).take(n).collect()
}

fn render_recent(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    let mut tracks: Vec<&Track> = recent_track_ids(&app.session.play_history, RECENT_MAX).into_iter().filter_map(|id| app.track_by_id(id)).collect();
    if tracks.is_empty() {
        return None;
    }
    // Only full rows (max two), so the grid never ends with a lone orphan card.
    let cols = (((app.layout.content_w + 12.0) / (RECENT_CARD_MIN_W + 12.0)) as usize).clamp(1, 6);
    let keep = if tracks.len() >= cols * 2 {
        cols * 2
    } else if tracks.len() >= cols {
        cols
    } else {
        tracks.len()
    };
    tracks.truncate(keep);
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    let cur = app.current_track().map(|t| t.id.as_str());
    let cards = tracks.iter().enumerate().map(|(i, tr)| {
        let ids = ids.clone();
        let live = cur == Some(tr.id.as_str());
        div()
            .id(SharedString::from(format!("home-recent-{}", tr.id)))
            .group("home-recent")
            .flex_1()
            .min_w(px(RECENT_CARD_MIN_W))
            .h(px(64.0))
            .p(px(7.0))
            .pr(px(12.0))
            .rounded(px(12.0))
            .bg(if live { p.active_glass } else { p.card })
            .border_1()
            .border_color(if live { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(px(11.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(div().size(px(50.0)).rounded(px(8.0)).overflow_hidden().flex_shrink_0().child(render_track_cover(tr, p.r(8.0))))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tr.title.clone()))
                    .child(div().text_size(px(11.8)).text_color(p.muted).truncate().child(tr.artist.clone())),
            )
            .child(div().flex_shrink_0().when(!live, |el| el.opacity(0.0).group_hover("home-recent", |s| s.opacity(1.0))).child(icon_svg(
                if live { "audio-lines" } else { "play-fill" },
                13.0,
                p.accent,
            )))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.start_queue(ids.clone(), i, t(this.session.locale, "home.recent_title"), None);
                this.invalidate(crate::region_views::Dirty::Queue, cx);
            }))
            .into_any_element()
    });
    Some(section(t(loc, "home.recent_title"), None, p, div().w_full().flex().flex_wrap().gap(px(12.0)).children(cards)))
}

fn render_top_rated(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    // Pick the top `RATED_N` rated ids before touching `TrackCache` so thousands of 4★+ tracks don't thrash it.
    let mut keys: Vec<(&str, u8)> = app.session.ratings.iter().filter(|&(_, &r)| r >= 4).filter_map(|(k, &r)| Some((k.strip_prefix("t:")?, r))).collect();
    if keys.is_empty() {
        return None;
    }
    let total = keys.len();
    keys.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    keys.truncate(RATED_N);
    let mut rated: Vec<(&Track, u8)> = keys.into_iter().filter_map(|(id, r)| Some((app.track_by_id(id)?, r))).collect();
    if rated.is_empty() {
        return None;
    }
    rated.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.title.cmp(&b.0.title)));
    let ids: Vec<String> = rated.iter().map(|(tr, _)| tr.id.clone()).collect();
    let rows = rated.iter().enumerate().map(|(i, (tr, r))| {
        let ids = ids.clone();
        let stars = (1..=5u8).map(|k| icon_svg(if k <= *r { "star-fill" } else { "star" }, 11.5, if k <= *r { p.accent } else { p.muted }).into_any_element());
        div()
            .id(SharedString::from(format!("home-rated-{}", tr.id)))
            .w_full()
            .h(px(52.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
            .child(div().w(px(18.0)).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(format!("{}", i + 1)))
            .child(div().size(px(38.0)).rounded(px(6.0)).overflow_hidden().flex_shrink_0().child(render_track_cover(tr, p.r(6.0))))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                    .child(div().text_size(px(11.8)).text_color(p.muted).truncate().child(tr.artist.clone())),
            )
            .child(div().flex().gap(px(2.0)).flex_shrink_0().children(stars))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.start_queue(ids.clone(), i, t(this.session.locale, "home.rated_title"), None);
                this.invalidate(crate::region_views::Dirty::Queue, cx);
            }))
            .into_any_element()
    });
    Some(section(
        t(loc, "home.rated_title"),
        Some(tf(loc, "modal.tracks_count", &[("n", &total.to_string())])),
        p,
        div().w_full().p(px(6.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge).flex().flex_col().children(rows),
    ))
}

#[cfg(test)]
mod tests {
    use super::recent_track_ids;
    use orbis_types::PlayHistoryEntry;

    fn e(id: &str, at: u64) -> PlayHistoryEntry {
        PlayHistoryEntry { id: at, track_id: id.into(), played_at_unix: at, played_pct: 100, duration: 1.0 }
    }

    #[test]
    fn recent_is_newest_first_and_unique() {
        let h = vec![e("a", 1), e("b", 2), e("a", 3), e("c", 4)];
        assert_eq!(recent_track_ids(&h, 6), vec!["c", "a", "b"]);
        assert_eq!(recent_track_ids(&h, 2), vec!["c", "a"]);
    }
}
