mod hero;

pub use hero::render_empty_hero;

use super::state::RadioAddField;
use crate::assets::icon_svg;
use crate::cover::cover_palette;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, rgb, rgba,
};
use orbis_types::RadioStation;

pub fn render_station_row(app: &OrbisApp, idx: usize, st: &RadioStation, is_saved_list: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let active = app.radio_player.active_id() == Some(st.id.as_str());
    let already_saved = app.has_saved_station(&st.id, &st.stream_url);
    let (c1, c2, ang) = cover_palette(&st.id);
    let (st_play, st_save, id_del) = (st.clone(), st.clone(), st.id.clone());

    div()
        .id(SharedString::from(format!("radio-row-{is_saved_list}-{idx}")))
        .w_full()
        .px(p.px(12.0))
        .py(p.px(10.0))
        .rounded(p.r(11.0))
        .bg(if active { p.active_glass } else { p.card })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(42.0))
                .rounded(p.r(9.0))
                .flex_shrink_0()
                .bg(linear_gradient(ang, linear_color_stop(rgb(c1), 0.0), linear_color_stop(rgb(c2), 1.0)))
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("radio", 19.0 * p.m.zoom, rgba(0xffffffe8))),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active { p.accent } else { p.ink })
                        .truncate()
                        .child(st.name.clone()),
                )
                .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(format!("{} · {}", st.genre, st.location))),
        )
        .child(
            div()
                .px(p.px(8.0))
                .py(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .text_size(p.text(10.6))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(st.codec.clone()),
        )
        .child(
            div()
                .id(SharedString::from(format!("radio-play-{is_saved_list}-{idx}")))
                .h(p.px(32.0))
                .px(p.px(13.0))
                .rounded(p.r(999.0))
                .bg(if active { p.accent } else { p.active_glass })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg(if active { "stop-fill" } else { "play-fill" }, 11.5 * p.m.zoom, if active { p.primary_ink } else { p.ink }))
                .child(
                    div()
                        .text_size(p.text(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active { p.primary_ink } else { p.ink })
                        .child(t(loc, if active { "radio.stop" } else { "radio.play" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_or_toggle_radio(&st_play);
                    this.invalidate_each([Dirty::Transport, Dirty::Track, Dirty::Toast], cx);
                })),
        )
        .child(if is_saved_list {
            div()
                .id(SharedString::from(format!("radio-del-{idx}")))
                .icon_tip(t(loc, "widgets.remove"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("trash-2", 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.remove_radio_station(&id_del, None);
                    this.invalidate_each([Dirty::Transport, Dirty::Toast], cx);
                }))
                .into_any_element()
        } else {
            div()
                .id(SharedString::from(format!("radio-save-{idx}")))
                .h(p.px(30.0))
                .px(p.px(11.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .bg(if already_saved { p.badge_bg } else { rgba(0x00000000) })
                .border_color(if already_saved { p.badge_border } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(if already_saved { "check" } else { "plus" }, 12.5 * p.m.zoom, if already_saved { p.accent } else { p.ink }))
                .child(
                    div()
                        .text_size(p.text(11.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if already_saved { p.accent } else { p.ink })
                        .child(t(loc, if already_saved { "playlist.added_btn" } else { "playlist.add_btn" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if already_saved {
                        this.remove_radio_station(&st_save.id, Some(&st_save.stream_url));
                    } else {
                        this.save_radio_station(st_save.clone());
                    }
                    this.invalidate_each([Dirty::Transport, Dirty::Toast], cx);
                }))
                .into_any_element()
        })
        .into_any_element()
}

pub fn render_add_station_form(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.radio_view;
    let field_box = |id: &'static str, field: RadioAddField, val: &str, ph: &'static str, cx: &mut Context<'_, OrbisApp>| {
        let active = st.active_field == Some(field);
        div()
            .id(id)
            .flex_1()
            .min_w(p.px(160.0))
            .h(p.px(34.0))
            .px(p.px(11.0))
            .rounded(p.r(8.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_pointer()
            .child(crate::text_field::field_text(val, ph, active, 14.0, p).text_size(p.text(12.4)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.radio_view.filter_active = false;
                this.radio_view.active_field = Some(field);
                this.invalidate(Dirty::stage_page(), cx);
            }))
    };

    div()
        .w_full()
        .mb(p.px(16.0))
        .p(p.px(16.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.add_station")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .child(field_box("radio-f-name", RadioAddField::Name, &st.draft_name, t(loc, "radio.name_placeholder"), cx))
                .child(field_box("radio-f-url", RadioAddField::Url, &st.draft_url, t(loc, "radio.url_placeholder"), cx))
                .child(field_box("radio-f-genre", RadioAddField::Genre, &st.draft_genre, t(loc, "radio.genre_placeholder"), cx)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .id("radio-submit-btn")
                        .h(p.px(32.0))
                        .px(p.px(15.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(12.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "settings.ai_save"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.submit_custom_radio_station();
                            this.invalidate_each([Dirty::stage_page(), Dirty::Toast], cx);
                        })),
                )
                .child(
                    div()
                        .id("radio-cancel-btn")
                        .h(p.px(32.0))
                        .px(p.px(13.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(12.4))
                        .text_color(p.subtle)
                        .child(t(loc, "common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.radio_view.close_add_form();
                            this.invalidate(Dirty::stage_page(), cx);
                        })),
                ),
        )
        .into_any_element()
}
