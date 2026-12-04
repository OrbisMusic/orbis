//! The app's one `QueryHandle`: catalog reads go on to `orbis-db`'s readers in order, while the work on this Mac's
//! files and outputs (`orbis_types::local_work`) runs here, each job on a thread of its own.

use orbis_audio::LiveStream;
use orbis_types::local_work::{LiveRadio, LiveRadioJob, SpectrogramJob};
use orbis_types::{QueryHandle, QueryRequest, Reply};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;

/// How often a live stream's thread looks whether the stream stopped on its own.
const LIVE_HEALTH_EVERY: Duration = Duration::from_millis(100);
const LYRICS_WORKERS: usize = 4;
const LYRICS_QUEUE: usize = 64;

/// A handle that serves local work and hands every catalog read to `catalog`; `catalog` itself if no thread starts.
/// The thread stops once every clone of the returned handle is dropped.
pub fn serve_local_work(catalog: QueryHandle) -> QueryHandle {
    serve_local_work_with_db(catalog, None)
}

pub(crate) fn serve_local_work_with_db(catalog: QueryHandle, db: Option<orbis_db::OrbisDb>) -> QueryHandle {
    let (tx, rx) = async_channel::unbounded::<QueryRequest>();
    let (fwd_tx, fwd_rx) = async_channel::unbounded::<QueryRequest>();
    let forward = catalog.clone();
    let fwd_spawned = thread::Builder::new().name("orbis-catalog-forward".into()).spawn(move || {
        while let Ok(req) = fwd_rx.recv_blocking() {
            let _ = forward.0.send_blocking(req);
        }
    });
    if let Err(e) = fwd_spawned {
        eprintln!("orbis: the catalog forward thread could not start: {e}");
        return catalog;
    }

    let lyrics_tx = start_lyrics_pool();
    let inspect_tx = crate::tag_inspect::start_inspect_pool(db);
    let spawned = thread::Builder::new().name("orbis-local-work".into()).spawn(move || {
        while let Ok(request) = rx.recv_blocking() {
            match request {
                QueryRequest::LocalLyrics(path, reply) => {
                    if let Err(err) = lyrics_tx.try_send((path, reply)) {
                        eprintln!("orbis: lyrics worker queue full, dropping request: {err}");
                    }
                }
                QueryRequest::InspectTags(req, reply) => {
                    if let Err(err) = inspect_tx.try_send((req, reply)) {
                        eprintln!("orbis: tag inspect worker queue full, dropping request: {err}");
                    }
                }
                QueryRequest::ReadTrackCover(path, reply) => spawn("orbis-cover-read", move || {
                    if !reply.is_closed() {
                        let _ = reply.try_send(orbis_library::read_embedded_cover(&path).ok().flatten());
                    }
                }),
                QueryRequest::Spectrogram(job) => spawn("orbis-spectrogram", move || spectrogram(job)),
                QueryRequest::LiveRadio(job) => spawn("orbis-live-radio", move || live_radio(job)),
                // Readers that are gone drop the read: its reply closes, which the asker reads as `None`.
                other => {
                    let _ = fwd_tx.try_send(other);
                }
            }
        }
    });
    match spawned {
        Ok(_) => QueryHandle(tx),
        Err(e) => {
            eprintln!("orbis: the local work thread could not start: {e}");
            catalog
        }
    }
}

fn start_lyrics_pool() -> async_channel::Sender<(PathBuf, Reply<(String, String)>)> {
    let (tx, rx) = async_channel::bounded::<(PathBuf, Reply<(String, String)>)>(LYRICS_QUEUE);
    for i in 0..LYRICS_WORKERS {
        let rx = rx.clone();
        if let Err(e) = thread::Builder::new().name(format!("orbis-lyrics-{i}")).spawn(move || {
            while let Ok((path, reply)) = rx.recv_blocking() {
                if !reply.is_closed() {
                    let _ = reply.try_send(orbis_library::read_local_lyrics(&path));
                }
            }
        }) {
            eprintln!("orbis: lyrics worker {i} could not start: {e}");
        }
    }
    tx
}

/// A job whose thread cannot start is dropped, so its reply closes unanswered.
fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    if let Err(e) = thread::Builder::new().name(name.into()).spawn(job) {
        eprintln!("orbis: {name} could not start: {e}");
    }
}

fn spectrogram(job: SpectrogramJob) {
    let SpectrogramJob { path, duration_s, cols, rows, claims, cancel, on_column, done } = job;
    orbis_analysis::set_utility_qos();
    let out = orbis_analysis::spectrogram::compute_spectrogram(&path, duration_s, cols, rows, &cancel, on_column)
        .map(|s| {
            let v = orbis_types::spectro_verdict::assess(&s, &claims);
            (s, v)
        })
        .map_err(|e| e.to_string());
    done(out);
}

/// The output stream is not `Send`: it is opened, kept and dropped on this thread, which ends with the player's
/// `LiveRadio`.
fn live_radio(job: LiveRadioJob) {
    let LiveRadioJob { reader, ext, volume, reply } = job;
    let Some(live) = LiveStream::start(reader, &ext, volume) else {
        let _ = reply.try_send(None);
        return;
    };
    let (volume_tx, volume_rx) = std::sync::mpsc::channel::<f32>();
    let failed = Arc::new(AtomicBool::new(false));
    if reply.try_send(Some(LiveRadio::new(volume_tx, Arc::clone(&failed)))).is_err() {
        return;
    }
    loop {
        match volume_rx.recv_timeout(LIVE_HEALTH_EVERY) {
            Ok(v) => live.set_volume(v),
            Err(RecvTimeoutError::Timeout) => {
                if live.failed() {
                    failed.store(true, Ordering::Release);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
