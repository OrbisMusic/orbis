use crate::artists::state::artist_key;
use crate::i18n::{t, tf};
use crate::library_logic::norm_key;
use crate::library_view::{album_tracks_query, artist_tracks_query, read_query_tracks};
use crate::state::{ModalKind, OrbisApp};
use crate::toast::ToastKind;
use futures_util::StreamExt;
use gpui::Context;
use orbis_db::OrbisStore;
use orbis_library::read_local_lyrics;
use orbis_mcp::metadata_gen::{AlbumIdentity, ArtistContext, generate_album_bundle, generate_album_tracks, generate_artist_metadata, generate_track_metadata};
use orbis_mcp::metadata_online::{ReleaseCandidate, release_candidates};
use orbis_types::{
    AlbumMetadata, ArtistMetadata, Credit, ListenLaterKind, OrbisCommand, OrbisResponse, ParsedLyrics, TagPatch, Track, TrackMetadata, parse_lrc,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub track_meta: HashMap<String, TrackMetadata>,
    pub artist_meta: HashMap<String, ArtistMetadata>,
    pub busy_artists: HashSet<String>,
    pub local_lyrics: HashMap<String, Option<(String, String)>>,
    pub parsed_lyrics: HashMap<String, (String, Arc<ParsedLyrics>)>,
    pub probing_lyrics: HashSet<String>,
    pub busy_albums: HashSet<String>,
    pub busy_tracks: HashSet<String>,
    /// BPM/key measured by the analyzer (as of launch); wins over the AI guess.
    pub measured: HashMap<String, (Option<f32>, Option<String>)>,
    /// "Wrong match?" candidates: (cluster key, `None` while loading).
    pub release_picker: Option<(String, Option<Vec<ReleaseCandidate>>)>,
}

/// Measured BPM wins over the AI guess; the measured key (less stable than BPM) only fills a missing one.
fn apply_measured(measured: &HashMap<String, (Option<f32>, Option<String>)>, id: &str, m: &mut TrackMetadata) {
    if let Some((bpm, key)) = measured.get(id) {
        if bpm.is_some() {
            m.bpm = *bpm;
            m.field_sources.insert("bpm".into(), "measured".into());
        }
        if m.musical_key.as_deref().is_none_or(|k| k.trim().is_empty()) && key.is_some() {
            m.musical_key = key.clone();
            m.field_sources.insert("musical_key".into(), "measured".into());
        }
    }
}

impl MetadataUiState {
    /// Stores freshly generated metadata for display, with the same measured overlay as at launch.
    pub fn insert_track_meta(&mut self, mut m: TrackMetadata) {
        let id = m.track_id.clone();
        apply_measured(&self.measured, &id, &mut m);
        self.track_meta.insert(id, m);
    }

    pub fn load_from_store(store: &OrbisStore) -> Self {
        let measured = store.load_measured_tempo_key();
        let mut track_meta = store.load_all_track_metadata();
        for (id, m) in &mut track_meta {
            apply_measured(&measured, id, m);
        }
        let mut parsed_lyrics = HashMap::new();
        for (id, tm) in &track_meta {
            if let Some(ref raw) = tm.lyrics_lrc
                && !raw.trim().is_empty()
            {
                let src = tm.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
                parsed_lyrics.insert(id.clone(), (src, Arc::new(parse_lrc(raw))));
            }
        }
        Self {
            album_meta: store.load_all_album_metadata(),
            artist_meta: store.load_all_artist_metadata(),
            track_meta,
            parsed_lyrics,
            measured,
            ..Default::default()
        }
    }

    pub fn refresh_parsed_lyrics(&mut self, track_id: &str) {
        let found = self
            .track_meta
            .get(track_id)
            .and_then(|m| {
                m.lyrics_lrc.as_deref().filter(|s| !s.trim().is_empty()).map(|r| (r.to_string(), m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into())))
            })
            .or_else(|| self.local_lyrics.get(track_id).and_then(Clone::clone));
        match found {
            Some((raw, src)) => {
                self.parsed_lyrics.insert(track_id.to_string(), (src, Arc::new(parse_lrc(&raw))));
            }
            None => {
                self.parsed_lyrics.remove(track_id);
            }
        }
    }
}

/// An album or artist whose key changed because of an in-app rename, with its new display names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct KeyMove {
    pub old: String,
    pub new: String,
    pub title: String,
    pub subtitle: String,
}

/// Keys moved by one overlay pass (a placeholder album can split into several real albums).
#[derive(Debug, Default)]
pub(crate) struct Renames {
    pub albums: HashSet<KeyMove>,
    pub artists: HashSet<KeyMove>,
}

/// In-app overlay of verified online data: canonical titles and downloaded covers replace what the
/// files say, without touching the files (re-applied on every launch, since a rescan restores file tags).
/// Covers only fill tracks that have none of their own. Verified names also rename the album (placeholder
/// tags like "Local Library") and the artist (uploader names like "BONDshineOficial" -> "Bond"); every
/// key that changes is recorded in `renames`. Returns whether anything changed.
pub(crate) fn apply_online_overlay(
    tracks: &mut [Track],
    albums: &HashMap<String, AlbumMetadata>,
    track_meta: &HashMap<String, TrackMetadata>,
    artists: &HashMap<String, ArtistMetadata>,
    renames: &mut Renames,
) -> bool {
    let clean = |s: Option<&str>| s.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let mut changed = false;
    let mut release_pos: HashMap<String, (Option<u16>, u16)> = HashMap::new();
    for tr in tracks.iter_mut() {
        let old_ck = tr.cluster_key();
        let tm = track_meta.get(&tr.id);
        let album = albums.get(&old_ck);
        let online_tr = album.and_then(|a| a.online_tracks.iter().find(|o| o.track_id == tr.id));
        let listed = album.and_then(|a| a.tracklist.iter().find(|e| e.track_id == tr.id));
        // The file's own number first (the user's edition), then this album's tracklist: a track's
        // metadata may number it on another release (a compilation).
        let numbered = tr
            .file_position()
            .map(|(disc, n)| (disc.or(tm.and_then(|m| m.disc_number)), Some(n)))
            .or_else(|| online_tr.or(listed).map(|o| (o.disc_number, o.track_number)).filter(|(_, n)| n.is_some()))
            .or_else(|| {
                tm.filter(|m| m.track_number.is_some() && m.canonical_album.as_deref().is_none_or(|a| norm_key(a) == norm_key(&tr.album)))
                    .map(|m| (m.disc_number, m.track_number))
            });
        if let Some((disc, Some(n))) = numbered {
            release_pos.insert(tr.id.clone(), (disc, n));
        }
        // The user's own tags win: a tagged file only takes catalog names when its title is a placeholder
        // (file name, "Track 01") or differs by case alone. Untagged rips (no real album) take everything.
        let tagged = tr.has_album();
        let title = clean(tm.and_then(|m| m.canonical_title.as_deref()).or(online_tr.map(|o| o.title.as_str())))
            .filter(|t| !tagged || title_is_placeholder(tr) || norm_key(t) == norm_key(&tr.title));
        if let Some(t) = title
            && tr.title != t
        {
            tr.title = t;
            changed = true;
        }
        if tr.cover_path.is_none() {
            let cover = tm
                .and_then(|m| m.cover_path.as_deref())
                .into_iter()
                .chain(album.and_then(|a| a.cover_path.as_deref()))
                .map(std::path::PathBuf::from)
                .find(|p| p.is_file());
            if let Some(c) = cover {
                tr.cover_path = Some(c);
                changed = true;
            }
        }
        // Only placeholder albums ("Local Library") are renamed: catalog searches ignore the album tag
        // and often return a compilation, which would split a correctly tagged album apart.
        // The track's own verified release wins; the album's only covers tracks on its tracklist.
        let album_name =
            clean(tm.and_then(|m| m.canonical_album.as_deref())).or_else(|| clean(online_tr.and(album).and_then(|a| a.canonical_title.as_deref())));
        if !tr.has_album()
            && let Some(a) = album_name
            && tr.album != a
        {
            tr.album = a;
            changed = true;
        }
        let old_artist = tr.artist.clone();
        let artist_placeholder = !tagged || tr.artist.trim().is_empty() || tr.artist.eq_ignore_ascii_case("Unknown Artist");
        if artist_placeholder
            && let Some(c) = clean(artists.get(&artist_key(&tr.artist)).and_then(|m| m.canonical_name.as_deref()))
            && tr.artist != c
        {
            tr.artist = c;
            changed = true;
            let (old, new) = (artist_key(&old_artist), artist_key(&tr.artist));
            if old != new {
                renames.artists.insert(KeyMove { old, new, title: tr.artist.clone(), subtitle: String::new() });
            }
        }
        let new_ck = tr.cluster_key();
        if new_ck != old_ck {
            renames.albums.insert(KeyMove { old: old_ck, new: new_ck, title: tr.album.clone(), subtitle: tr.artist.clone() });
        }
    }
    order_albums_by_release(tracks, &release_pos) || changed
}

/// Puts each album's tracks in release order (disc, then track number). Tracks only swap among their own
/// album's slots, so the library order around them stays; unnumbered tracks keep their order after the numbered.
/// With no known disc, a track's folder stands in for it, so "CD1/01" and "CD2/01" don't interleave.
fn order_albums_by_release(tracks: &mut [Track], release_pos: &HashMap<String, (Option<u16>, u16)>) -> bool {
    if release_pos.is_empty() {
        return false;
    }
    let mut slots_by_album: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in tracks.iter().enumerate().filter(|(_, t)| t.has_album()) {
        slots_by_album.entry(t.cluster_key()).or_default().push(i);
    }
    let mut moved = false;
    for slots in slots_by_album.values().filter(|s| s.len() > 1) {
        let folder = |j: usize| tracks[slots[j]].audio_path.parent().map(std::path::Path::to_path_buf);
        let mut folders: Vec<_> = (0..slots.len()).map(folder).collect();
        folders.sort();
        folders.dedup();
        let folder_disc = |j: usize| folders.binary_search(&folder(j)).map_or(0, |i| u16::try_from(i + 1).unwrap_or(u16::MAX));
        let mut order: Vec<usize> = (0..slots.len()).collect();
        order.sort_by_key(|&j| match release_pos.get(&tracks[slots[j]].id) {
            Some(&(disc, n)) => (disc.unwrap_or_else(|| folder_disc(j)), n),
            None => (u16::MAX, u16::MAX),
        });
        // cur[j]: which original album position sits in slots[j] right now.
        let mut cur: Vec<usize> = (0..slots.len()).collect();
        for (j, want) in order.into_iter().enumerate() {
            let Some(from) = cur.iter().position(|&x| x == want) else { continue };
            if from != j {
                tracks.swap(slots[j], slots[from]);
                cur.swap(j, from);
                moved = true;
            }
        }
    }
    moved
}

/// True when the title is not a real tag: empty, only digits, "Track 01", or the file name itself.
fn title_is_placeholder(tr: &Track) -> bool {
    let t = norm_key(&tr.title);
    let stem = tr.audio_path.file_stem().map(|s| norm_key(&s.to_string_lossy()));
    t.is_empty()
        || t.chars().all(|c| c.is_ascii_digit())
        || t.strip_prefix("track").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        || stem.is_some_and(|s| s == t)
}

/// Everything keyed by a renamed album or artist follows it: dossiers, ratings, Listen Later and
/// bookmarks. What the new key already has always wins. Returns the album dossiers to save and whether
/// the session changed.
pub(crate) fn carry_renamed_keys(
    r: &Renames,
    album_meta: &mut HashMap<String, AlbumMetadata>,
    session: &mut orbis_types::PersistedSession,
) -> (Vec<AlbumMetadata>, bool) {
    let mut to_save = Vec::new();
    let mut dirty = false;
    let mut moves: Vec<(&KeyMove, ListenLaterKind, &str, fn(&str) -> String)> = Vec::new();
    moves.extend(r.albums.iter().map(|m| (m, ListenLaterKind::Album, "albums", crate::rating::album_key as fn(&str) -> String)));
    moves.extend(r.artists.iter().map(|m| (m, ListenLaterKind::Artist, "artists", crate::rating::artist_key as fn(&str) -> String)));
    for (m, kind, route, rating_key) in moves {
        if kind == ListenLaterKind::Album
            && !album_meta.contains_key(&m.new)
            && let Some(mut meta) = album_meta.get(&m.old).cloned()
        {
            meta.cluster_key = m.new.clone();
            to_save.push(meta.clone());
            album_meta.insert(m.new.clone(), meta);
        }
        // Copied, not moved: a placeholder album that splits gives each real album the same stars.
        let (ro, rn) = (rating_key(&m.old), rating_key(&m.new));
        if !session.ratings.contains_key(&rn)
            && let Some(v) = session.ratings.get(&ro).copied()
        {
            session.ratings.insert(rn, v);
            dirty = true;
        }
        let has_new = session.listen_later.iter().any(|i| i.kind == kind && i.key == m.new);
        let before = session.listen_later.len();
        session.listen_later.retain(|i| !(has_new && i.kind == kind && i.key == m.old));
        dirty |= session.listen_later.len() != before;
        for item in session.listen_later.iter_mut().filter(|i| i.kind == kind && i.key == m.old) {
            item.key = m.new.clone();
            item.title = m.title.clone();
            if kind == ListenLaterKind::Album {
                item.subtitle = m.subtitle.clone();
            }
            dirty = true;
        }
        let (old_route, new_route) = (format!("{route}/{}", m.old), format!("{route}/{}", m.new));
        for b in session.bookmarks.iter_mut().filter(|b| b.route == old_route) {
            b.route = new_route.clone();
            b.title = m.title.clone();
            dirty = true;
        }
    }
    (to_save, dirty)
}

impl OrbisApp {
    /// Re-applies the overlay after new metadata arrives and refreshes every view that caches tracks.
    fn refresh_online_overlay(&mut self) {
        let mut renames = Renames::default();
        let meta = &self.engine_ui.meta;
        if apply_online_overlay(std::sync::Arc::make_mut(&mut self.tracks).as_mut_slice(), &meta.album_meta, &meta.track_meta, &meta.artist_meta, &mut renames)
        {
            self.track_index = self.tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
            self.carry_renamed(&renames);
            self.tracks_rev = self.tracks_rev.wrapping_add(1);
        }
    }

    /// Persists what [`carry_renamed_keys`] moved and keeps an open album/artist page on its new key.
    pub(crate) fn carry_renamed(&mut self, r: &Renames) {
        let (to_save, dirty) = carry_renamed_keys(r, &mut self.engine_ui.meta.album_meta, &mut self.session);
        if dirty {
            self.stats_rev = self.stats_rev.wrapping_add(1);
        }
        for m in &to_save {
            self.store_write(orbis_types::StoreWrite::AlbumMetadata(m.clone()), |_, _| {});
        }
        if let Some(m) = r.albums.iter().find(|m| self.selected_album.as_deref() == Some(m.old.as_str())) {
            self.selected_album = Some(m.new.clone());
        }
        if let Some(m) = r.artists.iter().find(|m| self.artists_view.selected_artist.as_deref() == Some(m.old.as_str())) {
            self.artists_view.selected_artist = Some(m.new.clone());
        }
        for m in &r.albums {
            self.nav_history.rename_detail(&crate::state::ActiveNav::Albums, &m.old, &m.new);
        }
        for m in &r.artists {
            self.nav_history.rename_detail(&crate::state::ActiveNav::Artists, &m.old, &m.new);
        }
        if dirty {
            self.persist();
        }
    }
}

/// Tracks of one album the generators read (box sets are far smaller).
const MAX_ALBUM_TRACKS: u64 = 2_048;

/// Tracks of one artist the profile prompt is built from (an artist has far fewer).
const MAX_ARTIST_TRACKS: u64 = 5_000;

/// Library facts handed to the artist dossier generator (owned, so they can cross into the background task).
pub struct ArtistGenRequest {
    pub key: String,
    pub name: String,
    pub genres: Vec<String>,
    pub albums: Vec<String>,
    pub track_titles: Vec<String>,
}

impl OrbisApp {
    /// Reads the albums and titles of artist `key` from the catalog, then generates the artist's AI profile; nothing
    /// happens once the artist left the library.
    pub fn request_artist_metadata_ai(&mut self, key: String, name: String, genres: Vec<String>, cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let Some(tracks) = read_query_tracks(&queries, artist_tracks_query(&key), MAX_ARTIST_TRACKS).await.filter(|t| !t.is_empty()) else { return };
            let mut albums: Vec<String> = tracks.iter().map(|t| t.album.clone()).collect();
            albums.sort();
            albums.dedup();
            let req = ArtistGenRequest { key, name, genres, albums, track_titles: tracks.into_iter().map(|t| t.title).collect() };
            let _ = this.update(cx, |app, cx| {
                app.generate_artist_metadata_ai(req, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_artist_metadata_ai(&mut self, req: ArtistGenRequest, cx: &mut Context<'_, Self>) {
        if !self.engine_ui.meta.busy_artists.insert(req.key.clone()) {
            return;
        }
        let toast_id = self.toast_loading(tf(self.session.locale, "toast.meta_artist_building", &[("name", &req.name)]));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let (tx, rx) = async_channel::bounded::<Result<ArtistMetadata, String>>(1);
        let key = req.key.clone();
        self.remote_bridge.spawn_bg(async move {
            let ctx = ArtistContext { artist_key: &req.key, name: &req.name, genres: &req.genres, albums: &req.albums, track_titles: &req.track_titles };
            let _ = tx.send(generate_artist_metadata(&cfg, &clis, &ctx, &OrbisStore::app_support_dir()).await.map_err(|e| e.to_string())).await;
        });
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            // The profile shows at once; the "ready" toast waits for the writes.
            let pending = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_artists.remove(&key);
                let pending = match outcome {
                    Ok(Ok(meta)) => {
                        let by = meta.generated_by.clone();
                        let mut writes = vec![app.writes.write(orbis_types::StoreWrite::ArtistMetadata(meta.clone()))];
                        // Verified new name: the profile also lives under the merged artist's key, and the
                        // raw-key copy stays as the alias that renames the tracks on every launch.
                        let renamed = meta.canonical_name.as_deref().map(|c| (c.trim().to_string(), artist_key(c))).filter(|(_, k)| *k != key);
                        if let Some((_, new_key)) = &renamed {
                            let copy = ArtistMetadata { artist_key: new_key.clone(), ..meta.clone() };
                            writes.push(app.writes.write(orbis_types::StoreWrite::ArtistMetadata(copy.clone())));
                            app.engine_ui.meta.artist_meta.insert(new_key.clone(), copy);
                        }
                        app.engine_ui.meta.artist_meta.insert(key.clone(), meta);
                        app.refresh_online_overlay();
                        if let Some((name, _)) = renamed {
                            app.toast_success(tf(app.session.locale, "toast.meta_artist_renamed", &[("name", &name)]));
                        }
                        Some((writes, by))
                    }
                    Ok(Err(err)) => {
                        app.resolve_toast(toast_id, ToastKind::Error, err);
                        None
                    }
                    Err(_) => {
                        app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_worker_stopped"));
                        None
                    }
                };
                cx.notify();
                pending
            });
            let Ok(Some((writes, by))) = pending else { return };
            let mut saved = true;
            for w in writes {
                saved &= w.await.is_ok();
            }
            let _ = this.update(cx, |app, cx| {
                if saved {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_artist_ready", &[("by", &by)]));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_artist_save_failed"));
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// The value that occurs most often (ties: the larger), e.g. an album's year across its tracks.
fn most_common(values: impl Iterator<Item = u16>) -> Option<u16> {
    let mut counts: HashMap<u16, usize> = HashMap::new();
    for v in values {
        *counts.entry(v).or_default() += 1;
    }
    counts.into_iter().max_by_key(|&(v, c)| (c, v)).map(|(v, _)| v)
}

/// A re-run keeps what the user decided: the pinned release and every field the user set by hand.
pub(crate) fn carry_user_state(new: &mut AlbumMetadata, old: Option<&AlbumMetadata>) {
    let Some(old) = old else { return };
    if new.pinned_release.is_none() {
        new.pinned_release.clone_from(&old.pinned_release);
    }
    let user_fields: Vec<String> = old.field_sources.iter().filter(|(_, s)| *s == "user").map(|(f, _)| f.clone()).collect();
    if user_fields.is_empty() {
        return;
    }
    // Field-by-field copy through JSON keeps this in step with the struct without listing every field twice.
    let (Ok(serde_json::Value::Object(o)), Ok(serde_json::Value::Object(mut n))) = (serde_json::to_value(old), serde_json::to_value(&*new)) else { return };
    for f in &user_fields {
        if let Some(v) = o.get(f) {
            n.insert(f.clone(), v.clone());
        }
    }
    if let Ok(mut merged) = serde_json::from_value::<AlbumMetadata>(serde_json::Value::Object(n)) {
        for f in user_fields {
            merged.field_sources.insert(f, "user".into());
        }
        *new = merged;
    }
}

/// False when the new run found no catalog match but the stored record had one (offline, catalog down):
/// replacing it would swap verified facts for guesses.
pub(crate) fn should_replace(new: &AlbumMetadata, old: Option<&AlbumMetadata>) -> bool {
    // Records saved before provenance carry only `online_source`; they are catalog matches too.
    !(new.match_confidence.is_none() && old.is_some_and(|o| o.match_confidence.is_some() || o.online_source.is_some()))
}

/// The record to store after a run: the new one, or the old verified one with refreshed prose.
pub(crate) fn merge_album_rerun(mut new: AlbumMetadata, old: Option<&AlbumMetadata>) -> AlbumMetadata {
    if let Some(o) = old.filter(|_| !should_replace(&new, old)) {
        let mut kept = o.clone();
        kept.review_summary = new.review_summary;
        kept.production_notes = new.production_notes;
        kept.highlights = new.highlights;
        kept.similar_artists = new.similar_artists;
        kept.cultural_context = new.cultural_context;
        kept.moods = new.moods;
        kept.styles = new.styles;
        kept.generated_by = new.generated_by;
        kept.updated_at_unix = new.updated_at_unix;
        return kept;
    }
    carry_user_state(&mut new, old);
    new
}

/// Track counterpart of [`merge_album_rerun`]: a run that matched no catalog keeps the old record's catalog
/// facts (official title, album, ISRC, numbers, cover) and takes only the fresh AI fields.
pub(crate) fn merge_track_rerun(mut new: TrackMetadata, old: Option<&TrackMetadata>) -> TrackMetadata {
    let Some(o) = old.filter(|o| new.online_source.is_none() && new.match_confidence.is_none() && (o.online_source.is_some() || o.match_confidence.is_some()))
    else {
        return new;
    };
    new.canonical_title.clone_from(&o.canonical_title);
    new.canonical_album.clone_from(&o.canonical_album);
    new.isrc.clone_from(&o.isrc);
    new.track_number = o.track_number.or(new.track_number);
    new.disc_number = o.disc_number.or(new.disc_number);
    new.release_year = o.release_year.or(new.release_year);
    new.cover_path = o.cover_path.clone().or(new.cover_path);
    new.online_source.clone_from(&o.online_source);
    new.match_confidence = o.match_confidence;
    for (f, src) in o.field_sources.iter().filter(|(_, s)| orbis_types::is_verified_source(s)) {
        new.field_sources.insert(f.clone(), src.clone());
    }
    new
}

enum AlbumGenEvent {
    Album(Result<AlbumMetadata, String>),
    Track(TrackMetadata),
    Credits(Vec<Credit>),
    BatchFailed(String),
}

/// A rerun that found no lyrics keeps the ones the track had: album prompts never ask the AI for lyrics,
/// so AI lyrics from a single-track run would otherwise be wiped. Same for lyricists, which album runs often miss.
fn keep_known_lyrics(new: &mut TrackMetadata, old: Option<&TrackMetadata>) {
    let Some(old) = old else { return };
    if !new.has_lyrics() && old.has_lyrics() {
        new.lyrics_lrc.clone_from(&old.lyrics_lrc);
        new.lyrics_source.clone_from(&old.lyrics_source);
    }
    if new.lyricists.is_empty() {
        new.lyricists.clone_from(&old.lyricists);
    }
}

impl OrbisApp {
    pub fn open_track_metadata(&mut self, track_id: &str, cx: &mut Context<'_, Self>) {
        self.probe_local_lyrics_async(track_id.to_string(), cx);
        self.modal = Some(ModalKind::TrackMetadata(track_id.to_string()));
    }

    /// Probes `.lrc` / embedded tag lyrics off the GPUI UI thread so slow external/NAS drives never stall frames.
    pub fn probe_local_lyrics_async(&mut self, track_id: String, cx: &mut Context<'_, Self>) {
        if self.engine_ui.meta.local_lyrics.contains_key(&track_id) || !self.engine_ui.meta.probing_lyrics.insert(track_id.clone()) {
            return;
        }
        let Some(path) = self.track_by_id(&track_id).map(|t| t.audio_path.clone()) else {
            self.engine_ui.meta.probing_lyrics.remove(&track_id);
            self.engine_ui.meta.local_lyrics.insert(track_id, None);
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { read_local_lyrics(&path) }).await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.probing_lyrics.remove(&track_id);
                app.engine_ui.meta.local_lyrics.insert(track_id.clone(), found);
                app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn track_parsed_lyrics(&self, track_id: &str) -> Option<(&str, &ParsedLyrics)> {
        self.engine_ui.meta.parsed_lyrics.get(track_id).map(|(src, p)| (src.as_str(), p.as_ref()))
    }
    pub fn track_has_lyrics(&self, track_id: &str) -> bool {
        self.engine_ui.meta.parsed_lyrics.contains_key(track_id)
    }
    pub fn current_track_has_lyrics(&self) -> bool {
        self.current_track().is_some_and(|t| self.track_has_lyrics(&t.id))
    }

    pub fn toggle_karaoke(&mut self, cx: &mut Context<'_, Self>) {
        if self.karaoke_open {
            self.karaoke_open = false;
            return;
        }
        if let Some(id) = self.current_track().map(|t| t.id.clone()) {
            self.probe_local_lyrics_async(id, cx);
        }
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.karaoke_open = true;
        self.visualizer.open = false;
    }

    /// Album dossier plus metadata for the album's tracks that have none yet.
    pub fn generate_album_metadata_ai(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        self.run_album_generation(cluster_key, false, cx);
    }

    /// Album dossier plus fresh metadata for every track of the album, replacing what they had.
    pub fn generate_album_tracks_ai(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        self.run_album_generation(cluster_key, true, cx);
    }

    fn run_album_generation(&mut self, cluster_key: String, every_track: bool, cx: &mut Context<'_, Self>) {
        if !self.engine_ui.meta.busy_albums.insert(cluster_key.clone()) {
            return;
        }
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let tracks = read_query_tracks(&queries, album_tracks_query(&cluster_key), MAX_ALBUM_TRACKS).await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                if tracks.is_empty() {
                    app.engine_ui.meta.busy_albums.remove(&cluster_key);
                } else {
                    app.start_album_generation(cluster_key, every_track, tracks, cx);
                }
            });
        })
        .detach();
    }

    fn start_album_generation(&mut self, cluster_key: String, every_track: bool, album_tracks: Vec<Track>, cx: &mut Context<'_, Self>) {
        // Tracks per LLM call (more overflows the output budget) and tracks-only calls in flight at once.
        const BATCH: usize = 8;
        const PARALLEL: usize = 3;
        // Tracks already being generated on their own are left to that run.
        let tracks_needing_meta: Vec<Track> = album_tracks
            .iter()
            .filter(|t| (every_track || !self.engine_ui.meta.track_meta.contains_key(&t.id)) && !self.engine_ui.meta.busy_tracks.contains(&t.id))
            // The dossier buttons stay one LLM call; only "AI All Tracks" runs every batch.
            .take(if every_track { usize::MAX } else { BATCH })
            .cloned()
            .collect();
        let busy_ids: Vec<String> = tracks_needing_meta.iter().map(|t| t.id.clone()).collect();
        self.engine_ui.meta.busy_tracks.extend(busy_ids.iter().cloned());
        let toast_id = self.toast_loading(tf(
            self.session.locale,
            "toast.meta_album_generating",
            &[("album", &album_tracks[0].album), ("n", &tracks_needing_meta.len().to_string())],
        ));

        let (cfg, clis, ck_bg) = (self.session.ai.clone(), self.ai_ui.clis.clone(), cluster_key.clone());
        let pinned = self.engine_ui.meta.album_meta.get(&cluster_key).and_then(|m| m.pinned_release.clone());
        let year = most_common(album_tracks.iter().filter_map(|t| self.album_dates.get(&t.id).and_then(|d| d.1)));
        let (tx, rx) = async_channel::unbounded::<AlbumGenEvent>();
        self.remote_bridge.spawn_bg(async move {
            let ids: Vec<String> = album_tracks.iter().map(|t| t.id.clone()).collect();
            let facts = OrbisStore::open_default().map(|st| st.load_tag_facts(&ids)).unwrap_or_default();
            let ident = AlbumIdentity { facts, pinned, acoustid_key: orbis_mcp::keychain::acoustid_key(), year };
            fn lyrics_of(batch: &[Track]) -> HashMap<String, (String, String)> {
                batch.iter().filter_map(|t| read_local_lyrics(&t.audio_path).map(|l| (t.id.clone(), l))).collect()
            }
            // First batch: dossier + catalog lookup + its tracks, in one call (an empty batch makes the dossier alone).
            let mut batches = tracks_needing_meta.chunks(BATCH);
            let first = batches.next().unwrap_or(&[]);
            let album = match generate_album_bundle(&cfg, &clis, &ck_bg, &album_tracks, first, &lyrics_of(first), &OrbisStore::app_support_dir(), &ident).await
            {
                Ok(bundle) => {
                    let _ = tx.send(AlbumGenEvent::Album(Ok(bundle.album.clone()))).await;
                    if !bundle.credits.is_empty() {
                        let _ = tx.send(AlbumGenEvent::Credits(bundle.credits)).await;
                    }
                    for tm in bundle.tracks {
                        let _ = tx.send(AlbumGenEvent::Track(tm)).await;
                    }
                    bundle.album
                }
                Err(err) => {
                    let _ = tx.send(AlbumGenEvent::Album(Err(err.to_string()))).await;
                    return;
                }
            };
            // The rest: tracks-only prompts that reuse that dossier, a few in flight at once.
            // Owned batches: borrowed chunks trip the Send check of the spawned future.
            let rest: Vec<Vec<Track>> = batches.map(<[Track]>::to_vec).collect();
            let mut rest = futures_util::stream::iter(rest.into_iter().enumerate())
                .map(|(i, batch)| {
                    let (cfg, clis, album) = (&cfg, &clis, &album);
                    async move { (i + 2, generate_album_tracks(cfg, clis, album, &batch, &lyrics_of(&batch)).await) }
                })
                .buffer_unordered(PARALLEL);
            while let Some((n, res)) = rest.next().await {
                match res {
                    Ok(tms) => {
                        for tm in tms {
                            let _ = tx.send(AlbumGenEvent::Track(tm)).await;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(AlbumGenEvent::BatchFailed(format!("batch {n}: {err}"))).await;
                    }
                }
            }
        });

        // Credits are saved from the loop below, which waits for the core's answer off the UI thread.
        let core = (!self.audio.is_remote()).then(|| self.audio.handle());
        cx.spawn(async move |this, cx| {
            let (mut album_ok, mut album_err, mut save_err, mut backend, mut lyric_hits) = (false, None::<String>, false, String::new(), 0_usize);
            let mut batch_errs: Vec<String> = Vec::new();
            while let Ok(ev) = rx.recv().await {
                if let AlbumGenEvent::Credits(credits) = ev {
                    let resp = match &core {
                        Some(core) => core.send(OrbisCommand::SaveTrackCredits { credits }).await,
                        None => OrbisResponse::Ok { message: "dispatched".into() },
                    };
                    let _ = this.update(cx, |app, cx| {
                        match resp {
                            OrbisResponse::Error { .. } => save_err = true,
                            _ => {
                                app.classical_graph = app.store.load_classical_graph();
                                app.engine_ui.ipc_cache.borrow_mut().clear();
                                // Composers / Compositions caches key on tracks_rev.
                                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                            }
                        }
                        cx.notify();
                    });
                    continue;
                }
                let written = this.update(cx, |app, cx| {
                    let mut write = None;
                    match ev {
                        AlbumGenEvent::Album(Ok(meta)) => {
                            let meta = merge_album_rerun(meta, app.engine_ui.meta.album_meta.get(&cluster_key));
                            backend = meta.generated_by.clone();
                            write = Some(app.writes.write(orbis_types::StoreWrite::AlbumMetadata(meta.clone())));
                            app.engine_ui.meta.album_meta.insert(cluster_key.clone(), meta);
                            album_ok = true;
                        }
                        AlbumGenEvent::Album(Err(e)) => album_err = Some(e),
                        AlbumGenEvent::BatchFailed(e) => batch_errs.push(e),
                        AlbumGenEvent::Track(tm) => {
                            let old = app.engine_ui.meta.track_meta.get(&tm.track_id).cloned();
                            let mut tm = merge_track_rerun(tm, old.as_ref());
                            keep_known_lyrics(&mut tm, old.as_ref());
                            if tm.has_lyrics() {
                                lyric_hits += 1;
                            }
                            write = Some(app.writes.write(orbis_types::StoreWrite::TrackMetadata(tm.clone())));
                            let id = tm.track_id.clone();
                            app.engine_ui.meta.busy_tracks.remove(&id);
                            app.engine_ui.meta.insert_track_meta(tm);
                            app.engine_ui.meta.refresh_parsed_lyrics(&id);
                        }
                        // Additive (INSERT OR REPLACE): file-tag credits stay; graph panel and Facet Lens pick these up.
                        // Saved above, before this update.
                        AlbumGenEvent::Credits(_) => {}
                    }
                    cx.notify();
                    write
                });
                if let Ok(Some(write)) = written
                    && write.await.is_err()
                {
                    save_err = true;
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_albums.remove(&cluster_key);
                for id in &busy_ids {
                    app.engine_ui.meta.busy_tracks.remove(id);
                }
                app.refresh_online_overlay();
                if let Some(err) = album_err {
                    app.resolve_toast(toast_id, ToastKind::Error, err);
                } else if !album_ok {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_worker_stopped"));
                } else if save_err {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_save_failed"));
                } else if !batch_errs.is_empty() {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Error,
                        tf(app.session.locale, "toast.meta_album_partial", &[("n", &batch_errs.len().to_string()), ("errors", &batch_errs.join("; "))]),
                    );
                } else if lyric_hits > 0 {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Success,
                        tf(app.session.locale, "toast.meta_album_ready_lyrics", &[("by", &backend), ("n", &lyric_hits.to_string())]),
                    );
                } else {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_album_ready", &[("by", &backend)]));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens "Wrong match?" for an album and fetches up to 8 catalog candidates in the background.
    pub fn open_release_picker(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let lead = read_query_tracks(&queries, album_tracks_query(&cluster_key), 1).await.and_then(|v| v.into_iter().next());
            if let Some(lead) = lead {
                let _ = this.update(cx, |app, cx| app.show_release_picker(cluster_key, lead, cx));
            }
        })
        .detach();
    }

    fn show_release_picker(&mut self, cluster_key: String, lead: Track, cx: &mut Context<'_, Self>) {
        self.engine_ui.meta.release_picker = Some((cluster_key.clone(), None));
        self.modal = Some(ModalKind::ReleasePicker(cluster_key.clone()));
        let (tx, rx) = async_channel::bounded::<Vec<ReleaseCandidate>>(1);
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send(release_candidates(&lead.artist, &lead.album, 8).await).await;
        });
        cx.spawn(async move |this, cx| {
            let found = rx.recv().await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                // Ignore a late answer for a picker the user already closed or reopened elsewhere.
                if app.engine_ui.meta.release_picker.as_ref().is_some_and(|(ck, _)| *ck == cluster_key) {
                    app.engine_ui.meta.release_picker = Some((cluster_key, Some(found)));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Pins (or with `None`, unpins) the album's release, then re-fetches its metadata with that choice.
    pub fn set_release_pin(&mut self, cluster_key: String, pin: Option<orbis_types::PinnedRelease>, cx: &mut Context<'_, Self>) {
        let meta = self
            .engine_ui
            .meta
            .album_meta
            .entry(cluster_key.clone())
            .or_insert_with(|| AlbumMetadata { cluster_key: cluster_key.clone(), ..Default::default() });
        meta.pinned_release = pin;
        let write = orbis_types::StoreWrite::AlbumMetadata(meta.clone());
        self.store_write(write, |_, _| {});
        self.engine_ui.meta.release_picker = None;
        self.close_modal();
        self.generate_album_metadata_ai(cluster_key, cx);
    }

    pub fn generate_track_metadata_ai(&mut self, track_id: String, open_modal: bool, cx: &mut Context<'_, Self>) {
        if open_modal {
            self.open_track_metadata(&track_id, cx);
        }
        if !self.engine_ui.meta.busy_tracks.insert(track_id.clone()) {
            return;
        }
        let Some(track) = self.track_by_id(&track_id).cloned() else {
            self.engine_ui.meta.busy_tracks.remove(&track_id);
            return;
        };
        let toast_id = self.toast_loading(tf(self.session.locale, "toast.meta_track_generating", &[("title", &track.title)]));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let album = self.engine_ui.meta.album_meta.get(&track.cluster_key()).cloned();
        let (tx, rx) = async_channel::bounded::<Result<TrackMetadata, String>>(1);

        self.remote_bridge.spawn_bg(async move {
            let local = read_local_lyrics(&track.audio_path);
            let key = orbis_mcp::keychain::acoustid_key();
            let _ = tx
                .send(
                    generate_track_metadata(&cfg, &clis, &track, local, &OrbisStore::app_support_dir(), album.as_ref(), key.as_deref())
                        .await
                        .map_err(|e| e.to_string()),
                )
                .await;
        });

        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            // The metadata shows at once; the "ready" toast waits for the write.
            let pending = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_tracks.remove(&track_id);
                let pending = match outcome {
                    Ok(Ok(meta)) => {
                        let (has_lrc, src, by) = (meta.has_lyrics(), meta.lyrics_source.clone().unwrap_or_default(), meta.generated_by.clone());
                        let write = app.writes.write(orbis_types::StoreWrite::TrackMetadata(meta.clone()));
                        app.engine_ui.meta.insert_track_meta(meta);
                        app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                        app.refresh_online_overlay();
                        Some((write, has_lrc, src, by))
                    }
                    Ok(Err(err)) => {
                        app.resolve_toast(toast_id, ToastKind::Error, err);
                        None
                    }
                    Err(_) => {
                        app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_worker_stopped"));
                        None
                    }
                };
                cx.notify();
                pending
            });
            let Ok(Some((write, has_lrc, src, by))) = pending else { return };
            let saved = write.await.is_ok();
            let _ = this.update(cx, |app, cx| {
                if !saved {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_save_failed"));
                } else if has_lrc {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_track_ready_lyrics", &[("src", &src), ("by", &by)]));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_track_ready", &[("by", &by)]));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_track_metadata_tags(&mut self, track_id: &str) {
        let Some(meta) = self.engine_ui.meta.track_meta.get(track_id).cloned() else { return };
        let Some(orig) = self.track_by_id(track_id).cloned() else { return };
        let Some(genre) = meta.genre.as_deref().map(str::trim).filter(|g| !g.is_empty() && *g != orig.genre) else {
            self.notify_toast(t(self.session.locale, "toast.meta_tags_up_to_date"));
            return;
        };
        let patch = TagPatch { track_id: orig.id.clone(), title: None, artist: None, album: None, genre: Some(genre.to_string()) };
        let (track_id, genre) = (track_id.to_string(), genre.to_string());
        self.audio.request(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: false }, move |app, r, _| match r {
            OrbisResponse::TagPreview { applied: true, .. } => {
                if let Some(&idx) = app.track_index.get(&track_id)
                    && let Some(tr) = std::sync::Arc::make_mut(&mut app.tracks).get_mut(idx)
                {
                    tr.genre.clone_from(&genre);
                    let write = orbis_types::StoreWrite::UserTracks(vec![tr.clone()]);
                    app.tracks_rev = app.tracks_rev.wrapping_add(1);
                    app.store_write(write, move |app, res| match res {
                        Ok(_) => app.toast_success(tf(app.session.locale, "toast.meta_genre_applied", &[("genre", &genre)])),
                        Err(_) => app.toast_error(t(app.session.locale, "toast.meta_tag_persist_failed")),
                    });
                    return;
                }
                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                app.toast_success(tf(app.session.locale, "toast.meta_genre_applied", &[("genre", &genre)]));
            }
            OrbisResponse::Error { message, .. } => app.toast_error(message),
            _ => {}
        });
    }
}

#[cfg(test)]
mod overlay_tests {
    use orbis_types::{MatchConfidence, PinnedRelease};

    #[test]
    fn rerun_keeps_pin_and_user_fields() {
        let mut old = AlbumMetadata {
            record_label: Some("My Label".into()),
            pinned_release: Some(PinnedRelease { source: "musicbrainz".into(), id: "f5093c06-23e3-404f-aeaa-40f72885ee3a".into() }),
            ..Default::default()
        };
        old.field_sources.insert("record_label".into(), "user".into());
        let mut new = AlbumMetadata { record_label: Some("Columbia".into()), ..Default::default() };
        new.field_sources.insert("record_label".into(), "musicbrainz".into());
        super::carry_user_state(&mut new, Some(&old));
        assert_eq!(new.record_label.as_deref(), Some("My Label"));
        assert_eq!(new.source_of("record_label"), Some("user"));
        assert!(new.pinned_release.is_some());
    }

    #[test]
    fn offline_rerun_does_not_replace_a_verified_record() {
        let mut old = AlbumMetadata {
            record_label: Some("Columbia".into()),
            match_confidence: Some(MatchConfidence::Exact),
            review_summary: "old".into(),
            ..Default::default()
        };
        old.field_sources.insert("record_label".into(), "musicbrainz".into());
        let mut ai_only = AlbumMetadata { record_label: Some("Guess".into()), review_summary: "fresh".into(), ..Default::default() };
        ai_only.field_sources.insert("record_label".into(), "ai".into());
        assert!(!super::should_replace(&ai_only, Some(&old)));
        let merged = super::merge_album_rerun(ai_only.clone(), Some(&old));
        assert_eq!((merged.record_label.as_deref(), merged.source_of("record_label")), (Some("Columbia"), Some("musicbrainz")), "verified facts stay");
        assert_eq!(merged.review_summary, "fresh", "prose refreshes");
        assert_eq!(merged.match_confidence, Some(MatchConfidence::Exact));
        let matched = AlbumMetadata { match_confidence: Some(MatchConfidence::Text), ..Default::default() };
        assert!(super::should_replace(&matched, Some(&old)), "a run that matched replaces the record");
        assert!(super::should_replace(&ai_only, None), "nothing to keep");
        let legacy = AlbumMetadata { online_source: Some("iTunes".into()), canonical_title: Some("Kind of Blue".into()), ..Default::default() };
        assert!(!super::should_replace(&ai_only, Some(&legacy)), "a pre-provenance catalog record counts as matched");
    }

    #[test]
    fn offline_track_rerun_keeps_catalog_numbers() {
        let old = TrackMetadata {
            isrc: Some("USSM15900113".into()),
            online_source: Some("MusicBrainz".into()),
            canonical_album: Some("Kind of Blue".into()),
            match_confidence: Some(MatchConfidence::Exact),
            liner_notes: "old".into(),
            ..Default::default()
        };
        let new = TrackMetadata { liner_notes: "fresh".into(), ..Default::default() };
        let merged = super::merge_track_rerun(new, Some(&old));
        assert_eq!((merged.isrc.as_deref(), merged.online_source.as_deref()), (Some("USSM15900113"), Some("MusicBrainz")));
        assert_eq!(merged.match_confidence, Some(MatchConfidence::Exact));
        assert_eq!(merged.liner_notes, "fresh", "AI prose still refreshes");
        let matched = TrackMetadata { isrc: Some("NEW".into()), online_source: Some("iTunes".into()), ..Default::default() };
        assert_eq!(super::merge_track_rerun(matched, Some(&old)).isrc.as_deref(), Some("NEW"), "a run that matched replaces it");
    }

    use super::{KeyMove, MetadataUiState, Renames, apply_online_overlay, carry_renamed_keys, keep_known_lyrics};

    #[test]
    fn measured_bpm_wins_but_ai_key_stays() {
        let mut st = MetadataUiState::default();
        st.measured.insert("a".into(), (Some(128.0), Some("A minor".into())));
        st.measured.insert("b".into(), (None, Some("D major".into())));
        let ai = |id: &str, key: Option<&str>| TrackMetadata { track_id: id.into(), bpm: Some(120.0), musical_key: key.map(Into::into), ..Default::default() };
        st.insert_track_meta(ai("a", Some("C major")));
        st.insert_track_meta(ai("b", None));
        assert_eq!((st.track_meta["a"].bpm, st.track_meta["a"].musical_key.as_deref()), (Some(128.0), Some("C major")));
        assert_eq!((st.track_meta["b"].bpm, st.track_meta["b"].musical_key.as_deref()), (Some(120.0), Some("D major")));
    }
    use orbis_types::{AlbumMetadata, ArtistMetadata, Bookmark, ListenLaterItem, ListenLaterKind, OnlineTrackInfo, Track, TrackMetadata};
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn track(id: &str, title: &str, cover: Option<PathBuf>) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "Kind of Blue".into(),
            artist: "Miles Davis".into(),
            genre: String::new(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: cover,
            audio_path: PathBuf::new(),
        }
    }

    #[test]
    fn overlay_sets_canonical_titles_and_fills_only_missing_covers() {
        let dir = std::env::temp_dir().join(format!("orbis-overlay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (online_cover, own_cover) = (dir.join("online.jpg"), dir.join("own.jpg"));
        std::fs::write(&online_cover, b"x").unwrap();
        std::fs::write(&own_cover, b"x").unwrap();

        let mut tracks = vec![track("a", "Track 01", None), track("b", "blue in green", Some(own_cover.clone())), track("c", "Flamenco", None)];
        let ck = tracks[0].cluster_key();
        let album = AlbumMetadata {
            cluster_key: ck.clone(),
            cover_path: Some(online_cover.to_string_lossy().into()),
            online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "So What".into(), ..Default::default() }],
            ..Default::default()
        };
        let tm = TrackMetadata { track_id: "b".into(), canonical_title: Some("Blue in Green".into()), ..Default::default() };
        let albums = HashMap::from([(ck, album)]);
        let metas = HashMap::from([("b".to_string(), tm)]);

        let none = HashMap::new();
        assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
        assert_eq!(tracks[0].title, "So What", "album tracklist gives the canonical title");
        assert_eq!(tracks[1].title, "Blue in Green", "track metadata gives the canonical title");
        assert_eq!(tracks[2].title, "Flamenco", "unmatched track keeps its own title");
        assert_eq!(tracks[0].cover_path.as_ref(), Some(&online_cover));
        assert_eq!(tracks[1].cover_path.as_ref(), Some(&own_cover), "never replaces the user's own cover");
        assert!(!apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()), "second pass changes nothing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn file_numbers_beat_another_pressing_and_placeholder_titles_take_the_official_one() {
        // Real case: a 12-track CD rip named "NN - Title.wav"; the catalog matched a 10-track pressing in another order.
        let file = |id: &str, stem: &str| {
            let mut t = track(id, stem, None);
            t.audio_path = PathBuf::from(format!("/m/[2004] Giac Mo Co That/{stem}.wav"));
            t
        };
        let mut tracks =
            vec![file("q", "08 - Quen Mot Cuoc Tinh"), file("t", "03 - Tim Em La Cua Anh"), file("g", "01 - Giac Mo Co That"), file("c", "02 - Trang Chieu")];
        tracks[2].title = "Giấc Mơ Có Thật".into();
        let ck = tracks[0].cluster_key();
        let online = |id: &str, title: &str, n| OnlineTrackInfo { track_id: id.into(), title: title.into(), track_number: Some(n), ..Default::default() };
        let album = AlbumMetadata {
            online_tracks: vec![online("q", "Quên Một Cuộc Tình", 5), online("c", "Trăng Chiều", 9), online("g", "Giấc Mơ Có Thật", 2)],
            ..Default::default()
        };
        let ai_title = ("t".to_string(), TrackMetadata { track_id: "t".into(), canonical_title: Some("Tìm Em Là Của Anh".into()), ..Default::default() });
        let albums = HashMap::from([(ck, album)]);
        let metas = HashMap::from([ai_title]);
        let none = HashMap::new();
        assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
        let got: Vec<&str> = tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(got, ["Giấc Mơ Có Thật", "Trăng Chiều", "Tìm Em Là Của Anh", "Quên Một Cuộc Tình"]);
    }

    #[test]
    fn two_disc_folders_and_apple_disc_names_do_not_interleave() {
        let at = |id: &str, path: &str| {
            let mut t = track(id, id, None);
            t.audio_path = PathBuf::from(path);
            t
        };
        let mut tracks = vec![
            at("b1", "/m/Album/CD2/01 - x.flac"),
            at("a2", "/m/Album/CD1/02 - y.flac"),
            at("b2", "/m/Album/CD2/02 - z.flac"),
            at("a1", "/m/Album/CD1/01 - w.flac"),
        ];
        apply_online_overlay(&mut tracks, &HashMap::new(), &HashMap::new(), &HashMap::new(), &mut Renames::default());
        let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2", "b1", "b2"]);

        let mut apple = vec![at("d2t1", "/m/A/2-01 x.m4a"), at("d1t2", "/m/A/1-02 y.m4a"), at("d1t1", "/m/A/1-01 z.m4a")];
        apply_online_overlay(&mut apple, &HashMap::new(), &HashMap::new(), &HashMap::new(), &mut Renames::default());
        let ids: Vec<&str> = apple.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["d1t1", "d1t2", "d2t1"]);
    }

    #[test]
    fn rerun_without_lyrics_keeps_the_known_ones() {
        let old = TrackMetadata {
            lyrics_lrc: Some("[00:01.00] Quên".into()),
            lyrics_source: Some("AI Synced LRC".into()),
            lyricists: vec!["Phạm Duy".into()],
            ..Default::default()
        };
        let mut fresh = TrackMetadata::default();
        keep_known_lyrics(&mut fresh, Some(&old));
        assert_eq!((fresh.lyrics_lrc.as_deref(), fresh.lyrics_source.as_deref()), (Some("[00:01.00] Quên"), Some("AI Synced LRC")));
        assert_eq!(fresh.lyricists, ["Phạm Duy"]);
        let mut found = TrackMetadata { lyrics_lrc: Some("[00:01.00] LRCLIB".into()), ..Default::default() };
        keep_known_lyrics(&mut found, Some(&old));
        assert_eq!(found.lyrics_lrc.as_deref(), Some("[00:01.00] LRCLIB"), "new lyrics win");
    }

    #[test]
    fn album_tracks_follow_release_order_without_leaving_their_slots() {
        let mut tracks =
            vec![track("c", "C", None), track("x", "Other album", None), track("u", "Unnumbered", None), track("a", "A", None), track("b", "B", None)];
        tracks[1].album = "Elsewhere".into();
        let ck = tracks[0].cluster_key();
        let num = |id: &str, n| (id.to_string(), TrackMetadata { track_id: id.into(), track_number: Some(n), ..Default::default() });
        // "u" is numbered on another release (a compilation hit): that number must not move it.
        let compilation = (
            "u".to_string(),
            TrackMetadata { track_id: "u".into(), track_number: Some(1), canonical_album: Some("Greatest Hits".into()), ..Default::default() },
        );
        let metas = HashMap::from([num("c", 3), num("a", 1), compilation]);
        // "b" has no track metadata: its number comes from the album tracklist.
        let album = AlbumMetadata {
            tracklist: vec![OnlineTrackInfo { track_id: "b".into(), title: "B".into(), track_number: Some(2), ..Default::default() }],
            ..Default::default()
        };
        let albums = HashMap::from([(ck, album)]);
        let none = HashMap::new();
        assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
        let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "x", "b", "c", "u"], "other album keeps its slot, unnumbered goes last");
        assert!(!apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()), "idempotent");
    }

    #[test]
    fn verified_names_rename_album_and_artist_and_report_moved_keys() {
        let mut tracks = vec![track("a", "Viva!", None), track("b", "Other", None)];
        for t in &mut tracks {
            t.artist = "BONDshineOficial".into();
            t.album = "Local Library".into();
        }
        let old_ck = tracks[0].cluster_key();
        // Only track "a" is on the verified tracklist, so only it moves to the real album.
        let album = AlbumMetadata {
            cluster_key: old_ck.clone(),
            canonical_title: Some("Born".into()),
            online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "Viva!".into(), ..Default::default() }],
            ..Default::default()
        };
        let alias = ArtistMetadata { artist_key: "bondshineoficial".into(), canonical_name: Some("Bond".into()), ..Default::default() };
        let (albums, artists) = (HashMap::from([(old_ck.clone(), album)]), HashMap::from([("bondshineoficial".to_string(), alias)]));
        let mut r = Renames::default();
        assert!(apply_online_overlay(&mut tracks, &albums, &HashMap::new(), &artists, &mut r));
        assert_eq!((tracks[0].artist.as_str(), tracks[0].album.as_str()), ("Bond", "Born"));
        assert_eq!(tracks[1].album, "Local Library", "unmatched track keeps its album");
        assert!(r.albums.iter().any(|m| m.old == old_ck && m.new == tracks[0].cluster_key() && m.title == "Born"));
        assert!(r.artists.iter().any(|m| m.old == "bondshineoficial" && m.new == "bond"));
        assert!(!apply_online_overlay(&mut tracks, &albums, &HashMap::new(), &artists, &mut Renames::default()), "idempotent");

        // A real album tag is kept even when the catalog hit names a compilation.
        let mut tagged = vec![track("c", "Viva!", None)];
        tagged[0].album = "Born".into();
        let tm = TrackMetadata { track_id: "c".into(), canonical_album: Some("Explosive: The Best of Bond".into()), ..Default::default() };
        apply_online_overlay(&mut tagged, &HashMap::new(), &HashMap::from([("c".to_string(), tm)]), &HashMap::new(), &mut Renames::default());
        assert_eq!(tagged[0].album, "Born");
    }

    #[test]
    fn real_tags_win_over_catalog() {
        let mut tracks = vec![track("a", "Freddie Freeloader", None)];
        tracks[0].audio_path = PathBuf::from("/m/02 freddie.flac");
        let tm = TrackMetadata { track_id: "a".into(), canonical_title: Some("Freddie Freeloader (2009 Remaster)".into()), ..Default::default() };
        let alias = ArtistMetadata { artist_key: "miles davis".into(), canonical_name: Some("Miles Davis Sextet".into()), ..Default::default() };
        let (metas, artists) = (HashMap::from([("a".to_string(), tm)]), HashMap::from([(super::artist_key("Miles Davis"), alias)]));
        assert!(!apply_online_overlay(&mut tracks, &HashMap::new(), &metas, &artists, &mut Renames::default()));
        assert_eq!((tracks[0].title.as_str(), tracks[0].artist.as_str()), ("Freddie Freeloader", "Miles Davis"));

        // A title that is just the file name is a placeholder, so the catalog may fill it.
        tracks[0].title = "02 Freddie".into();
        assert!(apply_online_overlay(&mut tracks, &HashMap::new(), &metas, &HashMap::new(), &mut Renames::default()));
        assert_eq!(tracks[0].title, "Freddie Freeloader (2009 Remaster)");
    }

    #[test]
    fn carry_moves_keyed_data_without_overwriting_the_target() {
        let mv = |old: &str, new: &str| KeyMove { old: old.into(), new: new.into(), title: "Born".into(), subtitle: "Bond".into() };
        let r = Renames { albums: [mv("x::local", "bond::born"), mv("x::other", "bond::taken")].into(), artists: [mv("x", "bond")].into() };
        let mut metas = HashMap::from([
            ("x::local".to_string(), AlbumMetadata { cluster_key: "x::local".into(), review_summary: "old".into(), ..Default::default() }),
            ("x::other".to_string(), AlbumMetadata { cluster_key: "x::other".into(), review_summary: "old".into(), ..Default::default() }),
            ("bond::taken".to_string(), AlbumMetadata { cluster_key: "bond::taken".into(), review_summary: "mine".into(), ..Default::default() }),
        ]);
        let mut s = orbis_types::PersistedSession::default();
        s.ratings.insert("al:x::local".into(), 4);
        s.ratings.insert("al:x::other".into(), 2);
        s.ratings.insert("al:bond::taken".into(), 5);
        s.listen_later.push(ListenLaterItem {
            kind: ListenLaterKind::Album,
            key: "x::local".into(),
            title: "Local Library".into(),
            subtitle: "x".into(),
            added_at_unix: 1,
        });
        s.bookmarks.push(Bookmark { route: "artists/x".into(), title: "x".into(), subtitle: String::new(), added_at_unix: 1 });

        let (saved, dirty) = carry_renamed_keys(&r, &mut metas, &mut s);
        assert!(dirty);
        assert_eq!(saved.len(), 1, "only the album without a dossier gets one");
        assert_eq!(metas["bond::born"].cluster_key, "bond::born");
        assert_eq!(metas["bond::taken"].review_summary, "mine", "target's own dossier wins");
        assert_eq!(s.ratings.get("al:bond::born"), Some(&4));
        assert_eq!(s.ratings.get("al:bond::taken"), Some(&5), "target's own rating wins");
        assert_eq!((s.listen_later[0].key.as_str(), s.listen_later[0].title.as_str()), ("bond::born", "Born"));
        assert_eq!(s.bookmarks[0].route, "artists/bond");
        assert!(!carry_renamed_keys(&r, &mut metas, &mut s).1, "second pass changes nothing");
    }
}
#[cfg(test)]
mod oracle_tests;
