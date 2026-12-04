use orbis_types::{AlbumMetadata, TrackMetadata};

/// A re-run keeps what the user decided: the pinned release and every field the user set by hand.
pub(super) fn carry_user_state(new: &mut AlbumMetadata, old: Option<&AlbumMetadata>) {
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
pub(super) fn should_replace(new: &AlbumMetadata, old: Option<&AlbumMetadata>) -> bool {
    // Records saved before provenance carry only `online_source`; they are catalog matches too.
    !(new.match_confidence.is_none() && old.is_some_and(|o| o.match_confidence.is_some() || o.online_source.is_some()))
}

/// The record to store after a run: the new one, or the old verified one with refreshed prose.
pub(super) fn merge_album_rerun(mut new: AlbumMetadata, old: Option<&AlbumMetadata>) -> AlbumMetadata {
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
pub(super) fn merge_track_rerun(mut new: TrackMetadata, old: Option<&TrackMetadata>) -> TrackMetadata {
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

/// A rerun that found no lyrics keeps the ones the track had: album prompts never ask the AI for lyrics,
/// so AI lyrics from a single-track run would otherwise be wiped. Same for lyricists, which album runs often miss.
pub(super) fn keep_known_lyrics(new: &mut TrackMetadata, old: Option<&TrackMetadata>) {
    let Some(old) = old else { return };
    if !new.has_lyrics() && old.has_lyrics() {
        new.lyrics_lrc.clone_from(&old.lyrics_lrc);
        new.lyrics_source.clone_from(&old.lyrics_source);
    }
    if new.lyricists.is_empty() {
        new.lyricists.clone_from(&old.lyricists);
    }
}

/// Preserves existing AI prose when an online-only enrichment updates catalog fields on a previously AI-profiled album.
pub(super) fn preserve_ai_album(new: &mut AlbumMetadata, old: Option<&AlbumMetadata>) {
    let Some(o) = old.filter(|o| !o.review_summary.trim().is_empty() && new.review_summary.trim().is_empty()) else { return };
    (new.review_summary, new.production_notes) = (o.review_summary.clone(), o.production_notes.clone());
    if new.cultural_context.is_none() {
        new.cultural_context.clone_from(&o.cultural_context);
    }
    if new.highlights.is_empty() {
        new.highlights.clone_from(&o.highlights);
    }
    if new.similar_artists.is_empty() {
        new.similar_artists.clone_from(&o.similar_artists);
    }
    if new.moods.is_empty() {
        new.moods.clone_from(&o.moods);
    }
    if new.styles.is_empty() {
        new.styles.clone_from(&o.styles);
    }
    new.generated_by.clone_from(&o.generated_by);
}

/// Preserves existing AI sonic prose when an online-only enrichment updates track catalog fields or lyrics.
pub(super) fn preserve_ai_track(new: &mut TrackMetadata, old: Option<&TrackMetadata>) {
    let Some(o) = old.filter(|o| !o.sonic_profile.trim().is_empty() && new.sonic_profile.trim().is_empty()) else { return };
    (new.sonic_profile, new.liner_notes) = (o.sonic_profile.clone(), o.liner_notes.clone());
    if new.moods.is_empty() {
        new.moods.clone_from(&o.moods);
    }
    if new.subgenres.is_empty() {
        new.subgenres.clone_from(&o.subgenres);
    }
    new.generated_by.clone_from(&o.generated_by);
}

#[cfg(test)]
mod tests {
    use super::{carry_user_state, keep_known_lyrics, merge_album_rerun, merge_track_rerun, preserve_ai_album, preserve_ai_track, should_replace};
    use orbis_types::{AlbumMetadata, MatchConfidence, PinnedRelease, TrackMetadata};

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
        carry_user_state(&mut new, Some(&old));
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
        assert!(!should_replace(&ai_only, Some(&old)));
        let merged = merge_album_rerun(ai_only.clone(), Some(&old));
        assert_eq!((merged.record_label.as_deref(), merged.source_of("record_label")), (Some("Columbia"), Some("musicbrainz")), "verified facts stay");
        assert_eq!(merged.review_summary, "fresh", "prose refreshes");
        assert_eq!(merged.match_confidence, Some(MatchConfidence::Exact));
        let matched = AlbumMetadata { match_confidence: Some(MatchConfidence::Text), ..Default::default() };
        assert!(should_replace(&matched, Some(&old)), "a run that matched replaces the record");
        assert!(should_replace(&ai_only, None), "nothing to keep");
        let legacy = AlbumMetadata { online_source: Some("iTunes".into()), canonical_title: Some("Kind of Blue".into()), ..Default::default() };
        assert!(!should_replace(&ai_only, Some(&legacy)), "a pre-provenance catalog record counts as matched");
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
        let merged = merge_track_rerun(new, Some(&old));
        assert_eq!((merged.isrc.as_deref(), merged.online_source.as_deref()), (Some("USSM15900113"), Some("MusicBrainz")));
        assert_eq!(merged.match_confidence, Some(MatchConfidence::Exact));
        assert_eq!(merged.liner_notes, "fresh", "AI prose still refreshes");
        let matched = TrackMetadata { isrc: Some("NEW".into()), online_source: Some("iTunes".into()), ..Default::default() };
        assert_eq!(merge_track_rerun(matched, Some(&old)).isrc.as_deref(), Some("NEW"), "a run that matched replaces it");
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
    fn online_enrich_preserves_existing_ai_prose() {
        let old_album = AlbumMetadata {
            review_summary: "AI review".into(),
            production_notes: Some("Warm tape".into()),
            moods: vec!["Chill".into()],
            generated_by: "claude".into(),
            ..Default::default()
        };
        let mut new_album = AlbumMetadata { online_source: Some("iTunes".into()), generated_by: "Online catalog".into(), ..Default::default() };
        preserve_ai_album(&mut new_album, Some(&old_album));
        assert_eq!((new_album.review_summary.as_str(), new_album.production_notes.as_deref()), ("AI review", Some("Warm tape")));
        assert_eq!(new_album.moods, ["Chill"]);
        assert_eq!(new_album.generated_by, "claude");

        let old_track = TrackMetadata { sonic_profile: "Crisp".into(), liner_notes: "1959".into(), generated_by: "claude".into(), ..Default::default() };
        let mut new_track = TrackMetadata { online_source: Some("iTunes".into()), generated_by: "Online catalog".into(), ..Default::default() };
        preserve_ai_track(&mut new_track, Some(&old_track));
        assert_eq!((new_track.sonic_profile.as_str(), new_track.liner_notes.as_str()), ("Crisp", "1959"));
        assert_eq!(new_track.generated_by, "claude");
    }
}
