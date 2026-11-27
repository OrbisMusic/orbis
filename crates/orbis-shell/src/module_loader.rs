//! Confined ES module resolver and loader for `"orbis-ui"`, `"orbis"`, and mod-local files.

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{Ctx, Error, Module, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Embedded `"orbis-ui"` ES module source.
pub const JS_PRELUDE_UI: &str = include_str!("js_prelude_ui.js");

/// Embedded `"orbis"` ES module source.
pub const JS_PRELUDE_ORBIS: &str = include_str!("js_prelude_orbis.js");

const MAX_JS_MODULE_BYTES: u64 = 4 * 1024 * 1024;
const VIRTUAL_UI: &str = "orbis-ui";
const VIRTUAL_ORBIS: &str = "orbis";

/// Resolves virtual `"orbis-ui"` / `"orbis"` specifiers and relative imports strictly inside `mod_dir`.
#[derive(Debug, Clone)]
pub struct ModModuleResolver {
    canon_mod_dir: PathBuf,
}

impl ModModuleResolver {
    /// Creates a resolver anchored to canonicalized `mod_dir`.
    ///
    /// # Errors
    /// Returns an error if `mod_dir` cannot be canonicalized or is not a directory.
    pub fn new(mod_dir: &Path) -> std::result::Result<Self, String> {
        let canon_mod_dir = canonicalize_mod_dir(mod_dir)?;
        Ok(Self { canon_mod_dir })
    }

    /// Returns the canonicalized mod root directory.
    #[must_use]
    pub fn mod_dir(&self) -> &Path {
        &self.canon_mod_dir
    }
}

impl Resolver for ModModuleResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> Result<String> {
        if name == VIRTUAL_UI || name == VIRTUAL_ORBIS {
            return Ok(name.to_string());
        }
        resolve_local_module(&self.canon_mod_dir, base, name)
            .map_err(|msg| Error::new_resolving_message(base, name, msg))
    }
}

/// Loads virtual `"orbis-ui"` / `"orbis"` modules and verified regular `.js`/`.mjs` files inside `mod_dir`.
#[derive(Debug, Clone)]
pub struct ModModuleLoader {
    canon_mod_dir: PathBuf,
}

impl ModModuleLoader {
    /// Creates a loader anchored to canonicalized `mod_dir`.
    ///
    /// # Errors
    /// Returns an error if `mod_dir` cannot be canonicalized or is not a directory.
    pub fn new(mod_dir: &Path) -> std::result::Result<Self, String> {
        let canon_mod_dir = canonicalize_mod_dir(mod_dir)?;
        Ok(Self { canon_mod_dir })
    }
}

impl Loader for ModModuleLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        path: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> Result<Module<'js, Declared>> {
        match path {
            VIRTUAL_UI => Module::declare(ctx.clone(), VIRTUAL_UI, JS_PRELUDE_UI),
            VIRTUAL_ORBIS => Module::declare(ctx.clone(), VIRTUAL_ORBIS, JS_PRELUDE_ORBIS),
            _ => load_local_module(&self.canon_mod_dir, ctx, path),
        }
    }
}

fn canonicalize_mod_dir(mod_dir: &Path) -> std::result::Result<PathBuf, String> {
    let canon = fs::canonicalize(mod_dir)
        .map_err(|e| format!("failed to canonicalize mod dir {}: {e}", mod_dir.display()))?;
    if !canon.is_dir() {
        return Err(format!("mod path is not a directory: {}", canon.display()));
    }
    Ok(canon)
}

fn resolve_local_module(
    canon_mod_dir: &Path,
    base: &str,
    name: &str,
) -> std::result::Result<String, String> {
    if name.is_empty() || name.contains('\0') || name.contains('\\') {
        return Err("invalid module specifier".into());
    }
    if !(name.starts_with("./") || name.starts_with("../")) {
        return Err(format!(
            "bare or absolute import '{name}' is forbidden; use relative './...' or virtual modules"
        ));
    }
    let base_dir = resolve_base_dir(canon_mod_dir, base)?;
    let raw_target = base_dir.join(name);
    let candidate = match raw_target.extension().and_then(|e| e.to_str()) {
        Some("js" | "mjs") => raw_target,
        Some(other) => {
            return Err(format!(
                "unsupported module extension '.{other}' in '{name}'"
            ));
        }
        None => raw_target.with_extension("js"),
    };

    let canon_target = fs::canonicalize(&candidate)
        .map_err(|_| format!("module '{name}' not found or escapes mod directory"))?;
    verify_target_inside_mod_dir(canon_mod_dir, &canon_target, name)?;
    Ok(canon_target.to_string_lossy().into_owned())
}

fn resolve_base_dir(canon_mod_dir: &Path, base: &str) -> std::result::Result<PathBuf, String> {
    if base.is_empty() || base == "<input>" {
        return Ok(canon_mod_dir.to_path_buf());
    }
    if base == VIRTUAL_UI || base == VIRTUAL_ORBIS {
        return Err("virtual module cannot import relative paths".into());
    }
    let base_path = Path::new(base);
    if !base_path.starts_with(canon_mod_dir) {
        return Err("base module outside mod directory".into());
    }
    base_path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "invalid base module directory".to_string())
}

fn verify_target_inside_mod_dir(
    canon_mod_dir: &Path,
    canon_target: &Path,
    specifier: &str,
) -> std::result::Result<(), String> {
    if !canon_target.starts_with(canon_mod_dir) {
        return Err(format!(
            "module '{specifier}' escapes mod directory {}",
            canon_mod_dir.display()
        ));
    }
    let meta =
        fs::metadata(canon_target).map_err(|e| format!("cannot stat module '{specifier}': {e}"))?;
    if !meta.is_file() {
        return Err(format!("module '{specifier}' is not a regular file"));
    }
    if meta.len() > MAX_JS_MODULE_BYTES {
        return Err(format!("module '{specifier}' exceeds 4 MiB limit"));
    }
    let has_js_ext = matches!(
        canon_target.extension().and_then(|e| e.to_str()),
        Some("js" | "mjs")
    );
    if !has_js_ext {
        return Err(format!(
            "module '{specifier}' must have .js or .mjs extension"
        ));
    }
    Ok(())
}

fn load_local_module<'js>(
    canon_mod_dir: &Path,
    ctx: &Ctx<'js>,
    path: &str,
) -> Result<Module<'js, Declared>> {
    let canon_target = fs::canonicalize(path)
        .map_err(|e| Error::new_loading_message(path, format!("invalid module path: {e}")))?;
    verify_target_inside_mod_dir(canon_mod_dir, &canon_target, path)
        .map_err(|msg| Error::new_loading_message(path, msg))?;
    let source = fs::read_to_string(&canon_target)
        .map_err(|e| Error::new_loading_message(path, format!("read module failed: {e}")))?;
    Module::declare(ctx.clone(), path, source)
}
