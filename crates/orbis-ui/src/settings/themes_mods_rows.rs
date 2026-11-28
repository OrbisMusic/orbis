//! Mod rows for Settings → Themes & Mods: tri-state toggle, capability badges, grant switch.

use super::themes_mods::{personal_slug, read_error, with_error};
use super::{section_card, segment_btn, segment_group, setting_row, toggle_switch};
use crate::i18n::t;
use crate::shell_state::installed_mods;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div};
use orbis_deck::{CapabilityGrant, FsAccess, ModManifest, OrbisHome};
use orbis_shell::{CapabilityEnforcer, is_shipped_mod_verified};
use serde_json::json;

/// User override for one mod: follow the theme, force on, or force off.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ModChoice {
    Theme,
    On,
    Off,
}

pub(super) fn render_mods_card(
    app: &OrbisApp,
    home: &OrbisHome,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let mods = installed_mods(home);
    let last = mods.len().saturating_sub(1);
    let rows = mods
        .into_values()
        .enumerate()
        .map(|(i, m)| {
            let row = render_mod_row(app, home, &m, i == last, p, cx);
            with_error(row, read_error(home, &format!("mods/{}", m.name)), p)
        })
        .collect();
    section_card(t(loc, "settings.tm_sec_mods"), rows, p)
}

fn render_mod_row(
    app: &OrbisApp,
    home: &OrbisHome,
    m: &ModManifest,
    is_last: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let s = &app.shell.settings;
    let choice = if s.mods.enable.contains(&m.name) {
        ModChoice::On
    } else if s.mods.disable.contains(&m.name) {
        ModChoice::Off
    } else {
        ModChoice::Theme
    };
    let tri = [
        (ModChoice::Theme, "settings.tm_mod_theme"),
        (ModChoice::On, "settings.tm_mod_on"),
        (ModChoice::Off, "settings.tm_mod_off"),
    ]
    .into_iter()
    .map(|(c, key)| {
        let name = m.name.clone();
        segment_btn(
            format!("tm-mod-{}-{key}", m.name),
            t(loc, key),
            choice == c,
            p,
            move |a, _| set_mod_choice(a, &name, c),
            cx,
        )
    })
    .collect();
    let dup_name = m.name.clone();
    let mut controls = vec![
        segment_group(tri, p),
        segment_btn(
            format!("tm-mod-dup-{}", m.name),
            t(loc, "settings.tm_duplicate"),
            false,
            p,
            move |a, cx| {
                let Some(home) = a.shell.home.clone() else {
                    return;
                };
                let slug = personal_slug(&home.paths().mods, &dup_name, false);
                a.run_ws_command("mod.clone", json!({ "name": dup_name, "slug": slug }), cx);
            },
            cx,
        ),
    ];
    if !m.capabilities.is_empty() {
        let verified = is_shipped_mod_verified(home, &m.name);
        let approved = CapabilityEnforcer::new(home.clone()).is_approved(&m.name, m, verified, s);
        let (name, digest) = (m.name.clone(), m.capability_digest());
        controls.push(toggle_switch(
            format!("tm-grant-{}", m.name),
            approved,
            p,
            move |a, _| {
                let (name, digest) = (name.clone(), digest.clone());
                a.edit_shell_settings(|s| {
                    s.capability_grants.insert(
                        name,
                        CapabilityGrant {
                            digest,
                            granted: !approved,
                        },
                    );
                });
            },
            cx,
        ));
    }
    let mut title = if m.title.is_empty() {
        m.name.clone()
    } else {
        m.title.clone()
    };
    if app.shell.workspace.enabled_mods.contains(&m.name) {
        title = format!("{title} · {}", t(loc, "settings.tm_active"));
    }
    let control = div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .children(controls);
    let row = setting_row(
        title,
        m.description.clone(),
        control.into_any_element(),
        is_last,
        p,
    );
    let badges = capability_badges(m);
    if badges.is_empty() {
        return row;
    }
    let badges = badges.into_iter().map(|b| badge(b, p));
    div()
        .child(row)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(4.0))
                .px(p.px(16.0))
                .pb(p.px(10.0))
                .children(badges),
        )
        .into_any_element()
}

fn set_mod_choice(a: &mut OrbisApp, name: &str, c: ModChoice) {
    a.edit_shell_settings(|s| {
        s.mods.enable.retain(|m| m != name);
        s.mods.disable.retain(|m| m != name);
        match c {
            ModChoice::On => s.mods.enable.push(name.into()),
            ModChoice::Off => s.mods.disable.push(name.into()),
            ModChoice::Theme => {}
        }
    });
}

/// Human-readable capability badges (`net: host`, `fs: read only`, `exec: bin`).
fn capability_badges(m: &ModManifest) -> Vec<String> {
    let c = &m.capabilities;
    let fs = c.fs.map(|f| match f {
        FsAccess::AppHome => "fs: app home".to_string(),
        FsAccess::ReadOnly => "fs: read only".to_string(),
        FsAccess::ReadWrite => "fs: read/write".to_string(),
    });
    c.net
        .iter()
        .map(|d| format!("net: {d}"))
        .chain(fs)
        .chain(c.exec.iter().map(|b| format!("exec: {b}")))
        .collect()
}

fn badge(label: String, p: Palette) -> AnyElement {
    div()
        .px(p.px(7.0))
        .py(p.px(2.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .text_size(p.text(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.accent)
        .child(label)
        .into_any_element()
}
