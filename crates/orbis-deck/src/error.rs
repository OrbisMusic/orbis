//! Typed errors for deck config files: I/O, JSON, file watching and validation.

use std::fmt;

/// Errors from reading, validating and writing deck config files.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Watch(#[from] notify::Error),
    /// A file or value failed validation; the text names what and why.
    #[error("{0}")]
    Invalid(String),
    /// The `studio-reference` layout compiled into the binary does not parse.
    #[error("shipped studio-reference layout")]
    ShippedLayout(#[source] serde_json::Error),
    /// `context` explains what was being done when `source` happened.
    #[error(fmt = fmt_context)]
    Context { context: String, source: Box<Error> },
}

/// `Result` with the deck [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Same text as `anyhow`: `{}` shows the context only, `{:#}` the whole chain.
fn fmt_context(context: &str, source: &Error, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if f.alternate() { write!(f, "{context}: {source:#}") } else { f.write_str(context) }
}

/// Adds a human-readable context to a failure, like `anyhow::Context`.
pub trait Context<T> {
    fn context(self, context: impl Into<String>) -> Result<T>;
    fn with_context<S: Into<String>>(self, f: impl FnOnce() -> S) -> Result<T>;
}

impl<T, E: Into<Error>> Context<T> for std::result::Result<T, E> {
    fn context(self, context: impl Into<String>) -> Result<T> {
        self.map_err(|e| Error::Context { context: context.into(), source: Box::new(e.into()) })
    }

    fn with_context<S: Into<String>>(self, f: impl FnOnce() -> S) -> Result<T> {
        self.map_err(|e| Error::Context { context: f().into(), source: Box::new(e.into()) })
    }
}

/// `return Err(Error::Invalid(format!(..)))`, the typed stand-in for `anyhow::bail!`.
macro_rules! bail {
    ($($arg:tt)*) => {
        return Err($crate::error::Error::Invalid(format!($($arg)*)))
    };
}
pub(crate) use bail;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{Context, Error, Result};

    #[test]
    fn context_prints_like_anyhow() {
        let err: Result<()> = Err(std::io::Error::other("disk gone")).context("read layout x");
        let err = err.unwrap_err();
        assert_eq!(format!("{err}"), "read layout x");
        assert_eq!(format!("{err:#}"), "read layout x: disk gone");
        assert_eq!(format!("{:#}", anyhow::Error::new(err)), "read layout x: disk gone");
    }

    #[test]
    fn bail_is_invalid() {
        fn f() -> Result<()> {
            bail!("bad {}", 1);
        }
        assert!(matches!(f(), Err(Error::Invalid(m)) if m == "bad 1"));
    }
}
