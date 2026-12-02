//! Typed errors for mod mounting, module loading and capability checks.

/// Errors from mounting and reloading mods.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A mod failed to load, init or render; the text is what `mods/<name>.error` shows.
    #[error("{0}")]
    Mount(String),
    /// The mod directory cannot be canonicalized or is not a directory.
    #[error("{0}")]
    ModDir(String),
    /// QuickJS could not allocate a runtime.
    #[error("QuickJS runtime init failed: {0}")]
    Runtime(#[from] rquickjs::Error),
}

/// `Result` with the shell [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Capability enforcement and bounded async I/O errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CapError {
    #[error("capability not declared in mod manifest")]
    NotDeclared,
    #[error("capability not granted by user settings")]
    NotGranted,
    #[error("path is protected by anti-escalation guard")]
    ProtectedPath,
    #[error("network domain not allowed by manifest")]
    DomainNotAllowed,
    #[error("executable binary not allowed by manifest")]
    BinaryNotAllowed,
    #[error("target path is not a regular file")]
    NotRegularFile,
    #[error("file exceeds 1 MiB size limit")]
    FileTooLarge,
    #[error("io error: {0}")]
    IoError(String),
}

#[cfg(test)]
mod tests {
    use super::{CapError, Error};
    use crate::ModModuleResolver;
    use std::path::Path;

    #[test]
    fn missing_mod_dir_is_mod_dir_error() {
        let res = ModModuleResolver::new(Path::new("/nonexistent/orbis-shell-error-test"));
        assert!(matches!(res, Err(Error::ModDir(_))));
    }

    #[test]
    fn cap_error_text_is_unchanged() {
        assert_eq!(CapError::IoError("x".into()).to_string(), "io error: x");
        assert_eq!(CapError::FileTooLarge.to_string(), "file exceeds 1 MiB size limit");
    }
}
