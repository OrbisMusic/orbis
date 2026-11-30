//! Capability-checked async network, filesystem, and subprocess I/O backed by `TokioRuntimeHost`.

use crate::capabilities::{CapError, CapabilityEnforcer};
use crate::io_ops::{
    read_regular_text_blocking, run_bounded_exec, run_fetch_with_redirects,
    write_regular_text_blocking,
};
use orbis_control::TokioRuntimeHost;
use orbis_deck::{ModManifest, UserSettings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Maximum readable text file size (`1 MiB`) enforced by [`AsyncIoBackend::read_text_async`].
pub const MAX_TEXT_FILE_BYTES: usize = 1024 * 1024;

/// Maximum captured stdout/stderr byte length (`1 MiB`) per stream in [`AsyncIoBackend::exec_async`].
pub const MAX_EXEC_OUTPUT_BYTES: usize = 1024 * 1024;

/// Maximum HTTP response payload (`4 MiB`) buffered by [`AsyncIoBackend::fetch_async`].
pub const MAX_FETCH_BODY_BYTES: usize = 4 * 1024 * 1024;

/// Default per-call timeout (`15s`) for `fetch_async` and `exec_async`.
pub const DEFAULT_IO_TIMEOUT_MS: u64 = 15_000;

/// Upper timeout clamp (`60s`) preventing runaway mod I/O operations.
pub const MAX_IO_TIMEOUT_MS: u64 = 60_000;

/// Options passed to [`AsyncIoBackend::fetch_async`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FetchOptions {
    pub method: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    #[serde(alias = "timeoutMs")]
    pub timeout_ms: Option<u64>,
}

/// HTTP response returned by [`AsyncIoBackend::fetch_async`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FetchResponse {
    pub ok: bool,
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

/// Options passed to [`AsyncIoBackend::exec_async`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ExecOptions {
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    #[serde(alias = "timeoutMs")]
    pub timeout_ms: Option<u64>,
}

/// Captured exit status and bounded UTF-8 output from [`AsyncIoBackend::exec_async`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Executes capability-verified async I/O operations on a dedicated [`TokioRuntimeHost`].
#[derive(Clone)]
pub struct AsyncIoBackend {
    rt: TokioRuntimeHost,
    enforcer: Arc<CapabilityEnforcer>,
    client: Result<reqwest::Client, String>,
}

impl AsyncIoBackend {
    /// Creates an async I/O backend running tasks on `rt` and enforcing permissions via `enforcer`.
    #[must_use]
    pub fn new(rt: &TokioRuntimeHost, enforcer: Arc<CapabilityEnforcer>) -> Self {
        // reqwest is built with `rustls-no-provider`; install ring once (no-op if already set).
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(crate::capabilities::PublicOnlyResolver)
            .build()
            .map_err(|e| e.to_string());
        Self {
            rt: rt.clone(),
            enforcer,
            client,
        }
    }

    /// Returns the shared [`CapabilityEnforcer`].
    #[must_use]
    pub fn enforcer(&self) -> &Arc<CapabilityEnforcer> {
        &self.enforcer
    }

    /// Returns the underlying [`TokioRuntimeHost`] used for async mod tasks.
    #[must_use]
    pub fn runtime(&self) -> &TokioRuntimeHost {
        &self.rt
    }

    /// Performs a capability-checked, timeout-bounded HTTP request on `TokioRuntimeHost`.
    ///
    /// # Errors
    /// Returns [`CapError`] if capability enforcement fails, redirects escape the domain allowlist,
    /// response size exceeds [`MAX_FETCH_BODY_BYTES`], or the request errors/times out.
    pub async fn fetch_async(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        url: &str,
        opts: FetchOptions,
    ) -> Result<FetchResponse, CapError> {
        self.enforcer
            .check_net(mod_name, manifest, shipped_verified, settings, url)?;
        let client = self.client.clone().map_err(CapError::IoError)?;
        let allowlist = manifest.capabilities.net.clone();
        let url_owned = url.to_string();

        self.rt
            .spawn(run_fetch_with_redirects(client, url_owned, allowlist, opts))
            .await
            .map_err(|e| CapError::IoError(format!("fetch task failed: {e}")))?
    }

    /// Reads a UTF-8 regular file up to [`MAX_TEXT_FILE_BYTES`] without blocking on FIFOs/devices.
    ///
    /// # Errors
    /// Returns [`CapError`] if capability enforcement fails, target is not a regular file,
    /// size exceeds `1 MiB`, or file reading/UTF-8 decoding fails.
    pub async fn read_text_async(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        path: &Path,
    ) -> Result<String, CapError> {
        let resolved =
            self.enforcer
                .check_fs(mod_name, manifest, shipped_verified, settings, path, false)?;
        self.rt
            .handle()
            .spawn_blocking(move || read_regular_text_blocking(&resolved))
            .await
            .map_err(|e| CapError::IoError(format!("read task failed: {e}")))?
    }

    /// Atomically writes `content` to a capability-verified regular file path.
    ///
    /// # Errors
    /// Returns [`CapError`] if capability enforcement fails, target exists as a non-regular file,
    /// or atomic persistence fails.
    pub async fn write_text_async(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        path: &Path,
        content: &str,
    ) -> Result<(), CapError> {
        let resolved =
            self.enforcer
                .check_fs(mod_name, manifest, shipped_verified, settings, path, true)?;
        let owned = content.to_string();
        self.rt
            .handle()
            .spawn_blocking(move || write_regular_text_blocking(&resolved, &owned))
            .await
            .map_err(|e| CapError::IoError(format!("write task failed: {e}")))?
    }

    /// Spawns an allowlisted subprocess with a cleared environment (fixed `PATH`, locale, `HOME`,
    /// plus allowlisted `opts.env` keys), `check_fs`-validated `cwd`, bounded timeout that kills the
    /// whole process group, and `1 MiB` output caps.
    ///
    /// # Errors
    /// Returns [`CapError`] if capability enforcement fails, `opts.env` sets a key outside
    /// the allowlist (`LANG`, `LC_*`, `TZ`, `TERM`, `NO_COLOR`, `COLUMNS`, `ORBIS_*`), `opts.cwd` fails [`CapabilityEnforcer::check_fs`], or
    /// spawning/timing out fails.
    #[expect(
        clippy::too_many_arguments,
        reason = "aligns capability check context with JS orbis.exec(bin, args, opts) signature"
    )]
    pub async fn exec_async(
        &self,
        mod_name: &str,
        manifest: &ModManifest,
        shipped_verified: bool,
        settings: &UserSettings,
        bin: &str,
        args: &[String],
        opts: ExecOptions,
    ) -> Result<ExecResult, CapError> {
        self.enforcer
            .check_exec(mod_name, manifest, shipped_verified, settings, bin)?;
        validate_exec_env(&opts.env)?;
        let resolved_cwd = match opts.cwd.as_deref() {
            Some(cwd) => Some(self.enforcer.check_fs(
                mod_name,
                manifest,
                shipped_verified,
                settings,
                Path::new(cwd),
                false,
            )?),
            None => None,
        };
        let bin_owned = bin.to_string();
        let args_owned = args.to_vec();
        self.rt
            .spawn(run_bounded_exec(bin_owned, args_owned, resolved_cwd, opts))
            .await
            .map_err(|e| CapError::IoError(format!("exec task failed: {e}")))?
    }
}

/// Fixed `PATH` for mod subprocesses; the app's own `PATH` is never inherited.
pub(crate) const EXEC_DEFAULT_PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";

/// Locale/identity variables copied from the app into a mod subprocess; everything else is cleared.
pub(crate) fn is_inherited_exec_env(key: &str) -> bool {
    matches!(key, "HOME" | "USER" | "LOGNAME" | "TMPDIR" | "LANG" | "TZ") || key.starts_with("LC_")
}

/// Keys a mod may set itself: locale/terminal hints plus its own `ORBIS_*` namespace. Tools read
/// countless hook variables (`GIT_SSH_COMMAND`, `NODE_OPTIONS`, `PAGER`, …), so this is an allowlist.
fn is_mod_settable_exec_env(key: &str) -> bool {
    matches!(key, "LANG" | "TZ" | "TERM" | "NO_COLOR" | "COLUMNS")
        || key.starts_with("LC_")
        || key.starts_with("ORBIS_")
}

fn validate_exec_env(env: &BTreeMap<String, String>) -> Result<(), CapError> {
    for (key, val) in env {
        let well_formed = !key.is_empty()
            && key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            && !val.contains('\0');
        if !well_formed || !is_mod_settable_exec_env(key) {
            return Err(CapError::IoError(format!(
                "disallowed exec environment variable: {key}"
            )));
        }
    }
    Ok(())
}
