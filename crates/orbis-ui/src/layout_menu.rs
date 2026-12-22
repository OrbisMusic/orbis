//! View ▸ Layout submenu: every theme in the config home (active one ticked) plus Next Layout.

use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{Context, Menu, MenuItem};
use orbis_deck::{OrbisHome, UserSettings, load_settings_or_last_good, resolve_home_dir};
use orbis_types::LocaleId;
use serde_json::json;

#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = orbis, no_json)]
pub struct SwitchLayoutMenu {
    pub id: String,
}

/// Theme ids found in `themes/*.json`, sorted, plus the active theme id.
fn theme_ids() -> (Vec<String>, String) {
    let Ok(home) = OrbisHome::open(resolve_home_dir()) else {
        return (Vec::new(), String::new());
    };
    let active = load_settings_or_last_good(&home, &UserSettings::default()).theme;
    let mut ids: Vec<String> = std::fs::read_dir(&home.paths().themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".json")?.to_string()))
        .collect();
    ids.sort();
    (ids, active)
}

/// Menu label: the theme's own `name`, "Default" for studio-reference, else a title-cased id.
fn display_name(id: &str, loc: LocaleId) -> String {
    if id == "studio-reference" {
        return t(loc, "menu.layout_default").into();
    }
    let path = resolve_home_dir().join("themes").join(format!("{id}.json"));
    let named =
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| v["name"].as_str().map(str::to_string));
    named.unwrap_or_else(|| {
        id.split(['-', '_'])
            .filter_map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect::<String>())
            })
            .collect::<Vec<_>>()
            .join(" ")
    })
}

pub fn layout_submenu(loc: LocaleId) -> MenuItem {
    let (ids, active) = theme_ids();
    // gpui 0.2.2 menus have no checked state, so the tick is part of the label.
    let mut items: Vec<MenuItem> = ids
        .into_iter()
        .map(|id| {
            let name = display_name(&id, loc);
            let label = if id == active { format!("✓ {name}") } else { format!("    {name}") };
            MenuItem::action(label, SwitchLayoutMenu { id })
        })
        .collect();
    items.push(MenuItem::separator());
    items.push(MenuItem::action(t(loc, "menu.layout_next"), super::RunShortcut { id: "app.next_layout".into() }));
    MenuItem::submenu(Menu { name: t(loc, "menu.layout").into(), items })
}

/// Theme after `current` in sorted order, wrapping around.
pub fn next_theme_after(ids: &[String], current: &str) -> Option<String> {
    let i = ids.iter().position(|x| x == current).map_or(0, |i| i + 1);
    ids.get(i % ids.len().max(1)).cloned()
}

impl OrbisApp {
    pub(crate) fn switch_layout_from_menu(&mut self, id: Option<String>, cx: &mut Context<'_, Self>) {
        let (ids, active) = theme_ids();
        let Some(id) = id.or_else(|| next_theme_after(&ids, &active)) else {
            return;
        };
        let mini = self.mini_player.active;
        self.execute_ui_command("theme.switch", json!({ "id": id }), cx);
        // A shrunken skin (e.g. a closed library) must not leave the full layout cramped; the mini player puts its window back itself.
        if !mini && !self.mini_player.active && !self.amp.is_on() && self.shell.viewport.0 < crate::responsive::FULL_WIN_MIN_W * self.shell.zoom {
            crate::mini_player::resize_main_window(1360.0, 860.0);
        }
        self.invalidate(crate::region_views::Dirty::All, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::next_theme_after;

    #[test]
    fn next_theme_wraps_and_starts_at_first_when_unknown() {
        let ids: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(next_theme_after(&ids, "b").as_deref(), Some("c"));
        assert_eq!(next_theme_after(&ids, "c").as_deref(), Some("a"));
        assert_eq!(next_theme_after(&ids, "zzz").as_deref(), Some("a"));
        assert_eq!(next_theme_after(&[], "a"), None);
    }
}
