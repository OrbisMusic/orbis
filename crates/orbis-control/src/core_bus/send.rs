//! Sending commands from a `CoreHandle`. A `Store` write goes straight to the local writer, which answers the caller
//! itself: neither the core thread nor the caller's thread waits on the disk for it.

use super::CoreHandle;
use async_channel::Receiver;
use orbis_types::{OrbisCommand, OrbisResponse};

impl CoreHandle {
    /// A `Store` write handed to the local writer, which answers on the returned receiver, and tag separators set for
    /// this process (whose writer parses with them); any other command back.
    #[allow(clippy::result_large_err)]
    fn to_writer(&self, cmd: OrbisCommand) -> std::result::Result<Receiver<OrbisResponse>, OrbisCommand> {
        match (cmd, &self.writer) {
            (OrbisCommand::SetExtraSeparators { separators }, Some(_)) => {
                orbis_db::separators::set_extra_separators(&separators);
                let (tx, rx) = async_channel::bounded(1);
                let _ = tx.try_send(OrbisResponse::Ok { message: "separators set".into() });
                Ok(rx)
            }
            (OrbisCommand::Store(write), Some(db)) => {
                let (tx, rx) = async_channel::bounded(1);
                db.store_then(write, move |done| {
                    let _ = tx.try_send(match done {
                        Ok(changed) => OrbisResponse::Stored { changed },
                        Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
                    });
                });
                Ok(rx)
            }
            (cmd, _) => Err(cmd),
        }
    }

    pub async fn send(&self, cmd: OrbisCommand) -> OrbisResponse {
        let cmd = match self.to_writer(cmd) {
            Ok(reply) => {
                return reply.recv().await.unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "db writer dropped reply".into() });
            }
            Err(cmd) => cmd,
        };
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send((cmd, tx)).await.is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() })
    }

    /// Queues `cmd` without waiting. The reply lands on the returned receiver, which closes without one when the core
    /// is gone or its queue is full (the local core's queue is unbounded).
    pub fn post(&self, cmd: OrbisCommand) -> Receiver<OrbisResponse> {
        let cmd = match self.to_writer(cmd) {
            Ok(reply) => return reply,
            Err(cmd) => cmd,
        };
        let (tx, rx) = async_channel::bounded(1);
        let _ = self.req_tx.try_send((cmd, tx));
        rx
    }

    pub fn send_blocking(&self, cmd: OrbisCommand) -> OrbisResponse {
        let cmd = match self.to_writer(cmd) {
            Ok(reply) => {
                return reply.recv_blocking().unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "db writer dropped reply".into() });
            }
            Err(cmd) => cmd,
        };
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send_blocking((cmd, tx)).is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv_blocking().unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() })
    }
}
