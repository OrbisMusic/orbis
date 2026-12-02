//! The display columns from outside the writer: who hears that they changed, and the launch pass over them.

use super::OrbisDb;
use super::actor::WriteOp;
use crate::Result;
use orbis_types::catalog_keys::Renames;
use std::time::Instant;

impl OrbisDb {
    /// `f` runs on the writer thread after each write that changed what the library shows, with the album/artist keys
    /// the online overlay renamed (often none). One watcher: a later call replaces it.
    pub fn watch_display(&self, f: impl Fn(Renames) + Send + 'static) {
        let _ = self.writer_tx.send(WriteOp::WatchDisplay(Box::new(f)));
    }

    /// The launch pass: recomputes every catalog row's display columns (volumes mounted or gone since the last run, rows
    /// an older release wrote), a batch per write at the scan's CPU share; only changed rows are written. Run it on a
    /// background thread.
    pub fn refresh_display_all(&self) -> Result<()> {
        let mut after = 0;
        loop {
            let started = Instant::now();
            let Some(next) = self.send_op(|tx| WriteOp::RefreshDisplay(after, tx))? else { return Ok(()) };
            after = next;
            std::thread::sleep(crate::scanner::throttle(started.elapsed()));
        }
    }
}
