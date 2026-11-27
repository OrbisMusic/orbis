use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{LensCriteria, OrbisCommand, OrbisResponse};

pub const QUICK_USER_TAGS: &[&str] = &["Late Night", "Reference", "Audiophile", "Chill", "Workout"];

impl OrbisApp {
    pub fn open_credit_lens(&mut self, person: &str) {
        self.engine_ui.lens_criteria = LensCriteria {
            credit_person: Some(person.to_string()),
            exclude_hidden: true,
            online_only: true,
            limit: 50,
            ..Default::default()
        };
        self.refresh_lens();
        self.modal = Some(ModalKind::FacetLens);
    }

    pub fn save_current_lens_bookmark(&mut self) {
        let name = suggest_bookmark_name(&self.engine_ui.lens_criteria);
        let criteria = self.engine_ui.lens_criteria.clone();
        if matches!(
            self.audio.send(OrbisCommand::SaveLensBookmark { name: name.clone(), criteria }),
            OrbisResponse::Bookmarks(_)
        ) {
            self.toast_success(tf(self.session.locale, "lens.toast_bookmark_saved", &[("name", &name)]));
        }
    }

    pub fn toggle_track_user_tag(&mut self, track_id: &str, tag: &str, currently_attached: bool) {
        let _ = self.audio.send(OrbisCommand::SetTrackTag {
            track_id: track_id.to_string(),
            tag: tag.to_string(),
            attached: !currently_attached,
        });
        self.refresh_user_tags();
        let key = if currently_attached { "lens.toast_tag_removed" } else { "lens.toast_tag_added" };
        self.notify_toast(tf(self.session.locale, key, &[("tag", tag)]));
    }
}

pub fn suggest_bookmark_name(c: &LensCriteria) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ref person) = c.credit_person { parts.push(person.clone()); }
    for g in c.include_genres.iter().take(2) { parts.push(g.clone()); }
    for tag in c.include_tags.iter().take(2) { parts.push(format!("#{tag}")); }
    if c.min_sample_rate.is_some_and(|r| r >= 88_200) { parts.push("Hi-Res".into()); }
    if c.min_dr.or(c.min_lra).is_some_and(|d| d >= 12.0) { parts.push("DR12+".into()); }
    if !c.exclude_formats.is_empty() { parts.push("Lossless".into()); }
    if parts.is_empty() { "All Online".into() } else { parts.join(" · ") }
}

/// Renders Dynamic Bookmarks strip, active Credit filter chip, and 3-state (+Tag / -Tag) Custom User Tag filters.
pub fn render_bookmarks_and_tags_section(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let criteria = &app.engine_ui.lens_criteria;
    let bookmarks = match app.audio.send(OrbisCommand::ListLensBookmarks) {
        OrbisResponse::Bookmarks(list) => list,
        _ => Vec::new(),
    };
    let user_tags = match app.audio.send(OrbisCommand::ListUserTags) {
        OrbisResponse::Tags(list) => list,
        _ => Vec::new(),
    };

    let mut bm_pills: Vec<AnyElement> = bookmarks
        .into_iter()
        .enumerate()
        .map(|(i, bm)| {
            let active = bm.criteria == *criteria;
            let crit_apply = bm.criteria.clone();
            let id_del = bm.id.clone();
            div()
                .h(px(27.0)).pl(px(10.0)).pr(px(6.0)).rounded(px(999.0))
                .bg(if active { p.active_bg } else { p.card })
                .border_1().border_color(if active { p.accent } else { p.edge })
                .flex().items_center().gap(px(6.0))
                .child(
                    div()
                        .id(("lens-bm-apply", i))
                        .cursor_pointer().text_size(px(11.4)).font_weight(FontWeight::MEDIUM)
                        .text_color(if active { p.accent } else { p.ink })
                        .child(bm.name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.engine_ui.lens_criteria = crit_apply.clone();
                            this.refresh_lens();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id(("lens-bm-del", i))
                        .size(px(16.0)).rounded(px(999.0)).flex().items_center().justify_center()
                        .cursor_pointer().hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 10.0, p.muted))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = this.audio.send(OrbisCommand::DeleteLensBookmark { id: id_del.clone() });
                            cx.notify();
                        })),
                )
                .into_any_element()
        })
        .collect();

    bm_pills.push(
        div()
            .id("lens-bm-save")
            .h(px(27.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.badge_bg).border_1().border_color(p.badge_border)
            .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
            .child(icon_svg("plus", 11.0, p.accent))
            .child(div().text_size(px(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "lens.save_bookmark")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_current_lens_bookmark();
                cx.notify();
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
            let prefix = if inc { "+" } else if exc { "-" } else { "#" };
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
                .px(px(10.0)).py(px(4.0)).rounded(px(999.0))
                .bg(bg).border_1().border_color(bd).text_size(px(11.4)).text_color(fg).cursor_pointer()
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
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let credit_chip = criteria.credit_person.clone().map(|person| {
        div()
            .id("lens-clear-credit")
            .px(px(10.0)).py(px(4.5)).rounded(px(999.0))
            .bg(p.active_bg).border_1().border_color(p.accent)
            .flex().items_center().gap(px(6.0)).cursor_pointer()
            .child(div().text_size(px(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tf(loc, "lens.credit_filter", &[("person", &person)])))
            .child(icon_svg("x", 11.0, p.accent))
            .on_click(cx.listener(|this, _, _, cx| {
                this.engine_ui.lens_criteria.credit_person = None;
                this.refresh_lens();
                cx.notify();
            }))
    });

    div()
        .flex().flex_col().gap(px(8.0))
        .child(
            div().flex().flex_wrap().items_center().gap(px(6.0))
                .child(div().text_size(px(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.bookmarks_label")))
                .children(bm_pills),
        )
        .when_some(credit_chip, |el, chip| el.child(div().flex().child(chip)))
        .when(!tag_pills.is_empty(), |el| {
            el.child(
                div().flex().flex_wrap().items_center().gap(px(6.0))
                    .child(div().text_size(px(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.tags_label")))
                    .children(tag_pills),
            )
        })
        .into_any_element()
}
