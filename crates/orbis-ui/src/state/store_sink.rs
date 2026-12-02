//! Where the UI's writes go: `OrbisCommand::Store` to the local core, which hands them to the one writer; while
//! connected to a remote core (which owns that Mac's database, not this one) straight to this Mac's own writer.

use super::OrbisApp;
use anyhow::anyhow;
use async_channel::Receiver;
use orbis_control::CoreHandle;
use orbis_control::db::OrbisDb;
use orbis_types::{OrbisCommand, OrbisResponse, StoreWrite};
use std::future::Future;

#[derive(Clone)]
pub enum StoreSink {
    Core(CoreHandle),
    Local(OrbisDb),
}

enum Sent {
    Core(Receiver<OrbisResponse>),
    Local(Receiver<anyhow::Result<bool>>),
}

impl StoreSink {
    /// Hands `write` over without waiting; the future yields `Ok(false)` when it changed nothing (an existing tag
    /// name, say).
    pub fn write(&self, write: StoreWrite) -> impl Future<Output = anyhow::Result<bool>> + 'static + use<> {
        let sent = match self {
            Self::Core(core) => Sent::Core(core.post(OrbisCommand::Store(write))),
            Self::Local(db) => {
                let (tx, rx) = async_channel::bounded(1);
                db.store_then(write, move |done| {
                    let _ = tx.try_send(done.map_err(anyhow::Error::from));
                });
                Sent::Local(rx)
            }
        };
        async move {
            match sent {
                Sent::Core(reply) => match reply.recv().await {
                    Ok(OrbisResponse::Stored { changed }) => Ok(changed),
                    Ok(OrbisResponse::Error { message, .. }) => Err(anyhow!(message)),
                    Ok(other) => Err(anyhow!("unexpected reply to a store write: {other:?}")),
                    Err(_) => Err(anyhow!("the core dropped a store write")),
                },
                Sent::Local(reply) => reply.recv().await.unwrap_or_else(|_| Err(anyhow!("the db writer dropped a store write"))),
            }
        }
    }
}

impl OrbisApp {
    /// Writes without waiting; `then` runs on the UI thread with the outcome.
    pub fn store_write(&self, write: StoreWrite, then: impl FnOnce(&mut OrbisApp, anyhow::Result<bool>) + 'static) {
        self.audio.when(self.writes.write(write), move |app, res, _| then(app, res));
    }
}
