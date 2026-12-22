use super::archive;
use orbis_types::{BackupLocation, BackupScope, BackupVersionEntry, PersistedSession, UserDataSnapshot};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn list_local_backups(dir: &Path) -> Vec<BackupVersionEntry> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) != Some("orbisbackup") {
            continue;
        }
        let Ok(meta) = ent.metadata() else { continue };
        let file_name = ent.file_name().to_string_lossy().into_owned();
        let manifest = archive::read_manifest(&p).ok();
        out.push(BackupVersionEntry {
            id: format!("local:{file_name}"),
            file_name,
            created_unix: manifest.as_ref().map_or(0, |m| m.created_unix),
            size_bytes: meta.len(),
            scope: manifest.as_ref().map_or_else(BackupScope::default, |m| m.scope),
            location: BackupLocation::Local,
            note: manifest.map_or_else(String::new, |m| m.note),
            local_path: Some(p),
            remote_id: None,
        });
    }
    out
}

pub(super) fn enforce_retention(dir: &Path, keep: usize) {
    let mut locals: Vec<(u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("orbisbackup") {
                return None;
            }
            let ts = archive::read_manifest(&p).map_or(0, |m| m.created_unix);
            Some((ts, p))
        })
        .collect();
    locals.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, old) in locals.into_iter().skip(keep) {
        let _ = fs::remove_file(old);
    }
}

pub(super) fn snapshot_user_data(s: &PersistedSession) -> UserDataSnapshot {
    UserDataSnapshot {
        liked: s.liked.clone(),
        playlists: s.playlists.clone(),
        listen_later: s.listen_later.clone(),
        ratings: s.ratings.clone(),
        play_counts: s.play_counts.clone(),
        bookmarks: s.bookmarks.clone(),
        reference_recordings: s.reference_recordings.clone(),
        liked_works: s.liked_works.clone(),
        removed_tracks: s.removed_tracks.clone(),
    }
}

pub(super) fn apply_user_data(s: &mut PersistedSession, snap: UserDataSnapshot) {
    s.liked = snap.liked;
    s.playlists = snap.playlists;
    s.listen_later = snap.listen_later;
    s.ratings = snap.ratings;
    s.play_counts = snap.play_counts;
    s.bookmarks = snap.bookmarks;
    s.reference_recordings = snap.reference_recordings;
    s.liked_works = snap.liked_works;
    s.removed_tracks = snap.removed_tracks;
}

fn is_allowed_pack_top(name: &str, is_dir: bool) -> bool {
    if is_dir {
        matches!(name, "themes" | "layouts" | "mods" | "fonts" | "data" | "locales" | "visualizer-presets")
    } else {
        matches!(name, "settings.json" | "keys.json" | "shared.json" | "installed.json")
    }
}

pub(super) fn collect_pack_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let is_root = dir == root;
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let Ok(ty) = entry.file_type() else { continue };
        if ty.is_symlink() {
            continue;
        }
        if is_root && !is_allowed_pack_top(&name_str, ty.is_dir()) {
            continue;
        }
        let path = entry.path();
        if ty.is_dir() {
            collect_pack_files(root, &path, out);
        } else if ty.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push((format!("packs/{}", rel.to_string_lossy().replace('\\', "/")), path));
        }
    }
}

pub(super) fn strip_user_data_from_settings(s: &mut PersistedSession) {
    apply_user_data(s, UserDataSnapshot::default());
}

pub(super) fn copy_user_data_into(dst: &mut PersistedSession, src: &PersistedSession) {
    apply_user_data(dst, snapshot_user_data(src));
}

pub(super) fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    copy_dir_filtered(src, dst, true)
}

fn copy_dir_filtered(src: &Path, dst: &Path, is_root: bool) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || (is_root && !is_allowed_pack_top(&name_str, ty.is_dir())) {
            continue;
        }
        let target = dst.join(&name);
        if ty.is_dir() {
            copy_dir_filtered(&entry.path(), &target, false)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

pub(super) fn staged_archive_path(stage: &Path, file_name: &str) -> Result<PathBuf, String> {
    Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|n| super::gdrive::safe_backup_name(n))
        .map(|n| stage.join(n))
        .ok_or_else(|| "Invalid backup file name".to_string())
}

/// Largest archive a remote restore downloads: a bigger body is a wrong or hostile object, not a backup.
pub(super) const MAX_DOWNLOAD_BYTES: u64 = archive::MAX_TOTAL_BYTES;
