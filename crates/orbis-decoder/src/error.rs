use std::path::PathBuf;

/// Why a file or stream cannot be decoded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("open {}", path.display())]
    Open { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Symphonia(#[from] symphonia::core::errors::Error),
    #[error("no supported audio track")]
    NoAudioTrack,
    #[error("decoder panicked on {0}")]
    Panicked(String),
    #[error("{0}")]
    InvalidDsd(String),
    #[error("cannot make a file URL from the path")]
    BadPath,
    #[error("{call} failed: OSStatus {status}")]
    AudioToolbox { call: &'static str, status: i32 },
    #[cfg(not(target_os = "macos"))]
    #[error("AudioToolbox is only available on macOS")]
    NoAudioToolbox,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Keeps `error` in `slot` if it is the first read failure: a truncated file stops with `UnexpectedEof`, which is an
/// early end, while a dropped NAS or unplugged disk fails with anything else.
pub(crate) fn keep_read_error(slot: &mut Option<String>, error: &std::io::Error) {
    if error.kind() != std::io::ErrorKind::UnexpectedEof {
        slot.get_or_insert_with(|| error.to_string());
    }
}

/// An `OSStatus` as people look it up: a four-character code such as `'dta?'` when every byte is printable, else the number.
#[cfg(target_os = "macos")]
pub(crate) fn status_text(status: i32) -> String {
    let bytes = status.to_be_bytes();
    if bytes.iter().all(|b| (b' '..=b'~').contains(b)) { format!("'{}'", String::from_utf8_lossy(&bytes)) } else { status.to_string() }
}

#[cfg(test)]
mod tests {
    use super::keep_read_error;
    use std::io::{Error, ErrorKind};

    #[test]
    fn only_the_first_real_read_error_is_kept() {
        let mut slot = None;
        keep_read_error(&mut slot, &Error::from(ErrorKind::UnexpectedEof));
        assert_eq!(slot, None);
        keep_read_error(&mut slot, &Error::new(ErrorKind::NotConnected, "host is down"));
        keep_read_error(&mut slot, &Error::new(ErrorKind::BrokenPipe, "later"));
        assert_eq!(slot.as_deref(), Some("host is down"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn statuses_read_as_four_character_codes_or_numbers() {
        // `kAudioFileInvalidFileError` and `kAudioFilePositionError`.
        assert_eq!(super::status_text(0x6474_613F), "'dta?'");
        assert_eq!(super::status_text(-40), "-40");
    }
}
