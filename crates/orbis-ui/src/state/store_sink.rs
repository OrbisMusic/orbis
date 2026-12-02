//! Where the UI's writes go: `OrbisCommand::Store` on the core handle, which hands them to this Mac's one writer
//! (also while connected to a remote core, which owns that Mac's database, not this one: `LocalCatalog::attach`).

use super::OrbisApp;
use anyhow::anyhow;
use orbis_control::CoreHandle;
use orbis_types::{OrbisCommand, OrbisResponse, StoreWrite};
use std::future::Future;

#[derive(Clone)]
pub struct StoreSink(pub CoreHandle);

impl StoreSink {
    /// Hands `write` over without waiting; the future yields `Ok(false)` when it changed nothing (an existing tag
    /// name, say).
    pub fn write(&self, write: StoreWrite) -> impl Future<Output = anyhow::Result<bool>> + 'static + use<> {
        let reply = self.0.post(OrbisCommand::Store(write));
        async move {
            match reply.recv().await {
                Ok(OrbisResponse::Stored { changed }) => Ok(changed),
                Ok(OrbisResponse::Error { message, .. }) => Err(anyhow!(message)),
                Ok(other) => Err(anyhow!("unexpected reply to a store write: {other:?}")),
                Err(_) => Err(anyhow!("the core dropped a store write")),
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
