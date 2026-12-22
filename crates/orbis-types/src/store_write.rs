//! The UI's writes to the store, carried by `OrbisCommand::Store` to the one writer in `orbis-db`.

use crate::catalog_keys::KeyMove;
use crate::enrich::{EnrichJob, EnrichOutcome};
use crate::{ActionGroup, AlbumMetadata, ArtistMetadata, PersistedSession, Track, TrackMetadata, UserProfile};
use serde::{Deserialize, Serialize};

/// One write; the answer says whether it changed anything (`OrbisResponse::Stored`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum StoreWrite {
    /// Saves tracks into the catalog; each becomes the newest in "#" order (a re-save moves it to the top).
    UserTracks(Vec<Track>),
    Session(Box<PersistedSession>),
    TrackMetadata(TrackMetadata),
    AlbumMetadata(AlbumMetadata),
    ArtistMetadata(ArtistMetadata),
    /// Copies the dossier of each album's old key to its new one, unless that has its own.
    CarryDossiers(Vec<KeyMove>),
    TrackTag {
        track: String,
        tag: String,
        on: bool,
    },
    /// Unchanged when a tag with the same case-insensitive name exists (or the name is empty).
    CreateUserTag {
        name: String,
        color_hex: u32,
    },
    /// Unchanged when no tag had that name.
    DeleteUserTag(String),
    UserProfile(UserProfile),
    SaveTagActionGroup(ActionGroup),
    DeleteTagActionGroup(String),
    /// How a background lookup ended; unchanged when the job was queued anew while it ran.
    EnrichSettled(EnrichJob, EnrichOutcome),
}
