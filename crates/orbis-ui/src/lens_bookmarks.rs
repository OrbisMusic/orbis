use crate::assets::icon_svg;
use crate::core_facade::CoreAudioFacade;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{AlbumEdition, AlbumGraphDetails, FacetBucket, LensBookmark, LensCriteria, OrbisCommand, OrbisResponse};

pub const QUICK_USER_TAGS: &[&str] = &["Late Night", "Reference", "Audiophile", "Chill", "Workout"];

/// Per-view IPC read cache preventing blocking SQLite RPCs from firing on every 30-120Hz GPUI render frame.
#[derive(Default)]
pub struct UiIpcCache {
    pub bookmarks: Option<Vec<LensBookmark>>,
    pub user_tags: Option<Vec<FacetBucket>>,
    pub track_tags: Option<(String, Vec<String>)>,
    pub album_graph: Option<(String, AlbumGraphDetails)>,
    pub album_editions: Option<(String, Vec<AlbumEdition>)>,
}

impl UiIpcCache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn bookmarks(&mut self, audio: &CoreAudioFacade) -> Vec<LensBookmark> {
        self.bookmarks
            .get_or_insert_with(|| match audio.send(OrbisCommand::ListLensBookmarks) {
                OrbisResponse::Bookmarks(l) => l,
                _ => Vec::new(),
            })
            .clone()
    }

    pub fn user_tags(&mut self, audio: &CoreAudioFacade) -> Vec<FacetBucket> {
        self.user_tags
            .get_or_insert_with(|| match audio.send(OrbisCommand::ListUserTags) {
                OrbisResponse::Tags(l) => l,
                _ => Vec::new(),
            })
            .clone()
    }

    pub fn track_tags(&mut self, audio: &CoreAudioFacade, track_id: &str) -> Vec<String> {
        if self.track_tags.as_ref().is_none_or(|(k, _)| k != track_id) {
            let list = match audio.send(OrbisCommand::ListTrackTags { track_id: track_id.to_string() }) {
                OrbisResponse::TrackTags(t) => t,
                _ => Vec::new(),
            };
            self.track_tags = Some((track_id.to_string(), list));
        }
        self.track_tags.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    }

    pub fn album_graph(&mut self, audio: &CoreAudioFacade, key: &str, track_ids: &[String]) -> AlbumGraphDetails {
        if self.album_graph.as_ref().is_none_or(|(k, _)| k != key) {
            let g = match audio.send(OrbisCommand::GetAlbumGraph { track_ids: track_ids.to_vec() }) {
                OrbisResponse::AlbumGraph(d) => d,
                _ => AlbumGraphDetails::default(),
            };
            self.album_graph = Some((key.to_string(), g));
        }
        self.album_graph.as_ref().map(|(_, g)| g.clone()).unwrap_or_default()
    }

    pub fn album_editions(&mut self, audio: &CoreAudioFacade, cluster_key: &str) -> Vec<AlbumEdition> {
        if self.album_editions.as_ref().is_none_or(|(k, _)| k != cluster_key) {
            let eds = match audio.send(OrbisCommand::ListEditions { cluster_key: Some(cluster_key.to_string()) }) {
                OrbisResponse::Editions(l) => l,
                _ => Vec::new(),
            };
            self.album_editions = Some((cluster_key.to_string(), eds));
        }
        self.album_editions.as_ref().map(|(_, e)| e.clone()).unwrap_or_default()
    }
}

impl OrbisApp {
    pub fn open_credit_lens(&mut self, person: &str) {
        self.engine_ui.lens_criteria =
            LensCriteria { credit_person: Some(person.to_string()), exclude_hidden: true, online_only: true, limit: 50, ..Default::default() };
        self.refresh_lens();
        self.modal = Some(ModalKind::FacetLens);
    }

    pub fn save_current_lens_bookmark(&mut self) {
        let name = suggest_bookmark_name(&self.engine_ui.lens_criteria, self.session.locale);
        let criteria = self.engine_ui.lens_criteria.clone();
        if let OrbisResponse::Bookmarks(list) = self.audio.send(OrbisCommand::SaveLensBookmark { name: name.clone(), criteria }) {
            self.engine_ui.ipc_cache.borrow_mut().bookmarks = Some(list);
            self.toast_success(tf(self.session.locale, "lens.toast_bookmark_saved", &[("name", &name)]));
        }
    }

    pub fn toggle_track_user_tag(&mut self, track_id: &str, tag: &str, currently_attached: bool) {
        if let OrbisResponse::TrackTags(list) =
            self.audio.send(OrbisCommand::SetTrackTag { track_id: track_id.to_string(), tag: tag.to_string(), attached: !currently_attached })
        {
            let mut cache = self.engine_ui.ipc_cache.borrow_mut();
            cache.track_tags = Some((track_id.to_string(), list));
            cache.user_tags = None;
        }
        self.refresh_user_tags();
        let key = if currently_attached { "lens.toast_tag_removed" } else { "lens.toast_tag_added" };
        self.notify_toast(tf(self.session.locale, key, &[("tag", tag)]));
    }
}

pub fn suggest_bookmark_name(c: &LensCriteria, loc: orbis_types::LocaleId) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ref person) = c.credit_person {
        parts.push(person.clone());
    }
    for g in c.include_genres.iter().take(2) {
        parts.push(g.clone());
    }
    for tag in c.include_tags.iter().take(2) {
        parts.push(format!("#{tag}"));
    }
    if c.min_sample_rate.is_some_and(|r| r >= 88_200) {
        parts.push(t(loc, "tracks.focus_hires").into());
    }
    if c.min_dr.or(c.min_lra).is_some_and(|d| d >= 12.0) {
        parts.push("DR12+".into());
    }
    if !c.exclude_formats.is_empty() {
        parts.push(t(loc, "tracks.focus_lossless").into());
    }
    if parts.is_empty() { t(loc, "lens.all_online").into() } else { parts.join(" · ") }
}

/// Renders Dynamic Bookmarks strip, active Credit filter chip, and 3-state (+Tag / -Tag) Custom User Tag filters.
pub fn render_bookmarks_and_tags_section(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let criteria = &app.engine_ui.lens_criteria;
    let (bookmarks, user_tags) = {
        let mut cache = app.engine_ui.ipc_cache.borrow_mut();
        (cache.bookmarks(&app.audio), cache.user_tags(&app.audio))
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
                            cx.notify();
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let OrbisResponse::Bookmarks(list) = this.audio.send(OrbisCommand::DeleteLensBookmark { id: id_del.clone() }) {
                                this.engine_ui.ipc_cache.borrow_mut().bookmarks = Some(list);
                            } else {
                                this.engine_ui.ipc_cache.borrow_mut().bookmarks = None;
                            }
                            cx.notify();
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
                    cx.notify();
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
                cx.notify();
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
