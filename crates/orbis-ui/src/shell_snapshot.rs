//! Host snapshot handed to mods, rebuilt only when its cheap revision key changes.

use crate::state::OrbisApp;
use orbis_shell::{OrbisHostSnapshot, SNAPSHOT_ROWS};
use orbis_types::library_query::PAGE_ROWS;
use orbis_types::{Playlist, RepeatMode, Track};
use serde_json::{Value, json};

// shortcut: mods see the first page of the Tracks table's current listing (its filter and sort), not the library; page via
// tracks(filter) when mods need more.

fn fnv(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// A track as mods see it.
pub(crate) fn track_json(t: &Track) -> Value {
    json!({
        "id": t.id, "title": t.title, "artist": t.artist, "album": t.album, "albumKey": t.cluster_key(),
        "genre": t.genre, "duration": t.duration, "format": t.format,
        "sampleRate": t.sample_rate, "bitDepth": t.bit_depth,
    })
}

/// `library({ playlist: id })` reads its tracks.
fn playlist_json(pl: &Playlist) -> Value {
    json!({ "id": pl.key, "name": pl.name, "trackCount": pl.songs.len() })
}

impl OrbisApp {
    fn track_json(&self, t: &Track) -> Value {
        let mut v = track_json(t);
        v["liked"] = json!(self.is_liked(&t.id));
        v
    }

    /// The rows of the Tracks table's first page that have landed, at most [`SNAPSHOT_ROWS`].
    fn first_page(&self) -> impl Iterator<Item = &Track> {
        (0..PAGE_ROWS).map_while(|n| self.pages.tracks.row(n)).take(SNAPSHOT_ROWS)
    }

    /// Cheap key over everything the snapshot exposes; a change forces a rebuild and mod re-render.
    fn snapshot_revision(&self) -> u64 {
        let s = &self.session;
        let cur = self.current_track().map_or("", |t| t.id.as_str());
        let mut h = fnv(0xcbf2_9ce4_8422_2325, cur.as_bytes());
        let nums = [
            s.elapsed as u64,
            u64::from(self.is_playing()),
            u64::from(s.volume),
            u64::from(s.muted),
            self.queue.len,
            self.queue.slot,
            self.queue.rev,
            u64::from(s.shuffle),
            s.repeat as u64,
            self.pages.tracks.total().unwrap_or(0),
            self.liked_rev,
            self.shell.shared_rev,
            u64::from(s.dsp.crossfeed_enabled),
            s.dsp.preamp_db.to_bits(),
            u64::from(self.shell.viewport.0.to_bits()),
            u64::from(self.shell.viewport.1.to_bits()),
            u64::from(self.shell.zoom.to_bits()),
            s.color_mode.is_light().into(),
        ];
        for n in nums.into_iter().chain(s.dsp.bands.iter().flat_map(|b| [b.gain_db.to_bits(), u64::from(b.enabled)])) {
            h = fnv(h, &n.to_le_bytes());
        }
        let theme = &self.shell.workspace.theme;
        // Of a theme's colours these four, and of a playlist its name and length: an edit shows up in one of them.
        let texts = [
            &s.dsp.preset_name,
            &theme.id,
            &theme.colors.canvas,
            &theme.colors.ink,
            &theme.colors.accent,
            &theme.colors.surface,
            &self.shell.workspace.layout.id,
        ];
        h = texts.into_iter().fold(fnv(h, s.locale.code().as_bytes()), |h, t| fnv(h, t.as_bytes()));
        s.playlists.iter().fold(h, |h, pl| fnv(fnv(fnv(h, pl.key.as_bytes()), pl.name.as_bytes()), &pl.songs.len().to_le_bytes()))
    }

    /// Reuses the last snapshot while nothing visible to mods changed (frames run up to 120Hz).
    /// The library list (up to `SNAPSHOT_ROWS` JSON objects) is carried over too unless the catalog or likes changed:
    /// the clock alone changes the revision every second while playing.
    pub(crate) fn cached_snapshot(&mut self) -> OrbisHostSnapshot {
        let rev = self.snapshot_revision();
        let lib_key = (self.pages.tracks.total().unwrap_or(0), self.first_page().count(), self.liked_rev);
        match self.shell.snap_cache.take() {
            Some(snap) if snap.revision == rev => snap,
            Some(snap) if self.shell.snap_tracks_key == lib_key => self.shell_snapshot_with(snap.tracks),
            _ => {
                self.shell.snap_tracks_key = lib_key;
                self.shell_snapshot()
            }
        }
    }

    pub(crate) fn shell_snapshot(&self) -> OrbisHostSnapshot {
        let tracks = self.first_page().map(|t| self.track_json(t)).collect();
        self.shell_snapshot_with(tracks)
    }

    fn shell_snapshot_with(&self, tracks: Vec<Value>) -> OrbisHostSnapshot {
        let s = &self.session;
        let cur = self.current_track();
        // Mods see a window: the current track, then the next ones the core shares (not the whole queue).
        let items: Vec<Value> = cur.into_iter().chain(self.queue.upcoming.iter().filter_map(|id| self.track_by_id(id))).map(|t| self.track_json(t)).collect();
        let repeat = match s.repeat {
            RepeatMode::Off => "off",
            RepeatMode::Queue => "queue",
            RepeatMode::One => "one",
        };
        let (theme, layout, zoom) = (&self.shell.workspace.theme, &self.shell.workspace.layout, self.shell.zoom.max(0.1));
        let bands: Vec<Value> = s.dsp.bands.iter().map(|b| json!({ "freq": b.freq_hz, "gain": b.gain_db, "q": b.q, "enabled": b.enabled })).collect();
        OrbisHostSnapshot {
            playback: json!({
                "playing": self.is_playing(), "elapsed": s.elapsed,
                "duration": cur.map_or(0.0, |t| t.duration),
                "volume": s.volume, "muted": s.muted,
            }),
            current_track: cur.map(|t| self.track_json(t)),
            queue: json!({
                "index": 0, "items": items, "position": self.queue.slot, "length": self.queue.len,
                "repeat": repeat, "shuffle": s.shuffle,
            }),
            tracks,
            dsp: json!({
                "profileId": (!s.dsp.preset_name.is_empty()).then(|| s.dsp.preset_name.clone()),
                "crossfeed": s.dsp.crossfeed_enabled,
                "headroomDb": s.dsp.preamp_db,
                "preamp": s.dsp.preamp_db,
                "bands": bands,
            }),
            playlists: self.session.playlists.iter().take(SNAPSHOT_ROWS).map(playlist_json).collect(),
            theme: json!({
                "id": theme.id, "name": theme.name, "mode": if self.session.color_mode.is_light() { "light" } else { "dark" },
                "takeover": theme.takeover, "colors": theme.colors,
            }),
            settings: json!({
                "zoom": zoom, "appearance": self.shell.settings.appearance, "theme": self.shell.settings.theme, "locale": s.locale.code(),
            }),
            layout: json!({ "id": layout.id, "name": layout.name, "titlebar": layout.titlebar }),
            window: json!({ "width": self.shell.viewport.0 / zoom, "height": self.shell.viewport.1 / zoom, "focused": true, "fullscreen": false }),
            revision: self.snapshot_revision(),
            ..OrbisHostSnapshot::default()
        }
    }
}
