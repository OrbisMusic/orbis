use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

/// Read-only cheat sheet of the live bindings (plus the fixed plain keys), with a way into the editor.
pub fn render_shortcuts_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    use crate::settings::keycap;
    use crate::shortcuts::{CATALOG, Group, glyphs};
    let loc = app.session.locale;
    let row = |label: String, caps: Vec<String>| {
        div()
            .py(p.px(6.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(13.0)).text_color(p.subtle).child(label))
            .child(div().flex().gap(p.px(3.0)).flex_shrink_0().children(caps.into_iter().map(|g| keycap(g, false, p))))
            .into_any_element()
    };
    let section = |title: &'static str, rows: Vec<AnyElement>| {
        div()
            .flex()
            .flex_col()
            .child(div().pb(p.px(4.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, title)))
            .children(rows)
            .into_any_element()
    };
    let mut sections: Vec<AnyElement> = Group::ALL
        .iter()
        .filter_map(|&g| {
            let rows: Vec<AnyElement> = CATALOG
                .iter()
                .filter(|s| s.group == g)
                .filter_map(|s| app.shortcut_chord(s.id).map(|c| (s, c)))
                .filter(|(s, _)| {
                    g != Group::Playlists
                        || s.id.strip_prefix("nav.playlist.").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n <= app.session.playlists.len())
                })
                .map(|(s, c)| row(app.shortcut_label(s), glyphs(&c)))
                .collect();
            (!rows.is_empty()).then(|| section(g.label_key(), rows))
        })
        .collect();
    sections.push(section(
        "shortcuts.group_keys",
        vec![
            row(t(loc, "shortcut.play").into(), vec!["Space".into()]),
            row(t(loc, "shortcut.seek").into(), vec!["←".into(), "→".into()]),
            row(t(loc, "shortcut.mute").into(), vec!["M".into()]),
            row(t(loc, "shortcut.close").into(), vec!["Esc".into()]),
            row(t(loc, "shortcut.reset").into(), vec!["⇧".into(), "⌘".into(), "R".into()]),
        ],
    ));
    if crate::visualizer::VisualizerState::AVAILABLE {
        sections.push(section("viz.keys_section", crate::visualizer::KEYS.iter().map(|(k, l)| row(t(loc, l).into(), vec![(*k).into()])).collect()));
    }
    let customize = div()
        .id("sc-customize")
        .h(p.px(34.0))
        .px(p.px(14.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(12.8))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon_svg("keyboard", 14.0 * p.m.zoom, p.primary_ink))
        .child(t(loc, "shortcuts.customize"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_settings_tab(crate::state::SettingsTab::Shortcuts);
            this.invalidate(crate::region_views::Dirty::Nav, cx);
        }));
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(div().flex().flex_col().gap(p.px(18.0)).children(sections))
        .child(div().flex().justify_end().child(customize))
        .into_any_element();
    (t(loc, "modal.shortcuts_title").into(), body)
}
