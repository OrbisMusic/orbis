//! Blocking `Read` over a live HTTP(S) audio stream (internet radio), fed by its own network thread.

use crate::security::{USER_AGENT, ensure_tls_provider};
use std::io::{self, Read};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

type Chunk = io::Result<Vec<u8>>;

/// Bytes of a live stream; dropping it ends the network thread at its next chunk.
pub struct LiveStreamReader {
    // Mutex only because symphonia's `MediaSource` must be `Sync`; the reader has one owner.
    rx: Mutex<Receiver<Chunk>>,
    buf: Vec<u8>,
    pos: usize,
}

/// Starts fetching `url` (any http/https host: radio URLs are user-chosen, like the AVPlayer path).
///
/// # Errors
/// Returns an error for a non-http(s) URL or if the network thread cannot start; connection
/// errors surface later from `read`.
pub fn open_live_stream(url: &str) -> io::Result<LiveStreamReader> {
    let url = reqwest::Url::parse(url.trim()).map_err(io::Error::other)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(io::Error::other(format!("unsupported stream scheme: {}", url.scheme())));
    }
    // ~1 MB of backpressure: the bounded send blocks this thread's runtime, which runs only this task.
    let (tx, rx) = sync_channel::<Chunk>(64);
    std::thread::Builder::new().name("orbis-live-stream".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };
        rt.block_on(async move {
            ensure_tls_provider();
            let resp = async {
                reqwest::Client::builder()
                    .user_agent(USER_AGENT)
                    .connect_timeout(Duration::from_secs(15))
                    .read_timeout(Duration::from_secs(20))
                    .build()?
                    .get(url)
                    .send()
                    .await?
                    .error_for_status()
            }
            .await;
            let mut resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Err(io::Error::other(e)));
                    return;
                }
            };
            loop {
                let item = match resp.chunk().await {
                    Ok(Some(c)) => Ok(c.to_vec()),
                    Ok(None) => return,
                    Err(e) => Err(io::Error::other(e)),
                };
                let failed = item.is_err();
                if tx.send(item).is_err() || failed {
                    return;
                }
            }
        });
    })?;
    Ok(LiveStreamReader { rx: Mutex::new(rx), buf: Vec::new(), pos: 0 })
}

impl Read for LiveStreamReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.buf.len() {
            match self.rx.get_mut().unwrap_or_else(PoisonError::into_inner).recv() {
                Ok(Ok(chunk)) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_chunks_in_order_then_surfaces_the_error() {
        let (tx, rx) = sync_channel::<Chunk>(4);
        tx.send(Ok(b"Og".to_vec())).unwrap();
        tx.send(Ok(Vec::new())).unwrap();
        tx.send(Ok(b"gS".to_vec())).unwrap();
        tx.send(Err(io::Error::other("reset"))).unwrap();
        let mut r = LiveStreamReader { rx: Mutex::new(rx), buf: Vec::new(), pos: 0 };
        let mut got = [0u8; 4];
        r.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"OggS");
        assert!(r.read(&mut got).is_err());
    }

    #[test]
    fn rejects_non_http_urls() {
        assert!(open_live_stream("file:///etc/passwd").is_err());
    }
}
