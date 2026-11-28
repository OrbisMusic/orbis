use super::choice_btn;
use crate::i18n::{t, tf};
use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::LocaleId;

mod fidelity;
mod stage;

pub use fidelity::render_fidelity_body;

pub fn render_new_playlist_body(
    app: &OrbisApp,
    track_id: Option<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(
            div()
                .text_size(p.text(13.0))
                .text_color(p.subtle)
                .child(t(loc, "modal.create_playlist_hint")),
        )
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
                .text_color(if app.input_text.is_empty() {
                    p.muted
                } else {
                    p.ink
                })
                .child(if app.input_text.is_empty() {
                    t(loc, "modal.create_playlist_placeholder").into()
                } else {
                    app.input_text.clone()
                }),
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
                    let name = if this.input_text.trim().is_empty() {
                        DEFAULT_NEW_PLAYLIST_NAME.into()
                    } else {
                        this.input_text.clone()
                    };
                    this.create_playlist(&name, track_id.clone());
                    cx.notify();
                })),
        )
        .into_any_element();
    (t(loc, "modal.create_playlist_title").into(), body)
}

pub fn render_add_to_playlist_body(
    app: &OrbisApp,
    track_id: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let tid = track_id.to_string();
    let mut rows = Vec::with_capacity(app.session.playlists.len());
    for pl in &app.session.playlists {
        let (key, name, has, t_copy) = (
            pl.key.clone(),
            pl.name.clone(),
            pl.songs.contains(&tid),
            tid.clone(),
        );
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
                    this.persist();
                    this.toast_success(tf(
                        this.session.locale,
                        "toast.added_to_playlist",
                        &[("name", &name)],
                    ));
                }
                this.close_modal();
                cx.notify();
            },
            cx,
        ));
    }
    (
        t(loc, "modal.add_to_playlist").into(),
        div()
            .flex()
            .flex_col()
            .gap(p.px(4.0))
            .children(rows)
            .into_any_element(),
    )
}

pub fn render_shortcuts_body(
    loc: LocaleId,
    mono_font: &gpui::SharedString,
    p: Palette,
) -> (String, AnyElement) {
    let pairs = [
        ("shortcut.settings", "⌘ ,"),
        ("shortcut.search", "⌘ K"),
        ("shortcut.play", "Space"),
        ("shortcut.seek", "← / →"),
        ("shortcut.mute", "M"),
        ("shortcut.mini_player", "⌘ ⇧ M"),
        ("shortcut.reset", "⌘ ⇧ R"),
        ("shortcut.close", "Esc"),
    ];
    let rows = pairs.into_iter().map(|(key, k)| {
        div()
            .py(p.px(9.0))
            .border_b(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(p.text(13.5))
                    .text_color(p.subtle)
                    .child(t(loc, key)),
            )
            .child(
                div()
                    .font_family(mono_font.clone())
                    .px(p.px(7.0))
                    .py(p.px(2.0))
                    .rounded(p.r(4.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(11.5))
                    .text_color(p.ink)
                    .child(k),
            )
    });
    (
        t(loc, "modal.shortcuts_title").into(),
        div().flex().flex_col().children(rows).into_any_element(),
    )
}
