use super::{section_card, setting_row};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_logic::group_albums;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, px,
};
use orbis_db::OrbisStore;

pub fn render_library_tab(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let album_count = group_albums(&app.tracks).len();
    let track_count = app.tracks.len();
    let playlist_count = app.session.playlists.len();
    let fav_count = app.session.liked.len();

    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let stat_tile = |label: &'static str, value: usize| {
        div()
            .flex_1()
            .p(p.px(14.0))
            .rounded(p.r(12.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(p.text(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(value.to_string()),
            )
            .child(
                div()
                    .mt(p.px(3.0))
                    .text_size(p.text(11.8))
                    .text_color(p.muted)
                    .child(t(loc, label)),
            )
    };

    let stats_strip = div()
        .w_full()
        .flex()
        .gap(p.px(12.0))
        .child(stat_tile("nav.albums", album_count))
        .child(stat_tile("nav.tracks", track_count))
        .child(stat_tile("settings.stat_playlists", playlist_count))
        .child(stat_tile("nav.favorites", fav_count));

    let music_dir = dirs::audio_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Music")))
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| "~/Music".into());

    let scan_btn = div()
        .id("set-scan-music")
        .h(p.px(34.0))
        .px(p.px(15.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .gap(p.px(7.0))
        .cursor_pointer()
        .opacity(if app.importing { 0.6 } else { 1.0 })
        .hover(|s| s.opacity(0.9))
        .child(icon_svg("folder", 14.0 * z, p.primary_ink))
        .child(
            div()
                .text_size(p.text(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(
                    loc,
                    if app.importing {
                        "settings.scanning"
                    } else {
                        "settings.scan_now"
                    },
                )),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.import_default_music_folder(cx);
            cx.notify();
        }));

    let watched_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(14.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(
                    div()
                        .size(p.px(36.0))
                        .rounded(p.r(10.0))
                        .bg(Rgba {
                            a: 0.14,
                            ..p.accent
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("folder", 18.0 * z, p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(t(loc, "settings.watched_folder")),
                        )
                        .child(
                            div()
                                .mt(p.px(2.0))
                                .font_family(mono.clone())
                                .text_size(p.text(12.0))
                                .text_color(p.muted)
                                .truncate()
                                .child(music_dir),
                        ),
                ),
        )
        .child(scan_btn)
        .into_any_element();

    let support_dir = OrbisStore::app_support_dir();
    let db_path = support_dir.join("orbis.sqlite").display().to_string();
    let locale_dir = support_dir.join("locales").display().to_string();

    let path_badge = |text: String| {
        div()
            .max_w(p.px(330.0))
            .px(p.px(10.0))
            .py(p.px(5.0))
            .rounded(p.r(7.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .font_family(mono.clone())
            .text_size(p.text(11.4))
            .text_color(p.subtle)
            .truncate()
            .child(text)
            .into_any_element()
    };

    let storage_card = section_card(
        t(loc, "settings.sec.storage"),
        vec![
            setting_row(
                t(loc, "settings.db_location"),
                t(loc, "settings.db_location_desc"),
                path_badge(db_path),
                false,
                p,
            ),
            setting_row(
                t(loc, "settings.locales_dir"),
                t(loc, "settings.locales_dir_desc"),
                path_badge(locale_dir),
                true,
                p,
            ),
        ],
        p,
    );

    div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(stats_strip)
        .child(section_card(
            t(loc, "settings.sec.watched"),
            vec![watched_row],
            p,
        ))
        .child(storage_card)
        .into_any_element()
}
