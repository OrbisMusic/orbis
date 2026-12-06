mod summary;

pub use summary::*;

use crate::library_query::LibraryQuery;
use crate::{AutoNumberPlan, FilenameToTagPlan, TagAction};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEEP_INSPECT_CAP: usize = 200;
pub const PREVIEW_DIFF_CAP: usize = 100;
pub const PREVIEW_SCAN_CAP: usize = 500;
pub const MAX_EXPLICIT_TAG_IDS: usize = 10_000;
pub const MAX_SAMPLE_FILES: usize = 50;
pub const MAX_COVER_IMAGE_BYTES: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum TagFieldId {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Year,
    TrackNumber,
    TrackTotal,
    DiscNumber,
    DiscTotal,
    Comment,
    Lyrics,
    Composer,
    Conductor,
    Work,
    Movement,
    MovementNumber,
    Label,
    CatalogNumber,
    Producer,
    Engineer,
    Mastering,
    Soloist,
    Orchestra,
    Isrc,
    Barcode,
}

impl TagFieldId {
    pub const ALL: [Self; 26] = [
        Self::Title,
        Self::Artist,
        Self::AlbumArtist,
        Self::Album,
        Self::Genre,
        Self::Year,
        Self::TrackNumber,
        Self::TrackTotal,
        Self::DiscNumber,
        Self::DiscTotal,
        Self::Comment,
        Self::Lyrics,
        Self::Composer,
        Self::Conductor,
        Self::Work,
        Self::Movement,
        Self::MovementNumber,
        Self::Label,
        Self::CatalogNumber,
        Self::Producer,
        Self::Engineer,
        Self::Mastering,
        Self::Soloist,
        Self::Orchestra,
        Self::Isrc,
        Self::Barcode,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::AlbumArtist => "album_artist",
            Self::Album => "album",
            Self::Genre => "genre",
            Self::Year => "year",
            Self::TrackNumber => "track_number",
            Self::TrackTotal => "track_total",
            Self::DiscNumber => "disc_number",
            Self::DiscTotal => "disc_total",
            Self::Comment => "comment",
            Self::Lyrics => "lyrics",
            Self::Composer => "composer",
            Self::Conductor => "conductor",
            Self::Work => "work",
            Self::Movement => "movement",
            Self::MovementNumber => "movement_number",
            Self::Label => "label",
            Self::CatalogNumber => "catalog_number",
            Self::Producer => "producer",
            Self::Engineer => "engineer",
            Self::Mastering => "mastering",
            Self::Soloist => "soloist",
            Self::Orchestra => "orchestra",
            Self::Isrc => "isrc",
            Self::Barcode => "barcode",
        }
    }

    pub const fn is_classical_or_credit(self) -> bool {
        matches!(
            self,
            Self::Composer
                | Self::Conductor
                | Self::Work
                | Self::Movement
                | Self::MovementNumber
                | Self::Label
                | Self::CatalogNumber
                | Self::Producer
                | Self::Engineer
                | Self::Mastering
                | Self::Soloist
                | Self::Orchestra
                | Self::Isrc
                | Self::Barcode
        )
    }

    pub fn from_key(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TagTarget {
    TrackIds { ids: Vec<String> },
    Album { cluster_key: String },
    Artist { artist_key: String },
    Query { query: Box<LibraryQuery>, excluded: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "op", content = "val", rename_all = "snake_case")]
pub enum FieldEdit<T> {
    #[default]
    Keep,
    Set(T),
    Clear,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct TagFormPatch {
    pub fields: BTreeMap<TagFieldId, FieldEdit<String>>,
}

impl TagFormPatch {
    pub fn set(&mut self, field: TagFieldId, val: impl Into<String>) {
        self.fields.insert(field, FieldEdit::Set(val.into()));
    }

    pub fn clear(&mut self, field: TagFieldId) {
        self.fields.insert(field, FieldEdit::Clear);
    }

    pub fn keep(&mut self, field: TagFieldId) {
        self.fields.remove(&field);
    }

    pub fn is_empty(&self) -> bool {
        self.fields.values().all(|v| matches!(v, FieldEdit::Keep))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CoverEdit {
    Replace { bytes: Vec<u8>, mime: String },
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "plan", rename_all = "snake_case")]
pub enum TagPlan {
    Form(TagFormPatch),
    Extended(BTreeMap<String, FieldEdit<String>>),
    Cover(CoverEdit),
    FormAndCover { form: TagFormPatch, cover: CoverEdit },
    FilenameToTag(FilenameToTagPlan),
    AutoNumber(AutoNumberPlan),
    Actions(Vec<TagAction>),
}
