mod library;
mod system;

use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};

impl OrbisApp {
    pub(crate) fn close_modal_now(&mut self, cx: &mut Context<'_, Self>) {
        self.close_modal();
        self.invalidate_each(Dirty::modal(), cx);
    }
}

pub(crate) fn choice_btn(
    id: impl Into<SharedString>,
    ico: &'static str,
    label: impl Into<SharedString>,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .w_full()
        .px(p.px(12.0))
        .py(p.px(10.0))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_bg))
        .child(icon_svg(ico, 17.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(13.8)).text_color(p.ink).child(label.into()))
        .on_click(cx.listener(move |this, _, _, cx| on_press(this, cx)))
        .into_any_element()
}

pub fn render_modal(app: &OrbisApp, kind: &ModalKind, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let (title, body): (String, AnyElement) = match kind {
        ModalKind::Search => crate::cmd_k_palette::render_cmd_k_body(app, p, cx),
        ModalKind::About => crate::about_modal::render_about_body(app, p, cx),
        ModalKind::AlbumDetail(id) => library::render_album_detail_body(app, id, p, cx),
        ModalKind::TrackOptions(id) => library::render_track_options_body(app, id, p, cx),
        ModalKind::TrackMetadata(id) => crate::metadata_modal::render_track_metadata_body(app, id, p, cx),
        ModalKind::TagEditor(_) => crate::tag_editor_modal::render_tag_editor_body(app, p, cx),
        ModalKind::NewTag => crate::user_tags::render_new_tag_body(app, p, cx),
        ModalKind::NewPlaylist(track_id) => system::render_new_playlist_body(app, track_id.clone(), p, cx),
        ModalKind::SmartPlaylist(ed) => crate::smart_playlist::render_smart_body(app, ed, p, cx),
        ModalKind::AddToPlaylist(track_id) => system::render_add_to_playlist_body(app, track_id, p, cx),
        ModalKind::FidelityLedger => system::render_fidelity_body(app, p, cx),
        ModalKind::FacetLens => crate::lens_drawer::render_lens_body(app, p, cx),
        ModalKind::VersionsLab(ck) => crate::versions_lab::render_versions_lab_body(app, ck, p, cx),
        ModalKind::ReleasePicker(ck) => crate::metadata_panel::render_release_picker_body(app, ck, p, cx),
        ModalKind::RemotePair => crate::remote_pair_modal::render_remote_pair_body(app, p, cx),
        ModalKind::Shortcuts => system::render_shortcuts_body(app, p, cx),
        ModalKind::ProfileEdit => render_profile_edit_body(app, p, cx),
        ModalKind::Confirm(action) => system::render_confirm_body(app, action, p, cx),
    };

    let is_wide = matches!(
        kind,
        ModalKind::About
            | ModalKind::AlbumDetail(_)
            | ModalKind::TrackMetadata(_)
            | ModalKind::Search
            | ModalKind::FacetLens
            | ModalKind::FidelityLedger
            | ModalKind::VersionsLab(_)
            | ModalKind::ReleasePicker(_)
            | ModalKind::TagEditor(_)
            | ModalKind::SmartPlaylist(_)
    );
    let (modal_w, modal_h) = app.layout.modal_size_for(is_wide);
    // Cmd+K keeps one height so the card does not jump while results stream in.
    let is_search = matches!(kind, ModalKind::Search);
    let header_extra = is_search.then(|| crate::cmd_k_palette::render_full_search_btn(app, p, cx));
    div()
        .id("modal-backdrop")
        // Block hover too: hover-opened menus underneath (album sort, ⋯) must not pop over the modal.
        .occlude()
        .absolute()
        .inset_0()
        .bg(p.backdrop)
        .flex()
        .items_center()
        .justify_center()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| this.close_modal_now(cx)))
        .child(
            div()
                .id("modal-card")
                .w(p.px(modal_w))
                .when(is_search, |el| el.h(p.px(modal_h)))
                .when(!is_search, |el| el.max_h(p.px(modal_h)))
                .rounded(p.r(18.0))
                .bg(p.modal)
                .border(p.bw())
                .border_color(p.edge)
                .shadow_lg()
                .flex()
                .flex_col()
                .overflow_hidden()
                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                .child(
                    div()
                        .px(p.px(20.0))
                        .py(p.px(15.0))
                        .border_b(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(p.px(10.0))
                        .child(
                            div().flex_1().min_w(p.px(0.0)).text_size(p.text(19.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(title),
                        )
                        .children(header_extra)
                        .child(
                            div()
                                .id("modal-close")
                                .icon_tip(crate::i18n::t(app.session.locale, "tip.close"), p)
                                .size(p.px(30.0))
                                .flex_shrink_0()
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_bg))
                                .child(icon_svg("x", 16.0 * p.m.zoom, p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| this.close_modal_now(cx))),
                        ),
                )
                .child(
                    div()
                        .id("modal-scroll")
                        .flex_1()
                        .min_h(p.px(0.0))
                        .w_full()
                        .min_w(p.px(0.0))
                        .p(p.px(22.0))
                        .overflow_y_scroll()
                        .overflow_x_hidden()
                        .child(body),
                ),
        )
        .into_any_element()
}

fn render_profile_edit_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(crate::wizard::step_profile::render_profile_fields(app, p, cx))
        .child(
            div().flex().justify_end().child(
                div()
                    .id("profile-edit-save")
                    .h(p.px(38.0))
                    .px(p.px(18.0))
                    .rounded(p.r(10.0))
                    .bg(p.accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(p.text(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent_ink)
                    .cursor_pointer()
                    .child(crate::i18n::t(loc, "wizard.profile.save"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.user_profile.display_name = this.wizard.name_buf.trim().to_string();
                        this.user_profile.avatar = this.wizard.avatar.clone();
                        this.save_user_profile();
                        this.close_modal_now(cx);
                    })),
            ),
        )
        .into_any_element();
    (crate::i18n::t(loc, "wizard.profile.edit_title").to_string(), body)
}
