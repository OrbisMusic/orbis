//! Where the UI's writes go: `OrbisCommand::Store` to the local core, which hands them to the one writer; while
//! connected to a remote core (which owns that Mac's database, not this one) straight to this Mac's own writer.

use anyhow::anyhow;
use orbis_control::CoreHandle;
use orbis_db::OrbisDb;
use orbis_types::{OrbisCommand, OrbisResponse, StoreWrite};

#[derive(Clone)]
pub enum StoreSink {
    Core(CoreHandle),
    Local(OrbisDb),
}

impl StoreSink {
    /// Writes and waits for it to be on disk; `Ok(false)` when it changed nothing (an existing tag name, say).
    pub fn write(&self, write: StoreWrite) -> anyhow::Result<bool> {
        match self {
            Self::Core(core) => match core.send_blocking(OrbisCommand::Store(write)) {
                OrbisResponse::Stored { changed } => Ok(changed),
                OrbisResponse::Error { message, .. } => Err(anyhow!(message)),
                other => Err(anyhow!("unexpected reply to a store write: {other:?}")),
            },
            Self::Local(db) => Ok(db.store(write)?),
        }
    }
}
