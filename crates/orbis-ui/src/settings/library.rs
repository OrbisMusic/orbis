mod backup_card;
mod cards;

use super::section_card;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};

pub fn render_library_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let (album_count, track_count) = app.pages.facets().map_or((0, 0), |f| (f.albums as usize, f.total as usize));
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let playlist_count = app.session.playlists.len();
    let fav_count = app.session.liked.len();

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
            .child(div().text_size(p.text(22.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(value.to_string()))
            .child(div().mt(p.px(3.0)).text_size(p.text(11.8)).text_color(p.muted).child(t(loc, label)))
    };

    let stats_strip = div()
        .w_full()
        .flex()
        .gap(p.px(12.0))
        .child(stat_tile("nav.albums", album_count))
        .child(stat_tile("nav.tracks", track_count))
        .child(stat_tile("settings.stat_playlists", playlist_count))
        .child(stat_tile("nav.favorites", fav_count));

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
        .child(icon_svg("folder", 14.0 * p.m.zoom, p.primary_ink))
        .child(
            div()
                .text_size(p.text(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(loc, if app.importing { "settings.scanning" } else { "settings.scan_now" })),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.import_library_folders(cx);
            this.invalidate(crate::region_views::Dirty::Library, cx);
            this.invalidate_each(crate::region_views::Dirty::settings(), cx);
        }));

    // Undo for "Remove from Orbis only": forget the skip list and rescan.
    let n_removed = app.session.removed_tracks.len().to_string();
    let restore_btn = div()
        .id("set-restore-removed")
        .h(p.px(34.0))
        .px(p.px(15.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .text_color(p.ink)
        .flex()
        .items_center()
        .gap(p.px(7.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("undo-2", 14.0 * p.m.zoom, p.ink))
        .child(div().text_size(p.text(12.5)).font_weight(FontWeight::SEMIBOLD).child(tf(loc, "library.restore_removed", &[("n", &n_removed)])))
        .on_click(cx.listener(|this, _, _, cx| {
            this.session.removed_tracks.clear();
            this.persist();
            this.import_library_folders(cx);
            this.invalidate(crate::region_views::Dirty::Library, cx);
            this.invalidate_each(crate::region_views::Dirty::settings(), cx);
        }));

    let add_btn = div()
        .id("set-add-folder")
        .h(p.px(34.0))
        .px(p.px(15.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(p.edge)
        .text_color(p.ink)
        .flex()
        .items_center()
        .gap(p.px(7.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("plus", 14.0 * p.m.zoom, p.ink))
        .child(div().text_size(p.text(12.5)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "settings.add_folder")))
        .on_click(cx.listener(|this, _, _, cx| this.add_library_folders(cx)));

    let folder_row = |idx: usize, path: &std::path::Path| {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(12.0))
            .flex()
            .items_center()
            .gap(p.px(12.0))
            .border_b(p.bw())
            .border_color(p.row_border)
            .child(
                div()
                    .size(p.px(36.0))
                    .rounded(p.r(10.0))
                    .bg(Rgba { a: 0.14, ..p.accent })
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(icon_svg("folder", 18.0 * p.m.zoom, p.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(name))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).truncate().child(path.display().to_string())),
            )
            .child(
                div()
                    .id(("set-rm-folder", idx))
                    .icon_tip(t(app.session.locale, "widgets.remove"), p)
                    .size(p.px(28.0))
                    .rounded(p.r(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.canvas))
                    .child(icon_svg("x", 13.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.remove_library_folder(idx);
                        this.invalidate(crate::region_views::Dirty::Library, cx);
                        this.invalidate_each(crate::region_views::Dirty::settings(), cx);
                    })),
            )
            .into_any_element()
    };

    let mut folder_rows: Vec<AnyElement> = app.session.library_folders.iter().enumerate().map(|(i, f)| folder_row(i, f)).collect();
    if folder_rows.is_empty() {
        folder_rows.push(
            div()
                .w_full()
                .px(p.px(16.0))
                .py(p.px(14.0))
                .border_b(p.bw())
                .border_color(p.row_border)
                .text_size(p.text(12.5))
                .text_color(p.muted)
                .child(t(loc, "settings.no_folders"))
                .into_any_element(),
        );
    }
    folder_rows.push(
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(12.0))
            .flex()
            .justify_end()
            .gap(p.px(10.0))
            .when(!app.session.removed_tracks.is_empty() && !app.importing, |el| el.child(restore_btn))
            .child(add_btn)
            .child(scan_btn)
            .into_any_element(),
    );

    let (tags_card, ident_card, storage_card) = cards::render_extra_cards(app, p, cx);

    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(stats_strip)
        .child(section_card(t(loc, "settings.sec.watched"), folder_rows, p))
        .child(tags_card)
        .child(ident_card)
        .child(storage_card)
        .child(backup_card::render_backup_card(app, p, cx))
        .into_any_element()
}
