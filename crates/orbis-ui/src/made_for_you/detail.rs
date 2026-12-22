//! Mix detail page: backdrop hero (play / shuffle / save / refresh) over the mix's track list.
use super::cards::{can_refresh, mix_title};
use crate::assets::icon_svg;
use crate::cover::render_mix_backdrop;
use crate::i18n::{t, tf};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::TableScope;
use crate::tracks::page_rows::render_page_table_rows;
use crate::tracks::table_header::render_table_header;
use crate::tracks::table_row::render_filtered_empty;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};

pub fn render_mix_page(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // A mix can vanish while open (library shrank, decade dropped below the minimum).
    let Some(mix) = app.mixes.iter().find(|m| m.key == key) else {
        return div()
            .w_full()
            .pt(p.px(80.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(p.px(14.0))
            .child(div().text_size(p.text(15.0)).text_color(p.subtle).child(t(loc, "mfy.mix_gone")))
            .child(
                div()
                    .id("mix-gone-back")
                    .px(p.px(16.0))
                    .py(p.px(8.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(12.8))
                    .text_color(p.ink)
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).text_color(p.accent))
                    .child(t(loc, "mfy.title"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_made_for_you();
                        this.invalidate(crate::region_views::Dirty::Nav, cx);
                    })),
            )
            .into_any_element();
    };

    let songs: Vec<_> = mix.ids.iter().filter_map(|id| app.track_by_id(id)).collect();
    let is_live = app.session.mix_key.as_deref() == Some(key) && app.is_playing();
    let is_saved = app.session.saved_mix_keys.contains(&mix.key);
    let n = songs.len().to_string();
    let dur = crate::favorites::format_total_duration(songs.iter().map(|t| t.duration).sum());
    let compact = app.layout.content_w < 680.0;
    let title_sz = if compact { 32.0 } else { 46.0 };
    let (k_save, k_ref) = (mix.key.clone(), mix.key.clone());
    let visible = app.mix_rows(&mix.ids);

    let (accent_tint, accent_dim) = crate::hero::backdrop_tints(p);
    let round_btn = |id: &'static str, icon: &'static str, tip: &'static str, on: bool| {
        div()
            .id(id)
            .icon_tip(tip, p)
            .size(p.px(38.0))
            .rounded(p.r(999.0))
            .bg(if on { accent_dim } else { rgba(0x28233199) })
            .border(p.bw())
            .border_color(rgba(0xffffff55))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(accent_dim))
            .child(icon_svg(icon, 15.5 * p.m.zoom, crate::hero::backdrop_ink(p, 0.95)))
    };

    let hero = div()
        .relative()
        .w_full()
        .mt(p.px(42.0))
        .mb(p.px(18.0))
        .rounded(p.r(16.0))
        .overflow_hidden()
        .bg(rgb(0x242032))
        .child(render_mix_backdrop(mix, &crate::genre_art::MIX_ART, &format!("mix-{}", mix_title(mix)), p.r(16.0)))
        // overflow_hidden clips to a square, so the scrim needs its own radius.
        .child(div().absolute().inset_0().rounded(p.r(16.0)).bg(linear_gradient(
            90.0,
            linear_color_stop(rgba(0x0b0a14d8), 0.0),
            linear_color_stop(rgba(0x0b0a1430), 0.85),
        )))
        .child(
            div()
                .relative()
                .px(p.px(if compact { 22.0 } else { 34.0 }))
                .py(p.px(30.0))
                .max_w(p.px(640.0))
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent_tint)
                        .child(icon_svg("audio-lines", 14.0 * p.m.zoom, p.accent))
                        .child(t(loc, "hero.badge")),
                )
                .child(
                    div()
                        // An explicit line height, as in the home hero: without it a wrapped title was sized as one line and its tail overlapped the description.
                        .text_size(p.text(title_sz))
                        .line_height(p.px(title_sz * 1.12))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(crate::hero::backdrop_ink(p, 1.0))
                        .child(crate::hero::mix_title_text(
                            &mix.first,
                            &mix.last,
                            app.engine_ui.theme_metrics.ui_font.clone(),
                            crate::hero::backdrop_ink(p, 1.0),
                            accent_tint,
                        )),
                )
                .child(div().text_size(p.text(14.0)).text_color(crate::hero::backdrop_ink(p, 0.88)).child(mix.description.clone()))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(12.0))
                        .text_color(crate::hero::backdrop_ink(p, 0.7))
                        .when(!mix.genre.is_empty(), |el| el.child(mix.genre.clone()).child("•"))
                        .child(tf(loc, "hero.tracks_dur", &[("n", &n), ("dur", &dur)])),
                )
                .child(
                    div()
                        .mt(p.px(10.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(render_play_shuffle_pill(
                            "mix",
                            Some(play_pause_icon("mix-hero-morph", is_live, 15.5, p.primary_ink).into_any_element()),
                            t(loc, if is_live { "hero.pause" } else { "hero.play" }),
                            t(loc, "genres.shuffle"),
                            !visible.is_empty(),
                            p,
                            // Like the Tracks page: Play and Shuffle take the rows the table shows.
                            |this| this.play_mix_page(None, false),
                            |this| this.play_mix_page(None, true),
                            cx,
                        ))
                        .child(
                            round_btn(
                                "mix-save-btn",
                                if is_saved { "bookmark-check" } else { "bookmark" },
                                t(loc, if is_saved { "modal.remove_favorite" } else { "modal.add_favorite" }),
                                is_saved,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_save_mix(&k_save);
                                this.invalidate(crate::region_views::Dirty::Library, cx);
                            })),
                        )
                        .when(can_refresh(key), |el| {
                            el.child(round_btn("mix-refresh-btn", "refresh-cw", t(loc, "mfy.menu.refresh"), false).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.refresh_mix(&k_ref);
                                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                                },
                            )))
                        }),
                ),
        );

    // Same table as the Tracks page: sort, column search, columns, hover bar; `#` is the mix's own order.
    let row_at = |n: usize| visible.get(n).and_then(|&s| Some((app.track_by_id(mix.ids.get(s)?)?, None)));
    let rows = (!visible.is_empty()).then(|| render_page_table_rows(TableScope::Mix, visible.len(), row_at, app, p, cx));
    let filtered_out = rows.is_none() && !songs.is_empty();

    div()
        .id("mix-detail-page")
        .relative()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(hero)
        .when(!songs.is_empty(), |el| el.child(render_table_header(TableScope::Mix, app, p, cx)))
        .when(filtered_out, |el| el.child(render_filtered_empty(TableScope::Mix, app, p, cx)))
        .when_some(rows, |el, rows| el.child(rows))
        .when(app.mix_table.popover.is_some(), |el| {
            el.child(
                deferred(div().id("mix-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.mix_table.close_popovers();
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }),
                ))
                .with_priority(2),
            )
        })
        .into_any_element()
}
