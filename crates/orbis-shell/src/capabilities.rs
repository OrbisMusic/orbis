//! Capability enforcement, grant digest validation, and filesystem anti-escalation guards.

use crate::path_guard::{is_protected_write_target, resolve_path, verify_shipped_mod};
use orbis_deck::{FsAccess, ModManifest, OrbisHome, UserSettings, valid_slug};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

/// Capability enforcement and bounded async I/O errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapError {
    NotDeclared,
    NotGranted,
    ProtectedPath,
    DomainNotAllowed,
    BinaryNotAllowed,
    NotRegularFile,
    FileTooLarge,
    IoError(String),
}

impl fmt::Display for CapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDeclared => f.write_str("capability not declared in mod manifest"),
            Self::NotGranted => f.write_str("capability not granted by user settings"),
            Self::ProtectedPath => f.write_str("path is protected by anti-escalation guard"),
            Self::DomainNotAllowed => f.write_str("network domain not allowed by manifest"),
            Self::BinaryNotAllowed => f.write_str("executable binary not allowed by manifest"),
            Self::NotRegularFile => f.write_str("target path is not a regular file"),
            Self::FileTooLarge => f.write_str("file exceeds 1 MiB size limit"),
            Self::IoError(msg) => write!(f, "io error: {msg}"),
        }
    }
}

impl Error for CapError {}

/// Verifies `mods/<mod_name>/` files match `installed.json` BLAKE3 hashes with no extra files.
#[must_use]
pub fn is_shipped_mod_verified(home: &OrbisHome, mod_name: &str) -> bool {
    verify_shipped_mod(home, mod_name)
}

/// Runtime enforcer for mod capability declarations, user grants, and FS boundaries.
#[derive(Debug, Clone)]
pub struct CapabilityEnforcer {
    home: OrbisHome,
}

impl CapabilityEnforcer {
    /// Creates an enforcer anchored to `home`.
    #[must_use]
    pub fn new(home: OrbisHome) -> Self {
        Self { home }
    }

    /// Returns the [`OrbisHome`] configured for this enforcer.
    #[must_use]
    pub fn home(&self) -> &OrbisHome {
        &self.home
    }

    /// Returns `true` when `mod_name` is authorized to exercise `manifest.capabilities`.
    ///
    /// Empty capabilities are always approved. Verified shipped mods are pre-approved unless
    /// explicitly revoked in `settings.capability_grants`; all other mods require a matching
    /// `granted: true` entry bound to `manifest.capability_digest()`.
    #[must_use]
    pub fn is_approved(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
    ) -> bool {
        if manifest.capabilities.is_empty() {
            return true;
        }
        if !valid_slug(mod_name) {
            return false;
        }
        let grant = settings.capability_grants.get(mod_name);
        if shipped_verified {
            return grant.is_none_or(|g| g.granted);
        }
        grant.is_some_and(|g| g.granted && g.digest == manifest.capability_digest())
    }

    /// Validates network access for `url` against `manifest.capabilities.net` and user grants.
    ///
    /// # Errors
    /// Returns [`CapError::NotDeclared`], [`CapError::NotGranted`], or [`CapError::DomainNotAllowed`].
    pub fn check_net(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        url: &str,
    ) -> Result<(), CapError> {
        if manifest.capabilities.net.is_empty() {
            return Err(CapError::NotDeclared);
        }
        if !self.is_approved(mod_name, manifest, shipped_verified, settings) {
            return Err(CapError::NotGranted);
        }
        check_net_allowlist(url, &manifest.capabilities.net)
    }

    /// Validates filesystem access for `path` and returns its resolved canonical path.
    ///
    /// # Errors
    /// Returns [`CapError::NotDeclared`], [`CapError::NotGranted`], [`CapError::ProtectedPath`],
    /// or [`CapError::IoError`].
    pub fn check_fs(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        path: &Path,
        write: bool,
    ) -> Result<PathBuf, CapError> {
        let Some(fs_access) = manifest.capabilities.fs else {
            return Err(CapError::NotDeclared);
        };
        if !self.is_approved(mod_name, manifest, shipped_verified, settings) {
            return Err(CapError::NotGranted);
        }

        let paths = self.home.paths();
        let resolved = resolve_path(&paths.root, path)?;
        let canon_root = resolve_path(&paths.root, &paths.root)?;

        if fs_access == FsAccess::AppHome && !resolved.starts_with(&canon_root) {
            return Err(CapError::ProtectedPath);
        }
        if write && is_protected_write_target(&resolved, &canon_root, paths)? {
            return Err(CapError::ProtectedPath);
        }
        if write && fs_access == FsAccess::ReadOnly {
            return Err(CapError::NotDeclared);
        }
        Ok(resolved)
    }

    /// Validates binary execution for `bin` against `manifest.capabilities.exec` and user grants.
    ///
    /// # Errors
    /// Returns [`CapError::NotDeclared`], [`CapError::NotGranted`], or [`CapError::BinaryNotAllowed`].
    pub fn check_exec(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        bin: &str,
    ) -> Result<(), CapError> {
        if manifest.capabilities.exec.is_empty() {
            return Err(CapError::NotDeclared);
        }
        if !self.is_approved(mod_name, manifest, shipped_verified, settings) {
            return Err(CapError::NotGranted);
        }
        if bin.is_empty() || bin.trim() != bin || bin.contains('\0') || bin == "." || bin == ".." {
            return Err(CapError::BinaryNotAllowed);
        }
        let has_sep = bin.contains('/') || bin.contains('\\');
        let allowed = manifest.capabilities.exec.iter().any(|entry| {
            if has_sep {
                entry == bin
            } else {
                !entry.contains('/') && !entry.contains('\\') && entry == bin
            }
        });
        if allowed {
            Ok(())
        } else {
            Err(CapError::BinaryNotAllowed)
        }
    }
}

pub(crate) fn check_net_allowlist(url: &str, allowlist: &[String]) -> Result<(), CapError> {
    if url.chars().any(char::is_control) {
        return Err(CapError::DomainNotAllowed);
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| CapError::DomainNotAllowed)?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.cannot_be_a_base() {
        return Err(CapError::DomainNotAllowed);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CapError::DomainNotAllowed);
    }
    let Some(host) = parsed.host_str() else {
        return Err(CapError::DomainNotAllowed);
    };
    let host = host.to_ascii_lowercase();
    if host.is_empty() || host.ends_with('.') || host.contains("..") {
        return Err(CapError::DomainNotAllowed);
    }
    if allowlist.iter().any(|pat| domain_matches(&host, pat)) {
        Ok(())
    } else {
        Err(CapError::DomainNotAllowed)
    }
}

fn domain_matches(host: &str, pattern: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    if pat.is_empty() || pat.ends_with('.') {
        return false;
    }
    if let Some(base) = pat.strip_prefix("*.") {
        if base.is_empty() || base.contains('*') || base.starts_with('.') {
            return false;
        }
        let Some(prefix) = host.strip_suffix(base) else {
            return false;
        };
        return prefix.ends_with('.') && prefix.len() > 1;
    }
    !pat.contains('*') && host == pat
}
