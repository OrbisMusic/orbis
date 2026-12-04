use super::super::{section_card, setting_row};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};

pub(super) fn render_extra_cards(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (AnyElement, AnyElement, AnyElement) {
    let loc = app.session.locale;
    let paths = orbis_types::OrbisPaths::current();
    let db_path = paths.db_file.display().to_string();
    let locale_dir = paths.locales.display().to_string();

    let path_badge = |text: String| {
        div()
            .max_w(p.px(330.0))
            .px(p.px(10.0))
            .py(p.px(5.0))
            .rounded(p.r(7.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .text_size(p.text(11.4))
            .text_color(p.subtle)
            .truncate()
            .child(text)
            .into_any_element()
    };

    let sep_chips = div().flex().gap(p.px(6.0)).children(orbis_types::SEPARATOR_CHOICES.into_iter().map(|sep| {
        let on = app.session.extra_separators.iter().any(|s| s == sep);
        div()
            .id(SharedString::from(format!("set-sep-{sep}")))
            .min_w(p.px(30.0))
            .h(p.px(28.0))
            .px(p.px(9.0))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if on { p.active_bg } else { p.canvas })
            .border(p.bw())
            .border_color(if on { p.accent } else { p.edge })
            .text_size(p.text(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if on { p.accent } else { p.subtle })
            .child(sep)
            .on_click(cx.listener(move |this, _, _, cx| {
                let seps = &mut this.session.extra_separators;
                if let Some(i) = seps.iter().position(|s| s == sep) {
                    seps.remove(i);
                } else {
                    seps.push(sep.to_string());
                }
                // The handle that holds this Mac's writer applies them for this process (also beside a remote core).
                drop(this.audio.handle().post(orbis_types::OrbisCommand::SetExtraSeparators { separators: this.session.extra_separators.clone() }));
                // Unchanged files are skipped by the next scan; forget the scan time so every file is re-read.
                this.session.last_library_scan_unix = 0;
                this.persist();
                let loc = this.session.locale;
                this.notify_toast(t(loc, "settings.separators_toast"));
                this.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            }))
    }));
    let tags_card = section_card(
        t(loc, "settings.sec.tags"),
        vec![setting_row(t(loc, "settings.separators"), t(loc, "settings.separators_desc"), sep_chips.into_any_element(), true, p)],
        p,
    );

    let acoustid_active = app.ai_ui.active_field == Some(crate::settings::ai_state::AiInputField::AcoustIdKey);
    let acoustid_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(super::super::ai_engine::editable_input(
            "set-acoustid-input",
            crate::settings::ai_state::AiInputField::AcoustIdKey,
            app.ai_ui.acoustid_draft.clone(),
            t(loc, if app.ai_ui.acoustid_saved { "settings.acoustid_saved_placeholder" } else { "settings.acoustid_placeholder" }).into(),
            acoustid_active,
            true,
            p,
            cx,
        ))
        .child(super::super::ai_engine::pill_btn("set-acoustid-save", t(loc, "settings.ai_save").into(), true, p, |a, cx| a.save_acoustid_key(cx), cx))
        .when(app.ai_ui.acoustid_saved, |el| {
            el.child(super::super::ai_engine::pill_btn(
                "set-acoustid-clear",
                t(loc, "settings.ai_clear").into(),
                false,
                p,
                |a, cx| a.clear_acoustid_key(cx),
                cx,
            ))
        });
    let discogs_active = app.ai_ui.active_field == Some(crate::settings::ai_state::AiInputField::DiscogsToken);
    let discogs_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(super::super::ai_engine::editable_input(
            "set-discogs-input",
            crate::settings::ai_state::AiInputField::DiscogsToken,
            app.ai_ui.discogs_draft.clone(),
            t(loc, if app.ai_ui.discogs_saved { "settings.discogs_saved_placeholder" } else { "settings.discogs_placeholder" }).into(),
            discogs_active,
            true,
            p,
            cx,
        ))
        .child(super::super::ai_engine::pill_btn("set-discogs-save", t(loc, "settings.ai_save").into(), true, p, |a, cx| a.save_discogs_token(cx), cx))
        .when(app.ai_ui.discogs_saved, |el| {
            el.child(super::super::ai_engine::pill_btn(
                "set-discogs-clear",
                t(loc, "settings.ai_clear").into(),
                false,
                p,
                |a, cx| a.clear_discogs_token(cx),
                cx,
            ))
        });
    let auto_enrich_sw = super::super::toggle_switch(
        "set-auto-enrich",
        app.session.auto_enrich_on_scan,
        p,
        |a, cx| {
            a.session.auto_enrich_on_scan = !a.session.auto_enrich_on_scan;
            a.persist();
            a.invalidate_each([Dirty::settings_page()], cx);
        },
        cx,
    );
    let ident_card = section_card(
        t(loc, "settings.sec.identification"),
        vec![
            setting_row(t(loc, "settings.auto_enrich"), t(loc, "settings.auto_enrich_desc"), auto_enrich_sw, false, p),
            setting_row(t(loc, "settings.acoustid"), t(loc, "settings.acoustid_desc"), acoustid_controls.into_any_element(), false, p),
            setting_row(t(loc, "settings.discogs"), t(loc, "settings.discogs_desc"), discogs_controls.into_any_element(), true, p),
        ],
        p,
    );

    let storage_card = section_card(
        t(loc, "settings.sec.storage"),
        vec![
            setting_row(t(loc, "settings.db_location"), t(loc, "settings.db_location_desc"), path_badge(db_path), false, p),
            setting_row(t(loc, "settings.locales_dir"), t(loc, "settings.locales_dir_desc"), path_badge(locale_dir), true, p),
        ],
        p,
    );

    (tags_card, ident_card, storage_card)
}
