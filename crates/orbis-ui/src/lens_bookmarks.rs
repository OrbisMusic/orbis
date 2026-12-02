mod cache;

pub use cache::{QUICK_USER_TAGS, UiIpcCache, suggest_bookmark_name};

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{OrbisCommand, OrbisResponse};

/// Renders Dynamic Bookmarks strip, active Credit filter chip, and 3-state (+Tag / -Tag) Custom User Tag filters.
pub fn render_bookmarks_and_tags_section(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let criteria = &app.engine_ui.lens_criteria;
    let (bookmarks, user_tags) = {
        let mut cache = app.engine_ui.ipc_cache.borrow_mut();
        (cache.bookmarks(&app.audio).unwrap_or_default(), cache.user_tags(&app.audio).unwrap_or_default())
    };

    let mut bm_pills: Vec<AnyElement> = bookmarks
        .into_iter()
        .enumerate()
        .map(|(i, bm)| {
            let active = bm.criteria == *criteria;
            let crit_apply = bm.criteria.clone();
            let id_del = bm.id.clone();
            div()
                .h(p.px(27.0))
                .pl(p.px(10.0))
                .pr(p.px(6.0))
                .rounded(p.r(999.0))
                .bg(if active { p.active_bg } else { p.card })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .child(
                    div()
                        .id(("lens-bm-apply", i))
                        .cursor_pointer()
                        .text_size(p.text(11.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if active { p.accent } else { p.ink })
                        .child(bm.name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.engine_ui.lens_criteria = crit_apply.clone();
                            this.refresh_lens();
                            this.invalidate_each(Dirty::lens(), cx);
                        })),
                )
                .child(
                    div()
                        .id(("lens-bm-del", i))
                        .icon_tip(t(loc, "widgets.remove"), p)
                        .size(p.px(16.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 10.0 * p.m.zoom, p.muted))
                        .on_click(cx.listener(move |this, _, _, _| {
                            this.audio.request(OrbisCommand::DeleteLensBookmark { id: id_del.clone() }, |app, r, cx| {
                                app.engine_ui.ipc_cache.borrow_mut().bookmarks = if let OrbisResponse::Bookmarks(list) = r { Some(Some(list)) } else { None };
                                app.invalidate_each(Dirty::lookups(), cx);
                            });
                        })),
                )
                .into_any_element()
        })
        .collect();

    bm_pills.push(
        div()
            .id("lens-bm-save")
            .h(p.px(27.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(icon_svg("plus", 11.0 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "lens.save_bookmark")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_current_lens_bookmark();
                this.invalidate_each(Dirty::lens(), cx);
            }))
            .into_any_element(),
    );

    let tag_pills: Vec<AnyElement> = user_tags
        .into_iter()
        .take(12)
        .map(|b| {
            let tag = b.label.clone();
            let inc = criteria.include_tags.iter().any(|t| t.eq_ignore_ascii_case(&tag));
            let exc = criteria.exclude_tags.iter().any(|t| t.eq_ignore_ascii_case(&tag));
            let prefix = if inc {
                "+"
            } else if exc {
                "-"
            } else {
                "#"
            };
            let (bg, bd, fg) = if inc {
                (p.active_bg, p.accent, p.accent)
            } else if exc {
                (gpui::rgba(0xef444424), gpui::rgba(0xef4444cc), gpui::rgba(0xf87171ff))
            } else {
                (p.canvas, p.edge, p.subtle)
            };
            let tag_click = tag.clone();
            div()
                .id(SharedString::from(format!("lens-tag-{tag}")))
                .px(p.px(10.0))
                .py(p.px(4.0))
                .rounded(p.r(999.0))
                .bg(bg)
                .border(p.bw())
                .border_color(bd)
                .text_size(p.text(11.4))
                .text_color(fg)
                .cursor_pointer()
                .child(format!("{prefix}{tag} ({})", b.count))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let c = &mut this.engine_ui.lens_criteria;
                    if let Some(pos) = c.include_tags.iter().position(|x| x.eq_ignore_ascii_case(&tag_click)) {
                        c.include_tags.remove(pos);
                        c.exclude_tags.push(tag_click.clone());
                    } else if let Some(pos) = c.exclude_tags.iter().position(|x| x.eq_ignore_ascii_case(&tag_click)) {
                        c.exclude_tags.remove(pos);
                    } else {
                        c.include_tags.push(tag_click.clone());
                    }
                    this.refresh_lens();
                    this.invalidate_each(Dirty::lens(), cx);
                }))
                .into_any_element()
        })
        .collect();

    let credit_chip = criteria.credit_person.clone().map(|person| {
        div()
            .id("lens-clear-credit")
            .px(p.px(10.0))
            .py(p.px(4.5))
            .rounded(p.r(999.0))
            .bg(p.active_bg)
            .border(p.bw())
            .border_color(p.accent)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tf(
                loc,
                "lens.credit_filter",
                &[("person", &person)],
            )))
            .child(icon_svg("x", 11.0 * p.m.zoom, p.accent))
            .on_click(cx.listener(|this, _, _, cx| {
                this.engine_ui.lens_criteria.credit_person = None;
                this.refresh_lens();
                this.invalidate_each(Dirty::lens(), cx);
            }))
    });

    div()
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.bookmarks_label")))
                .children(bm_pills),
        )
        .when_some(credit_chip, |el, chip| el.child(div().flex().child(chip)))
        .when(!tag_pills.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.tags_label")))
                    .children(tag_pills),
            )
        })
        .into_any_element()
}
