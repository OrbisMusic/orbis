//! Extra Listening Room modules (library stats, recently played, top artists, top rated),
//! each toggled from Settings > Home modules (`LayoutSlots::home_*`).
use crate::artists::card::render_artist_avatar;
use crate::artists::state::artist_key;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, point, prelude::*, px,
};
use orbis_types::{PlayHistoryEntry, Track};
use std::collections::{HashMap, HashSet};

const RECENT_MAX: usize = 12;
const RECENT_CARD_MIN_W: f32 = 200.0;
const ARTISTS_N: usize = 8;
const RATED_N: usize = 6;

/// Renders the enabled modules (in display order) for the Home stage.
pub fn render_home_modules(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let s = app.session.slots;
    let mut out = Vec::new();
    if app.tracks.is_empty() {
        return out;
    }
    if s.home_recent
        && let Some(el) = render_recent(app, p, cx)
    {
        out.push(el);
    }
    if s.home_artists
        && let Some(el) = render_top_artists(app, p, cx)
    {
        out.push(el);
    }
    if s.home_rated
        && let Some(el) = render_top_rated(app, p, cx)
    {
        out.push(el);
    }
    if s.home_stats {
        out.push(render_stats(app, p));
    }
    if !out.is_empty() {
        out.push(div().h(px(56.0)).flex_shrink_0().into_any_element());
    }
    out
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
    sorted.sort_by(|a, b| b.played_at_unix.cmp(&a.played_at_unix));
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
                cx.notify();
            }))
            .into_any_element()
    });
    Some(section(t(loc, "home.recent_title"), None, p, div().w_full().flex().flex_wrap().gap(px(12.0)).children(cards)))
}

fn render_top_artists(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    let mut plays: HashMap<String, usize> = HashMap::new();
    for e in &app.session.play_history {
        if let Some(tr) = app.track_by_id(&e.track_id) {
            *plays.entry(artist_key(&tr.artist)).or_default() += 1;
        }
    }
    let groups = app.artist_groups();
    let fp = crate::tracks::TracksViewState::tracks_fingerprint(&app.tracks, app.tracks_rev);
    let history_key = (app.session.play_history.len(), app.session.play_history.last().map(|e| e.id));
    let top = app.top_artists_cache.get((fp, history_key), || {
        let mut order: Vec<usize> =
            (0..groups.len()).filter(|&i| !groups[i].name.is_empty() && !groups[i].name.eq_ignore_ascii_case("unknown artist")).collect();
        // Most played first; library size breaks ties (and ranks everything before any history exists).
        let score = |i: usize| (plays.get(&groups[i].key).copied().unwrap_or(0), groups[i].tracks.len(), std::cmp::Reverse(i));
        let n = ARTISTS_N.min(order.len());
        if n > 0 && n < order.len() {
            order.select_nth_unstable_by(n - 1, |&a, &b| score(b).cmp(&score(a)));
        }
        order.truncate(n);
        order.sort_by(|&a, &b| score(b).cmp(&score(a)));
        order
    });
    if top.is_empty() {
        return None;
    }
    let items = top.iter().map(|&gi| {
        let g = &groups[gi];
        let lead = &app.tracks[g.lead];
        let name = g.name.clone();
        let n = plays.get(&g.key).copied().unwrap_or(0);
        let meta =
            if n > 0 { tf(loc, "home.artist_plays", &[("n", &n.to_string())]) } else { tf(loc, "modal.tracks_count", &[("n", &g.tracks.len().to_string())]) };
        div()
            .id(SharedString::from(format!("home-artist-{}", g.key)))
            .w(px(104.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(7.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .child(
                div()
                    .rounded(px(999.0))
                    .p(px(3.0))
                    .border_2()
                    .border_color(Rgba { a: 0.0, ..p.accent })
                    .hover(|s| s.border_color(p.accent))
                    .child(render_artist_avatar(&g.monogram, &lead.id, lead.cover_path.as_deref(), 84.0, p)),
            )
            .child(div().max_w(px(104.0)).text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(g.name.clone()))
            .child(div().text_size(px(11.0)).text_color(p.muted).child(meta))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_artist_detail(&name);
                cx.notify();
            }))
            .into_any_element()
    });
    Some(section(t(loc, "home.artists_title"), None, p, div().id("home-artists-row").w_full().flex().gap(px(14.0)).overflow_x_scroll().children(items)))
}

fn render_top_rated(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    // Walk the ratings, not the library: a few rated tracks among a million.
    let mut rated: Vec<(&Track, u8)> =
        app.session.ratings.iter().filter(|&(_, &r)| r >= 4).filter_map(|(k, &r)| Some((app.track_by_id(k.strip_prefix("t:")?)?, r))).collect();
    if rated.is_empty() {
        return None;
    }
    rated.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.title.cmp(&b.0.title)));
    let total = rated.len();
    rated.truncate(RATED_N);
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
                cx.notify();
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

#[derive(Clone, Copy, Default)]
struct LibraryStats {
    tracks: usize,
    albums: usize,
    artists: usize,
    hours: f64,
    hires_pct: u32,
    favorites: usize,
}

thread_local! {
    /// Catalog fingerprint → stats; a full pass over 300K tracks is too slow for every frame.
    static STATS: std::cell::Cell<(u64, LibraryStats)> = std::cell::Cell::new((0, LibraryStats::default()));
}

fn library_stats(app: &OrbisApp) -> LibraryStats {
    let tr = &app.tracks;
    let fp = crate::tracks::state::TracksViewState::tracks_fingerprint(tr, app.tracks_rev).max(1);
    let (key, cached) = STATS.get();
    if key == fp {
        return LibraryStats { favorites: app.session.liked.len(), ..cached };
    }
    let hires = tr.iter().filter(|t| !t.is_lossy && (t.sample_rate > 48_000 || t.bit_depth > 16)).count();
    let stats = LibraryStats {
        tracks: tr.len(),
        albums: app.album_cache.groups(tr, app.tracks_rev).len(),
        artists: tr.iter().map(|t| artist_key(&t.artist)).collect::<HashSet<_>>().len(),
        hours: tr.iter().map(|t| t.duration).sum::<f64>() / 3600.0,
        hires_pct: if tr.is_empty() { 0 } else { (hires * 100 / tr.len()) as u32 },
        favorites: app.session.liked.len(),
    };
    STATS.set((fp, stats));
    stats
}

fn render_stats(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let s = library_stats(app);
    // Each tile gets its own hue so the row reads as a set, not six copies.
    let tiles: [(&str, String, &'static str, Rgba); 6] = [
        ("music-2", s.tracks.to_string(), "home.stat_tracks", p.accent),
        ("disc-3", s.albums.to_string(), "home.stat_albums", gpui::rgb(0x7c5cff)),
        ("users", s.artists.to_string(), "home.stat_artists", gpui::rgb(0x14b8a6)),
        ("clock-check", format!("{:.1}h", s.hours), "home.stat_hours", gpui::rgb(0xf59e0b)),
        ("audio-lines", format!("{}%", s.hires_pct), "home.stat_hires", gpui::rgb(0x22c55e)),
        ("heart-fill", s.favorites.to_string(), "home.stat_favorites", gpui::rgb(0xf43f5e)),
    ];
    let cards = tiles.into_iter().map(|(icon, value, label, hue)| {
        let glow = |a: f32| Rgba { a, ..hue };
        div()
            .relative()
            .overflow_hidden()
            .flex_1()
            .min_w(px(140.0))
            .px(px(16.0))
            .pt(px(16.0))
            .pb(px(18.0))
            .rounded(px(18.0))
            .bg(linear_gradient(160.0, linear_color_stop(glow(0.20), 0.0), linear_color_stop(glow(0.04), 1.0)))
            .border_1()
            .border_color(glow(0.22))
            .shadow(vec![BoxShadow { color: glow(0.18).into(), offset: point(px(0.0), px(10.0)), blur_radius: px(24.0), spread_radius: px(-8.0) }])
            .hover(|st| st.border_color(glow(0.6)).bg(linear_gradient(160.0, linear_color_stop(glow(0.30), 0.0), linear_color_stop(glow(0.08), 1.0))))
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Oversized faded watermark icon bleeding off the corner.
            .child(div().absolute().right(px(-14.0)).bottom(px(-18.0)).opacity(0.10).child(icon_svg(icon, 84.0, hue)))
            .child(
                div()
                    .size(px(36.0))
                    .rounded(px(12.0))
                    .bg(linear_gradient(135.0, linear_color_stop(hue, 0.0), linear_color_stop(glow(0.70), 1.0)))
                    .shadow(vec![BoxShadow { color: glow(0.45).into(), offset: point(px(0.0), px(4.0)), blur_radius: px(12.0), spread_radius: px(-2.0) }])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_svg(icon, 17.0, gpui::rgb(0xffffff))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(30.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(value))
                    .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(t(loc, label))),
            )
            .into_any_element()
    });
    section(t(loc, "home.stats_title"), None, p, div().w_full().flex().flex_wrap().gap(px(14.0)).pb(px(12.0)).children(cards))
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
