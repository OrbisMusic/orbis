//! Work on this Mac the UI asks for through `QueryHandle` besides catalog reads; `orbis-control` runs it off the UI
//! thread (decoding a file for its spectrogram, opening an audio output for a live radio stream).

use crate::queries::Reply;
use crate::spectro_verdict::{Claims, Verdict};
use crate::spectrogram::Spectrogram;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

pub type SpectrogramColumnCallback = Box<dyn FnMut(usize, &[u8]) + Send>;
pub type SpectrogramDoneCallback = Box<dyn FnOnce(Result<(Spectrogram, Verdict), String>) + Send>;

/// One file's spectrogram analysis, at utility QoS: `on_column(col, rows)` fires as each column is finished, `done`
/// once with the result (or why it failed). Setting `cancel` stops it.
pub struct SpectrogramJob {
    pub path: PathBuf,
    pub duration_s: f64,
    pub cols: usize,
    pub rows: usize,
    pub claims: Claims,
    pub cancel: Arc<AtomicBool>,
    pub on_column: SpectrogramColumnCallback,
    pub done: SpectrogramDoneCallback,
}

/// A live radio stream (`reader`, container `ext`) to play on the default output; the reply is `None` when no output
/// opens.
pub struct LiveRadioJob {
    pub reader: Box<dyn std::io::Read + Send + Sync>,
    pub ext: String,
    pub volume: f32,
    pub reply: Reply<LiveRadio>,
}

/// A playing live radio stream; dropping it stops the stream.
pub struct LiveRadio {
    volume: Sender<f32>,
    failed: Arc<AtomicBool>,
}

impl LiveRadio {
    /// The player's side: `volume` reaches the stream, which sets `failed` once it stops on its own.
    pub fn new(volume: Sender<f32>, failed: Arc<AtomicBool>) -> Self {
        Self { volume, failed }
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.volume.send(volume);
    }

    /// The stream could not be decoded, the server ended it, or its output device went away.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}
