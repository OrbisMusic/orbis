use crate::checker::CheckReport;
use orbis_deck::{LayoutTree, OrbisHome, ThemeLayoutRef, ThemePack, valid_slug};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub(crate) fn check_json_file(home: &OrbisHome, target: &Path) -> CheckReport {
    let hinted_kind = infer_path_kind(home, target);
    let bytes = match fs::read(target) {
        Ok(b) => b,
        Err(err) => {
            return fail_report(
                hinted_kind.unwrap_or("unknown"),
                format!("read {}: {err}", target.display()),
            );
        }
    };

    match hinted_kind {
        Some("layout") => check_layout_bytes(&bytes),
        Some("theme") => check_theme_bytes(home, target, &bytes),
        _ => classify_and_check_json(home, target, &bytes),
    }
}

fn classify_and_check_json(home: &OrbisHome, target: &Path, bytes: &[u8]) -> CheckReport {
    let is_json = target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if !is_json {
        return fail_report(
            "unknown",
            format!(
                "unsupported check target {} (expected mod directory, theme JSON, or layout JSON)",
                target.display()
            ),
        );
    }

    let val: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(err) => {
            return fail_report(
                infer_filename_kind(target).unwrap_or("unknown"),
                format!("invalid JSON in {}: {err}", target.display()),
            );
        }
    };

    if let Some(obj) = val.as_object() {
        const LAYOUT_KEYS: &[&str] = &[
            "root",
            "floating",
            "titlebar",
            "traffic_lights",
            "window_blur",
            "toast_mod",
            "context_menu_mod",
            "mini_player_mod",
            "mini_player_size",
        ];
        if LAYOUT_KEYS.iter().any(|k| obj.contains_key(*k)) {
            return check_layout_bytes(bytes);
        }

        const THEME_KEYS: &[&str] = &[
            "palette",
            "typography",
            "chrome",
            "layout",
            "mode",
            "takeover",
            "mini_player",
            "mods",
            "author",
            "version",
        ];
        if THEME_KEYS.iter().any(|k| obj.contains_key(*k)) {
            return check_theme_bytes(home, target, bytes);
        }
    }

    match infer_filename_kind(target) {
        Some("layout") => check_layout_bytes(bytes),
        Some("theme") => check_theme_bytes(home, target, bytes),
        _ => {
            let report = check_theme_bytes(home, target, bytes);
            if report.ok {
                report
            } else {
                fail_report(
                    "unknown",
                    format!(
                        "unable to validate {} as theme or layout JSON",
                        target.display()
                    ),
                )
            }
        }
    }
}

pub(crate) fn check_layout_bytes(bytes: &[u8]) -> CheckReport {
    let mut errors = Vec::new();
    match serde_json::from_slice::<LayoutTree>(bytes) {
        Ok(mut tree) => {
            if let Err(err) = tree.validate_and_normalize() {
                errors.push(format!("{err:#}"));
            }
        }
        Err(err) => errors.push(format!("invalid layout JSON: {err}")),
    }
    CheckReport {
        ok: errors.is_empty(),
        kind: "layout".into(),
        errors,
        warnings: Vec::new(),
        capabilities: None,
    }
}

pub(crate) fn check_theme_bytes(home: &OrbisHome, target: &Path, bytes: &[u8]) -> CheckReport {
    let mut errors = Vec::new();
    let fallback_slug = target
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| valid_slug(s));
    match serde_json::from_slice::<ThemePack>(bytes) {
        Ok(mut pack) => {
            if let Err(err) = pack.validate(fallback_slug) {
                errors.push(format!("{err:#}"));
            } else if let ThemeLayoutRef::Named(ref slug) = pack.layout
                && slug != "studio-reference"
            {
                let layout_path = home.paths().layouts.join(format!("{slug}.json"));
                if !layout_path.is_file() {
                    errors.push(format!(
                        "referenced layout '{slug}' not found at {}",
                        layout_path.display()
                    ));
                }
            }
        }
        Err(err) => errors.push(format!("invalid theme JSON: {err}")),
    }
    CheckReport {
        ok: errors.is_empty(),
        kind: "theme".into(),
        errors,
        warnings: Vec::new(),
        capabilities: None,
    }
}

pub(crate) fn is_child_of(target: &Path, dir: &Path) -> bool {
    let Some(parent) = target.parent() else {
        return false;
    };
    if parent == dir {
        return true;
    }
    match (fs::canonicalize(parent), fs::canonicalize(dir)) {
        (Ok(cp), Ok(cd)) => cp == cd,
        _ => false,
    }
}

pub(crate) fn fail_report(kind: &str, msg: String) -> CheckReport {
    CheckReport {
        ok: false,
        kind: kind.into(),
        errors: vec![msg],
        warnings: Vec::new(),
        capabilities: None,
    }
}

fn infer_path_kind(home: &OrbisHome, target: &Path) -> Option<&'static str> {
    if is_child_of(target, &home.paths().layouts) || parent_dir_name_eq(target, "layouts") {
        Some("layout")
    } else if is_child_of(target, &home.paths().themes) || parent_dir_name_eq(target, "themes") {
        Some("theme")
    } else {
        None
    }
}

fn infer_filename_kind(target: &Path) -> Option<&'static str> {
    let name = target
        .file_name()
        .and_then(|n| n.to_str())?
        .to_ascii_lowercase();
    if name.contains("layout") {
        Some("layout")
    } else if name.contains("theme") {
        Some("theme")
    } else {
        None
    }
}

fn parent_dir_name_eq(target: &Path, expected: &str) -> bool {
    target
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some(expected)
}
