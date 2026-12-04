use super::super::{ROW_H, SpotlightHit};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px, rgb,
};
use orbis_types::LocaleId;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_hit_row(
    i: usize,
    hit: &SpotlightHit,
    selected: bool,
    cmd_held: bool,
    app: &OrbisApp,
    handle: &Entity<OrbisApp>,
    p: Palette,
    loc: LocaleId,
) -> Option<AnyElement> {
    let (thumb, title, subtitle, kind_badge) = hit_parts(hit, app, p, loc)?;
    let h = handle.clone();
    Some(
        div()
            .id(SharedString::from(format!("spot-{i}")))
            .h(px(ROW_H))
            .flex_shrink_0()
            .px(px(12.0))
            .mx(px(8.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .when(selected, |el| el.bg(Rgba { a: 0.18, ..p.accent }))
            .hover(|el| el.bg(Rgba { a: 0.10, ..p.accent }))
            .child(thumb)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().w_full().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(title))
                    .when(!subtitle.is_empty(), |el| el.child(div().w_full().text_size(px(12.0)).text_color(p.muted).truncate().child(subtitle))),
            )
            .when_some(kind_badge, |el, badge| el.child(badge_pill(badge, p)))
            .when(cmd_held && i < 9, |el| el.child(badge_pill(format!("⌘{}", i + 1), p)))
            .on_click(move |_, _, cx| {
                h.update(cx, |a, cx| {
                    a.activate_spotlight_hit(i);
                    cx.notify();
                });
            })
            .into_any_element(),
    )
}

fn hit_parts(hit: &SpotlightHit, app: &OrbisApp, p: Palette, loc: LocaleId) -> Option<(AnyElement, String, String, Option<String>)> {
    match hit {
        SpotlightHit::Track(id) => {
            let tr = app.track_by_id(id)?;
            let thumb = div().size(px(36.0)).flex_shrink_0().child(crate::cover::render_track_cover(tr, px(6.0))).into_any_element();
            Some((thumb, tr.title.clone(), format!("{} · {}", tr.artist, tr.album), None))
        }
        SpotlightHit::Artist { name, track_count, album_count, lead_id, .. } => {
            let thumb = lead_or_icon(app, lead_id, "mic-vocal", true, p);
            let sub = format!("{} · {}", albums_label(loc, *album_count), tracks_label(loc, *track_count));
            Some((thumb, name.clone(), sub, Some(t(loc, "spotlight.kind.artist").to_string())))
        }
        SpotlightHit::Album { title, artist, track_count, lead_id, .. } => {
            let thumb = lead_or_icon(app, lead_id, "disc-3", false, p);
            let sub = if artist.is_empty() { tracks_label(loc, *track_count) } else { format!("{artist} · {}", tracks_label(loc, *track_count)) };
            Some((thumb, title.clone(), sub, Some(t(loc, "spotlight.kind.album").to_string())))
        }
        SpotlightHit::Genre { name, track_count, album_count, lead_id } => {
            let thumb = lead_or_icon(app, lead_id, "sparkles", false, p);
            let sub = format!("{} · {}", albums_label(loc, *album_count), tracks_label(loc, *track_count));
            Some((thumb, name.clone(), sub, Some(t(loc, "spotlight.kind.genre").to_string())))
        }
        SpotlightHit::UserTag { name, color_hex, track_count, .. } => {
            let thumb = div()
                .size(px(36.0))
                .flex_shrink_0()
                .rounded(px(8.0))
                .bg(rgb(*color_hex))
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("tag-fill", 16.0, gpui::rgba(0xffffffea)))
                .into_any_element();
            Some((thumb, name.clone(), tracks_label(loc, *track_count as u64), Some(t(loc, "spotlight.kind.tag").to_string())))
        }
        SpotlightHit::Playlist { name, track_count, is_smart, .. } => {
            let thumb = icon_box(if *is_smart { "sparkles" } else { "list-music" }, false, p);
            let badge = t(loc, if *is_smart { "spotlight.kind.smart_playlist" } else { "spotlight.kind.playlist" }).to_string();
            Some((thumb, name.clone(), tracks_label(loc, *track_count as u64), Some(badge)))
        }
        SpotlightHit::Action(action) => {
            let thumb = icon_box(action.icon_name(), false, p);
            Some((thumb, t(loc, action.label_key()).to_string(), String::new(), Some(t(loc, "spotlight.kind.action").to_string())))
        }
    }
}

fn lead_or_icon(app: &OrbisApp, lead_id: &str, icon: &'static str, round: bool, p: Palette) -> AnyElement {
    if !lead_id.is_empty()
        && let Some(tr) = app.track_by_id(lead_id)
    {
        return div().size(px(36.0)).flex_shrink_0().child(crate::cover::render_track_cover(tr, px(if round { 18.0 } else { 6.0 }))).into_any_element();
    }
    icon_box(icon, round, p)
}

fn icon_box(icon: &'static str, round: bool, p: Palette) -> AnyElement {
    div()
        .size(px(36.0))
        .flex_shrink_0()
        .rounded(px(if round { 18.0 } else { 8.0 }))
        .bg(p.badge_bg)
        .border_1()
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg(icon, 16.0, p.accent))
        .into_any_element()
}

fn badge_pill(label: String, p: Palette) -> gpui::Div {
    div()
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .bg(p.badge_bg)
        .border_1()
        .border_color(p.badge_border)
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.subtle)
        .child(label)
}

fn tracks_label(loc: LocaleId, n: u64) -> String {
    tf(loc, "spotlight.count.tracks", &[("n", &n.to_string())])
}

fn albums_label(loc: LocaleId, n: u64) -> String {
    tf(loc, "spotlight.count.albums", &[("n", &n.to_string())])
}
