use super::super::state::{artist_key, artist_monogram};
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};

pub(super) fn section_title(text: impl Into<SharedString>, icon: &'static str, p: Palette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(icon_svg(icon, 15.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(text.into()))
        .into_any_element()
}

pub(super) fn card(p: Palette) -> gpui::Div {
    div().w_full().p(p.px(18.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().flex_col().gap(p.px(12.0))
}

pub(super) fn prose(text: &str, p: Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .children(
            text.split("\n\n")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|para| div().text_size(p.text(13.4)).line_height(p.px(21.0)).text_color(p.ink).child(para.to_string())),
        )
        .into_any_element()
}

pub(super) fn link_btn(id: impl Into<SharedString>, label: &str, url: String, icon: &'static str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(p.px(28.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg(icon, 12.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label.to_string()))
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
        .into_any_element()
}

/// Name chips; names that are artists in the library open that artist's page.
pub(super) fn artist_chips(prefix: &str, names: &[String], app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(p.px(8.0))
        .children(names.iter().take(12).enumerate().map(|(i, name)| {
            let key = artist_key(name);
            let in_library = app.pages.artist_named(&key);
            let chip = div()
                .id(gpui::ElementId::Name(format!("{prefix}-{i}").into()))
                .px(p.px(11.0))
                .py(p.px(5.0))
                .rounded(p.r(999.0))
                .bg(if in_library { p.badge_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if in_library { p.badge_border } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .when(in_library, |el| el.child(icon_svg("play-fill", 9.0 * p.m.zoom, p.accent)))
                .child(div().text_size(p.text(12.0)).text_color(if in_library { p.accent } else { p.ink }).child(name.clone()));
            if in_library {
                chip.cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.artists_view.selected_artist = Some(key.clone());
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }))
                    .into_any_element()
            } else {
                chip.into_any_element()
            }
        }))
        .into_any_element()
}

pub(super) fn bullet_list(items: &[String], p: Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .children(items.iter().take(10).map(|s| {
            div()
                .flex()
                .items_start()
                .gap(p.px(9.0))
                .child(div().mt(p.px(7.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).line_height(p.px(19.0)).text_color(p.ink).child(s.clone()))
        }))
        .into_any_element()
}

pub(super) fn fact_row(label: String, value: String, p: Palette) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_start()
        .justify_between()
        .gap(p.px(12.0))
        .py(p.px(7.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .child(div().text_size(p.text(11.8)).text_color(p.subtle).flex_shrink_0().child(label))
        .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).text_right().child(value))
        .into_any_element()
}

/// One band member: monogram, name, role/instrument; opens the member's page when they are in the library.
pub(super) fn member_row(i: usize, name: &str, detail: Option<String>, app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let key = artist_key(name);
    let in_library = app.pages.artist_named(&key);
    let row = div()
        .id(gpui::ElementId::Name(format!("art-member-{i}").into()))
        .w_full()
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .p(p.px(6.0))
        .rounded(p.r(10.0))
        .child(
            div()
                .size(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .text_size(p.text(12.5))
                .font_weight(FontWeight::BOLD)
                .text_color(p.accent)
                .child(artist_monogram(name)),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(div().truncate().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(name.to_string()))
                .when_some(detail, |el, d| el.child(div().truncate().text_size(p.text(11.8)).text_color(p.subtle).child(d))),
        );
    if in_library {
        row.cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.artists_view.selected_artist = Some(key.clone());
                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
            }))
            .into_any_element()
    } else {
        row.into_any_element()
    }
}

pub(super) fn small_label(text: impl Into<SharedString>, p: Palette) -> AnyElement {
    div().text_size(p.text(10.8)).font_weight(FontWeight::BOLD).text_color(p.muted).child(text.into()).into_any_element()
}
