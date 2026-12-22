//! Selective backup & restore manager (Local `.orbisbackup`, Google Drive, S3/R2/MinIO).

mod archive;
pub mod gdrive;
mod gdrive_oauth;
mod helpers;
pub mod s3;
mod s3_sig;

use crate::{CoreHandle, secrets};
use helpers::{
    apply_user_data, collect_pack_files, copy_dir_all, copy_user_data_into, enforce_retention, snapshot_user_data, staged_archive_path,
    strip_user_data_from_settings,
};
use orbis_types::{
    BackupConfig, BackupLocation, BackupManifest, BackupScope, BackupVersionEntry, PersistedSession, StoreWrite, UserDataSnapshot, default_backup_dir,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEYCHAIN_SERVICE: &str = "app.orbis.music.backup";

fn set_secret(account: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return delete_secret(account);
    }
    secrets::set_secret(KEYCHAIN_SERVICE, account, value).map_err(|e| e.to_string())
}

fn get_secret(account: &str) -> Option<String> {
    secrets::get_secret(KEYCHAIN_SERVICE, account)
}

fn delete_secret(account: &str) -> Result<(), String> {
    secrets::delete_secret(KEYCHAIN_SERVICE, account).map(|_| ()).map_err(|e| e.to_string())
}

/// Result of restoring a `.orbisbackup` archive.
#[derive(Debug, Clone)]
pub struct RestoreOutcome {
    pub updated_session: Option<PersistedSession>,
    pub restored_catalog: bool,
    pub restored_packs: bool,
    pub auto_snapshot: Option<BackupVersionEntry>,
}

pub fn resolved_dir(cfg: &BackupConfig) -> PathBuf {
    cfg.local_dir.clone().unwrap_or_else(default_backup_dir)
}

/// Creates a `.orbisbackup` archive for the selected `scope`, saves it locally, and trims old versions.
pub fn create_backup(core: &CoreHandle, cfg: &BackupConfig, session: &PersistedSession, packs_dir: &Path, note: &str) -> Result<BackupVersionEntry, String> {
    let entry = create_backup_unpruned(core, cfg, session, packs_dir, note)?;
    enforce_retention(&resolved_dir(cfg), cfg.retention.max(1));
    Ok(entry)
}

fn create_backup_unpruned(
    core: &CoreHandle,
    cfg: &BackupConfig,
    session: &PersistedSession,
    packs_dir: &Path,
    note: &str,
) -> Result<BackupVersionEntry, String> {
    if !cfg.scope.any() {
        return Err("Select at least one backup category".into());
    }
    let db = core.writer().ok_or_else(|| "Backup requires a local database".to_string())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dir = resolved_dir(cfg);
    fs::create_dir_all(&dir).map_err(|e| format!("create backup dir: {e}"))?;

    let stage = dir.join(format!(".stage-{now}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("stage dir: {e}"))?;
    let res = build_staged_archive(db, (&dir, &stage), cfg.scope, session, packs_dir, now, note);
    let _ = fs::remove_dir_all(&stage);
    res
}

fn build_staged_archive(
    db: &orbis_db::OrbisDb,
    (dir, stage): (&Path, &Path),
    scope: BackupScope,
    session: &PersistedSession,
    packs_dir: &Path,
    now: u64,
    note: &str,
) -> Result<BackupVersionEntry, String> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    let track_count = db.track_count().unwrap_or(0);
    let manifest =
        BackupManifest { format_version: 1, app_version: env!("CARGO_PKG_VERSION").into(), created_unix: now, scope, note: note.to_string(), track_count };
    let manifest_path = stage.join("manifest.json");
    fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    entries.push(("manifest.json".into(), manifest_path));

    if scope.catalog {
        let snap = stage.join("catalog.sqlite");
        db.backup_to(snap.clone()).map_err(|e| format!("catalog snapshot: {e}"))?;
        entries.push(("catalog.sqlite".into(), snap));
    }
    if scope.user_data {
        let user_path = stage.join("user_data.json");
        let snap = snapshot_user_data(session);
        fs::write(&user_path, serde_json::to_vec_pretty(&snap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        entries.push(("user_data.json".into(), user_path));
    }
    if scope.settings {
        let settings_path = stage.join("settings.json");
        let mut copy = session.clone();
        strip_user_data_from_settings(&mut copy);
        fs::write(&settings_path, serde_json::to_vec_pretty(&copy).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        entries.push(("settings.json".into(), settings_path));
    }
    if scope.packs && packs_dir.exists() {
        collect_pack_files(packs_dir, packs_dir, &mut entries);
    }

    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file_name = format!("orbis-{now}-{seq}-{}.orbisbackup", if note.is_empty() { "manual" } else { "snap" });
    let dest = dir.join(&file_name);
    let refs: Vec<(String, &Path)> = entries.iter().map(|(k, p)| (k.clone(), p.as_path())).collect();
    archive::write_archive(&dest, &refs).map_err(|e| format!("write archive: {e}"))?;
    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(BackupVersionEntry {
        id: format!("local:{file_name}"),
        file_name,
        created_unix: now,
        size_bytes,
        scope,
        location: BackupLocation::Local,
        note: note.to_string(),
        local_path: Some(dest),
        remote_id: None,
    })
}

/// Lists local `.orbisbackup` archives (and optional cloud versions when `include_cloud` is true).
pub fn list_backups(cfg: &BackupConfig, include_cloud: bool) -> Vec<BackupVersionEntry> {
    let mut out = helpers::list_local_backups(&resolved_dir(cfg));
    if include_cloud {
        if gdrive::is_connected()
            && let Ok(v) = gdrive::list_backups(cfg)
        {
            out.extend(v);
        }
        if s3::has_secret()
            && !cfg.s3_bucket.trim().is_empty()
            && let Ok(v) = s3::list_backups(cfg)
        {
            out.extend(v);
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_unix));
    out
}

/// Restores the selected `scope` from `entry`, creating an automatic safety snapshot first.
pub fn restore_backup(
    core: &CoreHandle,
    cfg: &BackupConfig,
    entry: &BackupVersionEntry,
    scope: BackupScope,
    current: &PersistedSession,
    packs_dir: &Path,
) -> Result<RestoreOutcome, String> {
    let db = core.writer().ok_or_else(|| "Restore requires a local database".to_string())?;
    let auto_snapshot = Some(create_backup_unpruned(core, cfg, current, packs_dir, "pre-restore").map_err(|e| format!("Safety snapshot failed: {e}"))?);
    let dir = resolved_dir(cfg);
    let stage = dir.join(format!(".restore-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;

    let local_archive = match entry.location {
        BackupLocation::Local => entry.local_path.clone().ok_or_else(|| "Missing local path".to_string())?,
        BackupLocation::GoogleDrive => {
            let p = staged_archive_path(&stage, &entry.file_name)?;
            let id = entry.remote_id.as_deref().ok_or_else(|| "Missing Drive file id".to_string())?;
            gdrive::download(cfg, id, &p)?;
            p
        }
        BackupLocation::S3 => {
            let p = staged_archive_path(&stage, &entry.file_name)?;
            let key = entry.remote_id.as_deref().ok_or_else(|| "Missing S3 key".to_string())?;
            s3::download(cfg, key, &p)?;
            p
        }
    };

    let res = apply_extracted_restore(db, &local_archive, &stage, scope, current, packs_dir, auto_snapshot);
    let _ = fs::remove_dir_all(&stage);
    if let Ok(ref out) = res
        && out.restored_catalog
    {
        let _ = core.post(orbis_types::OrbisCommand::ReindexSearch);
    }
    res
}

fn apply_extracted_restore(
    db: &orbis_db::OrbisDb,
    archive_path: &Path,
    stage: &Path,
    scope: BackupScope,
    current: &PersistedSession,
    packs_dir: &Path,
    auto_snapshot: Option<BackupVersionEntry>,
) -> Result<RestoreOutcome, String> {
    let extract_dir = stage.join("extracted");
    archive::extract_archive(archive_path, &extract_dir).map_err(|e| format!("extract archive: {e}"))?;

    let mut restored_catalog = false;
    if scope.catalog && extract_dir.join("catalog.sqlite").exists() {
        db.restore_from(extract_dir.join("catalog.sqlite")).map_err(|e| format!("restore catalog: {e}"))?;
        restored_catalog = true;
    }

    let mut next_session = current.clone();
    // Restoring `catalog.sqlite` replaces `session_kv` & user tables too; re-write `current` for unselected scopes.
    let mut session_dirty = restored_catalog && (!scope.settings || !scope.user_data);
    if scope.settings && extract_dir.join("settings.json").exists() {
        let bytes = fs::read(extract_dir.join("settings.json")).map_err(|e| e.to_string())?;
        let mut loaded: PersistedSession = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        // Preserve current user collections unless User Data was also selected.
        copy_user_data_into(&mut loaded, &next_session);
        next_session = loaded;
        session_dirty = true;
    }
    if scope.user_data && extract_dir.join("user_data.json").exists() {
        let bytes = fs::read(extract_dir.join("user_data.json")).map_err(|e| e.to_string())?;
        let snap: UserDataSnapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        apply_user_data(&mut next_session, snap);
        session_dirty = true;
    }
    if session_dirty {
        db.store(StoreWrite::Session(Box::new(next_session.clone()))).map_err(|e| format!("save restored session: {e}"))?;
    }

    let mut restored_packs = false;
    let packs_src = extract_dir.join("packs");
    if scope.packs && packs_src.exists() {
        copy_dir_all(&packs_src, packs_dir).map_err(|e| format!("restore packs: {e}"))?;
        restored_packs = true;
    }
    Ok(RestoreOutcome { updated_session: session_dirty.then_some(next_session), restored_catalog, restored_packs, auto_snapshot })
}

pub fn upload_backup(cfg: &BackupConfig, entry: &BackupVersionEntry, target: BackupLocation) -> Result<String, String> {
    let path = entry.local_path.as_deref().ok_or_else(|| "Select a local backup to upload".to_string())?;
    match target {
        BackupLocation::GoogleDrive => gdrive::upload(cfg, path, &entry.file_name),
        BackupLocation::S3 => s3::upload(cfg, path, &entry.file_name),
        BackupLocation::Local => Err("Already stored locally".into()),
    }
}

pub fn delete_backup(cfg: &BackupConfig, entry: &BackupVersionEntry) -> Result<(), String> {
    match entry.location {
        BackupLocation::Local => entry.local_path.as_deref().map_or(Ok(()), |p| fs::remove_file(p).map_err(|e| e.to_string())),
        BackupLocation::GoogleDrive => entry.remote_id.as_deref().map_or(Ok(()), |id| gdrive::delete(cfg, id)),
        BackupLocation::S3 => entry.remote_id.as_deref().map_or(Ok(()), |key| s3::delete(cfg, key)),
    }
}
