use super::choice_btn;
use crate::i18n::{t, tf};
use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::state::{ConfirmAction, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

mod fidelity;
mod shortcuts;

pub use fidelity::render_fidelity_body;
pub use shortcuts::render_shortcuts_body;

pub fn render_new_playlist_body(app: &OrbisApp, track_id: Option<String>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(div().text_size(p.text(13.0)).text_color(p.subtle).child(t(loc, "modal.create_playlist_hint")))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(10.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .text_size(p.text(14.0))
                .flex()
                .child(crate::text_field::field_text(&app.input_text, t(loc, "modal.create_playlist_placeholder"), true, 16.0, p)),
        )
        .child(
            div()
                .id("confirm-create-pl")
                .w(p.px(156.0))
                .h(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(p.text(13.2))
                .child(t(loc, "modal.create_playlist_btn"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name =
                        if this.input_text.trim().is_empty() { t(this.session.locale, DEFAULT_NEW_PLAYLIST_NAME).into() } else { this.input_text.clone() };
                    this.create_playlist(&name, track_id.clone());
                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                    this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::Nav], cx);
                })),
        )
        .into_any_element();
    (t(loc, "modal.create_playlist_title").into(), body)
}

pub fn render_confirm_body(app: &OrbisApp, action: &ConfirmAction, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let (title, msg) = match action {
        ConfirmAction::DeleteTag(id) => {
            let name = app.user_tags_view.tags.iter().find(|tg| &tg.id == id).map_or("", |tg| tg.name.as_str());
            (t(loc, "tip.delete_tag"), tf(loc, "confirm.delete_tag_body", &[("name", name)]))
        }
        ConfirmAction::DeletePlaylist(key) => {
            let name = app.session.playlists.iter().find(|pl| &pl.key == key).map_or("", |pl| pl.name.as_str());
            (t(loc, "playlist.delete"), tf(loc, "confirm.delete_playlist_body", &[("name", name)]))
        }
        ConfirmAction::ClearListenLater => {
            (t(loc, "later.clear_all"), tf(loc, "confirm.clear_later_body", &[("n", &app.session.listen_later.len().to_string())]))
        }
        ConfirmAction::RemoveTracks(ids) => (t(loc, "library.delete_files"), tf(loc, "confirm.remove_tracks_body", &[("n", &ids.len().to_string())])),
    };
    let forget_ids = match action {
        ConfirmAction::RemoveTracks(ids) => Some(ids.clone()),
        _ => None,
    };
    let action = action.clone();
    let pill = |id: &'static str| {
        div()
            .id(id)
            .h(p.px(38.0))
            .px(p.px(18.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(p.text(13.2))
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(16.0))
        .child(div().text_size(p.text(14.0)).text_color(p.ink).child(msg))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(p.px(10.0))
                .child(
                    pill("confirm-cancel")
                        .border(p.bw())
                        .border_color(p.edge)
                        .text_color(p.ink)
                        .hover(|s| s.bg(p.active_bg))
                        .child(t(loc, "common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_modal_now(cx))),
                )
                .when_some(forget_ids, |el, ids| {
                    el.child(
                        pill("confirm-forget")
                            .border(p.bw())
                            .border_color(p.edge)
                            .text_color(p.ink)
                            .hover(|s| s.bg(p.active_bg))
                            .child(t(loc, "library.forget"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal();
                                this.remove_library_tracks(ids.clone(), false);
                                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                                this.invalidate(crate::region_views::Dirty::Library, cx);
                            })),
                    )
                })
                .child(pill("confirm-ok").bg(p.danger).text_color(gpui::rgb(0xffffff)).child(title).on_click(cx.listener(move |this, _, _, cx| {
                    this.run_confirmed(action.clone());
                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                    this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::Queue, crate::region_views::Dirty::Nav], cx);
                }))),
        )
        .into_any_element();
    (title.into(), body)
}

pub fn render_add_to_playlist_body(app: &OrbisApp, track_id: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let tid = track_id.to_string();
    let mut rows = Vec::with_capacity(app.session.playlists.len());
    for pl in app.session.playlists.iter().filter(|pl| pl.smart.is_none()) {
        let (key, name, has, t_copy) = (pl.key.clone(), pl.name.clone(), pl.songs.contains(&tid), tid.clone());
        rows.push(choice_btn(
            format!("add-pl-{key}"),
            if has { "check" } else { "list-music" },
            name.clone(),
            p,
            move |this, cx| {
                if let Some(target) = this.session.playlists.iter_mut().find(|x| x.key == key)
                    && !target.songs.contains(&t_copy)
                {
                    target.songs.push(t_copy.clone());
                    this.mark_persist_dirty();
                    this.toast_success(tf(this.session.locale, "toast.added_to_playlist", &[("name", &name)]));
                }
                this.close_modal();
                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
            },
            cx,
        ));
    }
    (t(loc, "modal.add_to_playlist").into(), div().flex().flex_col().gap(p.px(4.0)).children(rows).into_any_element())
}
