use crate::capabilities::CapError;
use crate::path_guard::resolve_path;
use orbis_deck::{HomePaths, valid_slug};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[cfg(unix)]
fn nearest_dev_ino(path: &Path) -> Option<(u64, u64)> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        if let Ok(m) = fs::symlink_metadata(p) {
            return Some((m.dev(), m.ino()));
        }
        cur = p.parent();
    }
    None
}

/// On macOS, maps `/System/Volumes/Data/...` paths back to their root firmlink path (e.g. `/Users/...`)
/// whenever both resolve to the same `(dev, ino)` filesystem entity.
pub(crate) fn normalize_macos_firmlink(cur: PathBuf) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Ok(rest) = cur.strip_prefix("/System/Volumes/Data") {
            let candidate = Path::new("/").join(rest);
            if nearest_dev_ino(&cur).is_some() && nearest_dev_ino(&cur) == nearest_dev_ino(&candidate) {
                return candidate;
            }
        }
    }
    cur
}

fn strip_json_suffix(s: &str, case_insensitive: bool) -> Option<&str> {
    if case_insensitive {
        let n = s.len();
        (n >= 5 && s.get(n - 5..).is_some_and(|ext| ext.eq_ignore_ascii_case(".json"))).then(|| &s[..n - 5])
    } else {
        s.strip_suffix(".json")
    }
}

/// Returns `true` when `mod_name` writing `resolved` inside `~/.orbis/` must be denied.
/// Uses an allowlist: mods may only write inside `data/` (excluding other mods' data files/dirs).
pub(crate) fn is_protected_write_target(resolved: &Path, canon_root: &Path, paths: &HomePaths, mod_name: &str) -> Result<bool, CapError> {
    let mut exact = vec![canon_root.to_path_buf()];
    for p in [&paths.settings, &paths.installed, &paths.keys, &paths.shared] {
        exact.push(resolve_path(canon_root, p)?);
    }
    let canon_mods = resolve_path(canon_root, &paths.mods)?;
    let canon_state = resolve_path(canon_root, &paths.layout_state)?;
    if exact.iter().any(|p| p == resolved) || resolved.starts_with(&canon_mods) || resolved.starts_with(&canon_state) {
        return Ok(true);
    }

    let Ok(rel) = resolved.strip_prefix(canon_root) else {
        return Ok(false);
    };
    Ok(data_owner(rel).is_none_or(|owner| is_other_mod(&owner, paths, mod_name)))
}

/// True when `resolved` is another installed mod's `data/` entry (its storage, tokens included): no mod reads or writes it.
pub(crate) fn is_other_mod_data(resolved: &Path, canon_root: &Path, paths: &HomePaths, mod_name: &str) -> bool {
    resolved.strip_prefix(canon_root).ok().and_then(data_owner).is_some_and(|owner| is_other_mod(&owner, paths, mod_name))
}

/// The owner slug of a `data/<owner>[.json]/...` path relative to the home, or `None` for any other path.
fn data_owner(rel: &Path) -> Option<String> {
    let names: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    match names.as_slice() {
        [data, entry, rest @ ..] if eq_name(data, "data") => {
            Some(if rest.is_empty() { strip_json_suffix(entry, CASE_INSENSITIVE).unwrap_or(entry.as_str()) } else { entry.as_str() }.to_string())
        }
        _ => None,
    }
}

fn is_other_mod(owner: &str, paths: &HomePaths, mod_name: &str) -> bool {
    !eq_name(owner, mod_name) && valid_slug(owner) && paths.mods.join(owner).is_dir()
}

const CASE_INSENSITIVE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

fn eq_name(a: &str, b: &str) -> bool {
    if CASE_INSENSITIVE { a.eq_ignore_ascii_case(b) } else { a == b }
}

fn rel_under_home(resolved: &Path, user_home: &Path) -> Option<PathBuf> {
    if let Ok(rel) = resolved.strip_prefix(user_home) {
        return Some(rel.to_path_buf());
    }
    #[cfg(unix)]
    if let Ok(hm) = fs::symlink_metadata(user_home) {
        let target = (hm.dev(), hm.ino());
        let mut cur = resolved;
        let mut tail = Vec::new();
        while let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
            let Some(parent) = cur.parent() else { break };
            if fs::symlink_metadata(parent).is_ok_and(|pm| (pm.dev(), pm.ino()) == target) {
                let rel: PathBuf = tail.into_iter().rev().collect();
                return Some(rel);
            }
            cur = parent;
        }
    }
    None
}

/// Returns `true` for paths under the user's home a granted mod must never touch: on write any
/// dotfile/dot-dir (`~/.zshrc`, `~/.config`) or `~/Library` (LaunchAgents); on read, credentials.
pub(crate) fn is_sensitive_user_path(resolved: &Path, user_home: &Path, write: bool) -> bool {
    let Some(rel) = rel_under_home(resolved, user_home) else {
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
    SECRETS.iter().any(|p| names.len() >= p.len() && names.iter().zip(p.iter()).all(|(a, b)| a == b))
}
