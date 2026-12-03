//! Persistent listener profile (`user_profile` table in SQLite).

use crate::{OrbisStore, Result};
use orbis_types::{AvatarKind, DEFAULT_PROFILE_ID, UserProfile};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;

pub(crate) const SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS user_profile ( \
        id TEXT PRIMARY KEY, \
        display_name TEXT NOT NULL, \
        avatar_kind TEXT NOT NULL, \
        avatar_value TEXT, \
        onboarding_completed INTEGER NOT NULL DEFAULT 0, \
        updated_at INTEGER NOT NULL \
    );";

fn encode_avatar(avatar: &AvatarKind) -> (&'static str, Option<String>) {
    match avatar {
        AvatarKind::Initials => ("initials", None),
        AvatarKind::Preset(idx) => ("preset", Some(idx.to_string())),
        AvatarKind::CustomFile(path) => ("custom", Some(path.to_string_lossy().into_owned())),
    }
}

fn decode_avatar(kind: &str, value: Option<String>) -> AvatarKind {
    match kind {
        "preset" => value.and_then(|v| v.parse::<u8>().ok()).map(AvatarKind::Preset).unwrap_or(AvatarKind::Initials),
        "custom" => value.filter(|s| !s.is_empty()).map(|s| AvatarKind::CustomFile(PathBuf::from(s))).unwrap_or(AvatarKind::Initials),
        _ => AvatarKind::Initials,
    }
}

pub(crate) fn save_user_profile(conn: &Connection, profile: &UserProfile) -> Result<bool> {
    let id = if profile.id.trim().is_empty() { DEFAULT_PROFILE_ID } else { profile.id.as_str() };
    let (kind, value) = encode_avatar(&profile.avatar);
    let completed = i64::from(profile.onboarding_completed);
    let updated = profile.updated_at_unix as i64;
    let changed = conn.execute(
        "INSERT INTO user_profile (id, display_name, avatar_kind, avatar_value, onboarding_completed, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT(id) DO UPDATE SET \
             display_name = excluded.display_name, \
             avatar_kind = excluded.avatar_kind, \
             avatar_value = excluded.avatar_value, \
             onboarding_completed = excluded.onboarding_completed, \
             updated_at = excluded.updated_at \
         WHERE display_name != excluded.display_name \
            OR avatar_kind != excluded.avatar_kind \
            OR avatar_value IS NOT excluded.avatar_value \
            OR onboarding_completed != excluded.onboarding_completed \
            OR updated_at != excluded.updated_at",
        params![id, profile.display_name, kind, value, completed, updated],
    )?;
    Ok(changed > 0)
}

pub(crate) fn load_user_profile(conn: &Connection) -> Result<UserProfile> {
    let row: Option<(String, String, String, Option<String>, i64, i64)> = conn
        .query_row(
            "SELECT id, display_name, avatar_kind, avatar_value, onboarding_completed, updated_at \
             FROM user_profile WHERE id = ?1",
            params![DEFAULT_PROFILE_ID],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    if let Some((id, display_name, kind, value, completed, updated)) = row {
        return Ok(UserProfile {
            id,
            display_name,
            avatar: decode_avatar(&kind, value),
            onboarding_completed: completed != 0,
            updated_at_unix: updated.max(0) as u64,
        });
    }
    // Existing databases with tracks skip the first-run wizard automatically.
    let has_tracks: i64 = conn.query_row("SELECT EXISTS(SELECT 1 FROM tracks LIMIT 1)", [], |r| r.get(0)).unwrap_or(0);
    Ok(UserProfile { onboarding_completed: has_tracks != 0, ..Default::default() })
}

impl OrbisStore {
    pub fn load_user_profile(&self) -> UserProfile {
        load_user_profile(&self.conn).unwrap_or_default()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::OrbisDb;
    use orbis_types::{StoreWrite, Track};

    fn test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orbis-up-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empty_db_starts_with_onboarding_incomplete_and_persists_profile() {
        let dir = test_dir("empty");
        let db = OrbisDb::open(&dir.join("orbis.sqlite")).unwrap();
        let store = db.open_store(dir.clone()).unwrap();

        let initial = store.load_user_profile();
        assert!(!initial.onboarding_completed);
        assert_eq!(initial.id, DEFAULT_PROFILE_ID);

        let profile = UserProfile {
            id: DEFAULT_PROFILE_ID.into(),
            display_name: "Boss".into(),
            avatar: AvatarKind::Preset(2),
            onboarding_completed: true,
            updated_at_unix: 1_700_000_123,
        };
        assert!(db.store(StoreWrite::UserProfile(profile.clone())).unwrap());
        // Writing the exact same profile again reports unchanged.
        assert!(!db.store(StoreWrite::UserProfile(profile.clone())).unwrap());
        assert_eq!(store.load_user_profile(), profile);
    }

    #[test]
    fn existing_library_without_profile_defaults_to_completed() {
        let dir = test_dir("existing");
        let db = OrbisDb::open(&dir.join("orbis.sqlite")).unwrap();
        let tr = Track {
            id: "t1".into(),
            title: "Song".into(),
            album: "Alb".into(),
            artist: "Art".into(),
            genre: "Jazz".into(),
            duration: 120.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: dir.join("song.flac"),
        };
        db.store(StoreWrite::UserTracks(vec![tr])).unwrap();
        let store = db.open_store(dir.clone()).unwrap();
        assert!(store.load_user_profile().onboarding_completed);
    }
}
