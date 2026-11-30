use crate::capabilities::CapError;
use orbis_deck::{HomePaths, OrbisHome, valid_slug};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

const MAX_SYMLINK_HOPS: usize = 40;

enum Step {
    Root,
    Prefix(OsString),
    Parent,
    Normal(OsString),
}

/// Resolves `target` (anchoring relative paths to `home_root`), chasing symlinks including dangling ones.
pub(crate) fn resolve_path(home_root: &Path, target: &Path) -> Result<PathBuf, CapError> {
    if target.as_os_str().is_empty() || target.to_string_lossy().contains('\0') {
        return Err(CapError::IoError("invalid empty or null path".into()));
    }
    let abs_root = std::path::absolute(home_root).map_err(|e| CapError::IoError(e.to_string()))?;
    let initial = if target.is_absolute() {
        target.to_path_buf()
    } else {
        abs_root.join(target)
    };

    let mut queue = steps_of(&initial);
    let mut cur = PathBuf::new();
    let mut hops = 0usize;

    while let Some(step) = queue.pop_front() {
        match step {
            Step::Prefix(p) => cur.push(p),
            Step::Root => cur.push(MAIN_SEPARATOR_STR),
            Step::Parent => {
                cur.pop();
            }
            Step::Normal(seg) => {
                let next = cur.join(&seg);
                match fs::symlink_metadata(&next) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        hops += 1;
                        if hops > MAX_SYMLINK_HOPS {
                            return Err(CapError::IoError(
                                "too many levels of symbolic links".into(),
                            ));
                        }
                        let link =
                            fs::read_link(&next).map_err(|e| CapError::IoError(e.to_string()))?;
                        if link.is_absolute() {
                            cur.clear();
                        }
                        let mut link_steps = steps_of(&link);
                        while let Some(s) = link_steps.pop_back() {
                            queue.push_front(s);
                        }
                    }
                    Ok(_) => {
                        cur = fs::canonicalize(&next).unwrap_or(next);
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        cur = next;
                    }
                    Err(e) => return Err(CapError::IoError(e.to_string())),
                }
            }
        }
    }

    if !cur.is_absolute() || cur.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(CapError::ProtectedPath);
    }
    Ok(cur)
}

fn steps_of(path: &Path) -> VecDeque<Step> {
    path.components()
        .filter_map(|c| match c {
            Component::Prefix(p) => Some(Step::Prefix(p.as_os_str().to_os_string())),
            Component::RootDir => Some(Step::Root),
            Component::CurDir => None,
            Component::ParentDir => Some(Step::Parent),
            Component::Normal(s) => Some(Step::Normal(s.to_os_string())),
        })
        .collect()
}

/// Returns `true` when `mod_name` writing `resolved` must be unconditionally denied to prevent
/// self-escalation or tampering with host state and other mods' data.
pub(crate) fn is_protected_write_target(
    resolved: &Path,
    canon_root: &Path,
    paths: &HomePaths,
    mod_name: &str,
) -> Result<bool, CapError> {
    let mut exact = vec![canon_root.to_path_buf()];
    for p in [&paths.settings, &paths.installed, &paths.keys, &paths.shared] {
        exact.push(resolve_path(canon_root, p)?);
    }
    let canon_mods = resolve_path(canon_root, &paths.mods)?;
    let canon_state = resolve_path(canon_root, &paths.layout_state)?;
    if exact.iter().any(|p| p == resolved)
        || resolved.starts_with(&canon_mods)
        || resolved.starts_with(&canon_state)
    {
        return Ok(true);
    }

    let Ok(rel) = resolved.strip_prefix(canon_root) else {
        return Ok(false);
    };
    let names: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let eq = |a: &str, b: &str| {
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    match names.as_slice() {
        // Case-variants of host files on case-insensitive filesystems (macOS APFS / Windows).
        [first, ..] if eq(first, "mods") => Ok(true),
        [only] if ["settings.json", "installed.json", "keys.json", "shared.json"]
            .iter()
            .any(|f| eq(only, f)) =>
        {
            Ok(true)
        }
        [layouts, state, ..] if eq(layouts, "layouts") && eq(state, ".state") => Ok(true),
        // `data/<other>.json` (another mod's localStorage) or `data/<other>/...`.
        [data, entry, rest @ ..] if eq(data, "data") => {
            let owner = if rest.is_empty() {
                entry.strip_suffix(".json").unwrap_or(entry)
            } else {
                entry.as_str()
            };
            Ok(!eq(owner, mod_name) && valid_slug(owner) && paths.mods.join(owner).is_dir())
        }
        _ => Ok(false),
    }
}

/// Returns `true` for paths under the user's home a granted mod must never touch: on write any
/// dotfile/dot-dir (`~/.zshrc`, `~/.config`) or `~/Library` (LaunchAgents); on read, credentials.
pub(crate) fn is_sensitive_user_path(resolved: &Path, user_home: &Path, write: bool) -> bool {
    let Ok(rel) = resolved.strip_prefix(user_home) else {
        return false;
    };
    let names: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let first = names.first().map_or("", String::as_str);
    if write && (first.is_empty() || first.starts_with('.') || first == "library") {
        return true;
    }
    const SECRETS: &[&[&str]] = &[
        &[".ssh"],
        &[".gnupg"],
        &[".aws"],
        &[".netrc"],
        &[".docker"],
        &[".kube"],
        &[".git-credentials"],
        &[".config", "gh"],
        &[".config", "gcloud"],
        &["library", "keychains"],
        &["library", "cookies"],
    ];
    SECRETS
        .iter()
        .any(|p| names.len() >= p.len() && names.iter().zip(p.iter()).all(|(a, b)| a == b))
}

/// Verifies `mods/<mod_name>/` against BLAKE3 hashes in `installed.json` with no extra or tampered files.
pub(crate) fn verify_shipped_mod(home: &OrbisHome, mod_name: &str) -> bool {
    if !valid_slug(mod_name) {
        return false;
    }
    if fs::symlink_metadata(&home.paths().mods).is_ok_and(|m| m.file_type().is_symlink()) {
        return false;
    }
    let mod_dir = home.paths().mods.join(mod_name);
    let Ok(dir_meta) = fs::symlink_metadata(&mod_dir) else {
        return false;
    };
    if !dir_meta.is_dir() || dir_meta.file_type().is_symlink() {
        return false;
    }

    let Ok(installed_bytes) = fs::read(&home.paths().installed) else {
        return false;
    };
    let Ok(installed) = serde_json::from_slice::<BTreeMap<String, String>>(&installed_bytes) else {
        return false;
    };

    let prefix = format!("mods/{mod_name}/");
    let mut expected = BTreeMap::new();
    for (key, hash) in installed {
        let Some(rel) = key.strip_prefix(&prefix) else {
            continue;
        };
        if !is_clean_rel(rel) {
            return false;
        }
        expected.insert(rel.to_string(), hash);
    }
    if expected.is_empty() {
        return false;
    }

    verify_mod_dir_tree(&mod_dir, &expected)
}

fn verify_mod_dir_tree(mod_dir: &Path, expected: &BTreeMap<String, String>) -> bool {
    let mut stack = vec![(mod_dir.to_path_buf(), String::new())];
    let mut seen = 0usize;

    while let Some((dir, rel_dir)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                return false;
            };
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                return false;
            };
            if meta.file_type().is_symlink() {
                return false;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                return false;
            };
            let rel = if rel_dir.is_empty() {
                name
            } else {
                format!("{rel_dir}/{name}")
            };
            if meta.is_dir() {
                stack.push((path, rel));
            } else if meta.is_file() {
                let Some(expected_hash) = expected.get(&rel) else {
                    return false;
                };
                let Ok(bytes) = fs::read(&path) else {
                    return false;
                };
                if blake3::hash(&bytes).to_hex().as_str() != expected_hash {
                    return false;
                }
                seen += 1;
            } else {
                return false;
            }
        }
    }
    seen == expected.len()
}

fn is_clean_rel(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains('\0')
        && !rel.contains('\\')
        && !Path::new(rel).is_absolute()
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}
