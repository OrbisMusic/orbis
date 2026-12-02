use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What a backup archive includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupScope {
    pub catalog: bool,
    pub user_data: bool,
    pub settings: bool,
    pub packs: bool,
}

impl Default for BackupScope {
    fn default() -> Self {
        Self { catalog: true, user_data: true, settings: true, packs: true }
    }
}

impl BackupScope {
    pub fn any(self) -> bool {
        self.catalog || self.user_data || self.settings || self.packs
    }

    pub fn labels(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.catalog {
            out.push("Catalog");
        }
        if self.user_data {
            out.push("User Data");
        }
        if self.settings {
            out.push("Settings");
        }
        if self.packs {
            out.push("Packs");
        }
        out
    }
}

/// Automatic backup cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BackupSchedule {
    #[default]
    Off,
    Daily,
    Weekly,
}

impl BackupSchedule {
    pub fn interval_secs(self) -> Option<u64> {
        match self {
            Self::Off => None,
            Self::Daily => Some(86_400),
            Self::Weekly => Some(7 * 86_400),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Daily => "Daily",
            Self::Weekly => "Weekly",
        }
    }
}

/// Where a backup version is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BackupLocation {
    #[default]
    Local,
    GoogleDrive,
    S3,
}

/// Persistent user configuration for backups and cloud targets (secrets live in macOS Keychain).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupConfig {
    pub scope: BackupScope,
    pub local_dir: Option<PathBuf>,
    pub schedule: BackupSchedule,
    pub retention: usize,
    pub last_auto_backup_unix: u64,
    pub gdrive_client_id: String,
    pub gdrive_folder_id: Option<String>,
    pub gdrive_email: Option<String>,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_prefix: String,
    pub s3_access_key: String,
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            scope: BackupScope::default(),
            local_dir: None,
            schedule: BackupSchedule::Off,
            retention: 10,
            last_auto_backup_unix: 0,
            gdrive_client_id: String::new(),
            gdrive_folder_id: None,
            gdrive_email: None,
            s3_endpoint: String::new(),
            s3_region: "us-east-1".into(),
            s3_bucket: String::new(),
            s3_prefix: "orbis-backups/".into(),
            s3_access_key: String::new(),
        }
    }
}

/// Metadata stored inside each `.orbisbackup` archive (`manifest.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub format_version: u32,
    pub app_version: String,
    pub created_unix: u64,
    pub scope: BackupScope,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub track_count: usize,
}

/// One discovered backup version (local file or cloud object).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupVersionEntry {
    pub id: String,
    pub file_name: String,
    pub created_unix: u64,
    pub size_bytes: u64,
    pub scope: BackupScope,
    pub location: BackupLocation,
    pub note: String,
    pub local_path: Option<PathBuf>,
    pub remote_id: Option<String>,
}

/// Portable user-state snapshot saved inside `user_data.json` for selective restore.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserDataSnapshot {
    pub liked: Vec<String>,
    pub playlists: Vec<crate::Playlist>,
    pub listen_later: Vec<crate::ListenLaterItem>,
    pub ratings: std::collections::BTreeMap<String, u8>,
    pub play_counts: std::collections::BTreeMap<String, u32>,
    pub bookmarks: Vec<crate::Bookmark>,
    pub reference_recordings: std::collections::BTreeMap<String, String>,
    pub liked_works: Vec<String>,
    pub removed_tracks: Vec<String>,
}

/// Default local folder for `.orbisbackup` archives.
pub fn default_backup_dir() -> PathBuf {
    crate::OrbisPaths::current().backups
}
