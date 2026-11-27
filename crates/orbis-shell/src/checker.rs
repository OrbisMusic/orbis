//! Headless static & VM validator for mod directories, theme packs, and layouts (`orbis check`).

use crate::checker_json::{check_json_file, fail_report, is_child_of};
use crate::host_bridge::{ModVmServices, OrbisHostSnapshot};
use crate::spec::UiNodeKind;
use crate::vm_instance::ModVmInstance;
use orbis_deck::{CapabilitySpec, OrbisHome, UserSettings, load_mod_manifest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Validation result returned by [`check_path`] for mods, themes, and layouts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckReport {
    pub ok: bool,
    pub kind: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub capabilities: Option<CapabilitySpec>,
}

/// Validates a mod folder (with `checking() === true`), theme JSON, or layout JSON without
/// mutating user settings, shared state, `data/*.json`, or `*.error` files.
#[must_use]
pub fn check_path(home: &OrbisHome, target: &Path) -> CheckReport {
    let meta = match fs::metadata(target) {
        Ok(m) => m,
        Err(err) => {
            return fail_report(
                "unknown",
                format!("cannot access {}: {err}", target.display()),
            );
        }
    };
    if meta.is_dir() {
        return check_directory(home, target);
    }
    check_json_file(home, target)
}

fn check_directory(home: &OrbisHome, dir: &Path) -> CheckReport {
    let has_mod_files = dir.join("mod.json").exists() || dir.join("main.js").exists();
    if !has_mod_files && !is_child_of(dir, &home.paths().mods) {
        return fail_report(
            "unknown",
            format!(
                "directory {} is not a mod (missing mod.json and main.js)",
                dir.display()
            ),
        );
    }

    let manifest = match load_mod_manifest(dir) {
        Ok(m) => m,
        Err(err) => {
            let mut errors = vec![format!("{err:#}")];
            if !dir.join("main.js").is_file() {
                errors.push(format!(
                    "missing entrypoint {}",
                    dir.join("main.js").display()
                ));
            }
            return CheckReport {
                ok: false,
                kind: "mod".into(),
                errors,
                warnings: Vec::new(),
                capabilities: None,
            };
        }
    };

    let capabilities = Some(manifest.capabilities.clone());
    let snap = OrbisHostSnapshot::default();
    let services = ModVmServices {
        home: Some(home.clone()),
        io: None,
        settings: UserSettings::default(),
        shipped_verified: false,
    };
    let mut vm = ModVmInstance::mount_with_services(
        dir,
        manifest,
        Value::Object(Default::default()),
        true,
        &snap,
        services,
    );

    let mut errors = Vec::new();
    if vm.is_tripped() {
        errors.push(
            vm.error_message()
                .unwrap_or("mod failed to initialize")
                .to_string(),
        );
    } else {
        let tree = vm.render_if_dirty(&snap).clone();
        if vm.is_tripped() {
            errors.push(
                vm.error_message()
                    .unwrap_or("mod failed during render")
                    .to_string(),
            );
        } else if let UiNodeKind::ErrorCard { title, detail } = tree.kind {
            errors.push(format!("{title}: {detail}"));
        }
    }

    let warnings = vm.check_warnings();
    vm.shutdown();
    if errors.is_empty()
        && let Some(close_err) = vm.error_message()
    {
        errors.push(close_err.to_string());
    }

    CheckReport {
        ok: errors.is_empty(),
        kind: "mod".into(),
        errors,
        warnings,
        capabilities,
    }
}
