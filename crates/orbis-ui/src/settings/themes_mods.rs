//! Settings → Look & Feel: theme pack, layout cards, mod toggles, capability grants, `.error` banners.

use super::themes_mods_rows::render_mods_card;
use super::{section_card, segment_btn, segment_group, setting_row};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::theme_metrics::parse_hex_rgba;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div};
use orbis_deck::{OrbisHome, ThemePack, UserSettings, save_settings_atomic};
use serde_json::{Value, json};
use std::fs;

pub(super) fn render_themes_mods_tab(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    // Theme Pack lives in `session`, so it stays usable without a config folder.
    let colors = section_card(
        t(loc, "settings.tm_sec_colors"),
        vec![super::general::render_theme_pack_row(app, p, cx)],
        p,
    );
    let Some(home) = app.shell.home.clone() else {
        return div()
            .flex()
            .flex_col()
            .gap(p.px(20.0))
            .child(colors)
            .child(error_banner(t(loc, "settings.tm_no_home").to_string(), p))
            .into_any_element();
    };
    let open = segment_btn(
        "tm-open-home",
        t(loc, "settings.tm_open_folder"),
        false,
        p,
        |a, _| a.open_config_folder(),
        cx,
    );
    let folder = setting_row(
        t(loc, "settings.tm_folder"),
        home.paths().root.display().to_string(),
        open,
        false,
        p,
    );
    let reset_btn = segment_btn(
        "tm-reset",
        t(loc, "settings.tm_reset_btn"),
        false,
        p,
        |a, cx| a.run_ws_command("app.reset", json!({}), cx),
        cx,
    );
    let reset = setting_row(
        t(loc, "settings.tm_reset"),
        t(loc, "settings.tm_reset_desc"),
        reset_btn,
        true,
        p,
    );
    div()
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(colors)
        .child(render_themes_card(app, &home, p, cx))
        .child(render_mods_card(app, &home, p, cx))
        .child(section_card(
            t(loc, "settings.tm_sec_files"),
            vec![folder, reset],
            p,
        ))
        .into_any_element()
}

fn render_themes_card(
    app: &OrbisApp,
    home: &OrbisHome,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let active = app.shell.workspace.theme.id.clone();
    let themes = installed_themes(home);
    let last = themes.len().saturating_sub(1);
    let rows = themes
        .into_iter()
        .enumerate()
        .map(|(i, theme)| {
            let is_active = theme.id == active;
            let (apply_id, dup_id) = (theme.id.clone(), theme.id.clone());
            let controls = segment_group(
                vec![
                    segment_btn(
                        format!("tm-th-apply-{}", theme.id),
                        t(
                            loc,
                            if is_active {
                                "settings.tm_active"
                            } else {
                                "settings.tm_apply"
                            },
                        ),
                        is_active,
                        p,
                        move |a, cx| {
                            a.run_ws_command("theme.switch", json!({ "id": apply_id }), cx)
                        },
                        cx,
                    ),
                    segment_btn(
                        format!("tm-th-dup-{}", theme.id),
                        t(loc, "settings.tm_duplicate"),
                        false,
                        p,
                        move |a, cx| a.duplicate_theme(&dup_id, cx),
                        cx,
                    ),
                ],
                p,
            );
            let mut desc = format!("{} · v{}", theme.author, theme.version);
            if theme.takeover {
                desc.push_str(" · ");
                desc.push_str(t(loc, "settings.tm_takeover"));
            }
            let swatch = parse_hex_rgba(&theme.palette.resolve(theme.mode, false).accent)
                .unwrap_or(p.accent);
            let controls = div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().size(p.px(14.0)).rounded(p.r(999.0)).bg(swatch))
                .child(controls)
                .into_any_element();
            let row = setting_row(theme.name.clone(), desc, controls, i == last, p);
            with_error(row, read_error(home, &format!("themes/{}", theme.id)), p)
        })
        .collect();
    section_card(t(loc, "settings.tm_sec_themes"), rows, p)
}

/// Every parseable `themes/*.json` in the home (shipped themes first, then alphabetical).
fn installed_themes(home: &OrbisHome) -> Vec<ThemePack> {
    // shortcut: rescans `themes/` on every Settings render; cache on HomeChangeKind if it shows in profiles.
    let mut out: Vec<ThemePack> = fs::read_dir(&home.paths().themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let mut pack: ThemePack = serde_json::from_slice(&fs::read(e.path()).ok()?).ok()?;
            let stem = e.path().file_stem()?.to_str()?.to_string();
            pack.validate(Some(&stem)).ok()?;
            Some(pack)
        })
        .collect();
    let rank = |id: &str| orbis_deck::SHIPPED_THEMES.iter().position(|s| *s == id);
    out.sort_by(|a, b| (rank(&a.id).unwrap_or(9), &a.id).cmp(&(rank(&b.id).unwrap_or(9), &b.id)));
    out
}

pub(super) fn read_error(home: &OrbisHome, stem: &str) -> Option<String> {
    fs::read_to_string(home.paths().root.join(format!("{stem}.error"))).ok()
}

pub(super) fn with_error(row: AnyElement, err: Option<String>, p: Palette) -> AnyElement {
    match err {
        Some(msg) => div()
            .child(row)
            .child(error_banner(msg, p))
            .into_any_element(),
        None => row,
    }
}

fn error_banner(msg: String, p: Palette) -> AnyElement {
    div()
        .mx(p.px(16.0))
        .mb(p.px(10.0))
        .px(p.px(10.0))
        .py(p.px(6.0))
        .rounded(p.r(8.0))
        .border(p.bw())
        .border_color(p.danger)
        .text_size(p.text(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.danger)
        .child(msg)
        .into_any_element()
}

/// First free `<base>-personal[-N]` slug under `dir` (`.json` files when `json` is set).
pub(super) fn personal_slug(dir: &std::path::Path, base: &str, json: bool) -> String {
    (1..)
        .map(|n| match n {
            1 => format!("{base}-personal"),
            _ => format!("{base}-personal-{n}"),
        })
        .find(|s| {
            !dir.join(if json { format!("{s}.json") } else { s.clone() })
                .exists()
        })
        .unwrap_or_default()
}

impl OrbisApp {
    /// Runs a workspace command and surfaces failures as a toast.
    pub(crate) fn run_ws_command(&mut self, cmd: &str, args: Value, cx: &mut Context<Self>) {
        let out = self.execute_ui_command(cmd, args, cx);
        if let Some(err) = out.get("error").and_then(Value::as_str) {
            self.toast_error(err.to_string());
        }
    }

    /// Edits `settings.json` (mods, grants) and reloads the composed workspace.
    pub(crate) fn edit_shell_settings(&mut self, f: impl FnOnce(&mut UserSettings)) {
        let Some(home) = self.shell.home.clone() else {
            return;
        };
        let mut next = self.shell.settings.clone();
        f(&mut next);
        if let Err(e) = save_settings_atomic(&home, &next) {
            self.toast_error(format!("{e:#}"));
            return;
        }
        let snap = self.shell_snapshot();
        self.shell.reload(&snap);
        self.sync_theme_metrics();
    }

    fn duplicate_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(home) = self.shell.home.clone() else {
            return;
        };
        let slug = personal_slug(&home.paths().themes, id, true);
        self.run_ws_command("theme.clone", json!({ "id": id, "slug": slug }), cx);
        // The clone keeps the source `id`; point it at its own slug so it shows as a new card.
        let path = home.paths().themes.join(format!("{slug}.json"));
        if let Ok(mut v) = serde_json::from_slice::<Value>(&fs::read(&path).unwrap_or_default()) {
            v["id"] = json!(slug);
            v["name"] = json!(crate::i18n::tf(self.session.locale, "settings.theme_personal_name", &[("name", v["name"].as_str().unwrap_or(id))]));
            let _ =
                orbis_deck::write_atomic(&path, &serde_json::to_vec_pretty(&v).unwrap_or_default());
        }
    }

    /// Reveals `~/.config/orbis-music/` in Finder.
    pub(crate) fn open_config_folder(&mut self) {
        if let Some(home) = &self.shell.home {
            let _ = std::process::Command::new("open")
                .arg(&home.paths().root)
                .spawn();
        }
    }
}
