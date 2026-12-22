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

/// A rerun that found no lyrics, or untimed ones for timed ones, keeps those the track had: album prompts never ask the AI for lyrics,
/// so AI lyrics from a single-track run would otherwise be wiped. Same for lyricists, which album runs often miss.
pub(super) fn keep_known_lyrics(new: &mut TrackMetadata, old: Option<&TrackMetadata>) {
    let Some(old) = old else { return };
    if old.has_lyrics() && (!new.has_lyrics() || (old.has_timed_lyrics() && !new.has_timed_lyrics())) {
        new.lyrics_lrc.clone_from(&old.lyrics_lrc);
        new.lyrics_source.clone_from(&old.lyrics_source);
    }
    if new.lyricists.is_empty() {
        new.lyricists.clone_from(&old.lyricists);
    }
}

/// The dossier to store after a background lookup: what it found over the saved one, whose prose and other fields stay.
pub(super) fn enriched_album(mut new: AlbumMetadata, old: Option<&AlbumMetadata>) -> AlbumMetadata {
    let Some(o) = old else { return new };
    if !o.review_summary.trim().is_empty() {
        // The lookup writes no prose of its own, only a placeholder.
        new.review_summary.clear();
        new.generated_by.clone_from(&o.generated_by);
    }
    if o.edition_notes.is_some() {
        new.edition_notes = None;
    }
    let same_release = (new.musicbrainz_release_id.is_some() && new.musicbrainz_release_id == o.musicbrainz_release_id)
        || (new.itunes_collection_id.is_some() && new.itunes_collection_id == o.itunes_collection_id);
    let other_release = new.online_source.is_some() && o.online_source.is_some() && !same_release;
    let mut merged = merge_album_rerun(new, old);
    if other_release {
        // Its facts belong to the release it was matched to before; its prose is about the album.
        let prose = AlbumMetadata {
            review_summary: o.review_summary.clone(),
            production_notes: o.production_notes.clone(),
            cultural_context: o.cultural_context.clone(),
            highlights: o.highlights.clone(),
            similar_artists: o.similar_artists.clone(),
            moods: o.moods.clone(),
            styles: o.styles.clone(),
            ..Default::default()
        };
        fill_gaps(&mut merged, &prose);
    } else {
        fill_gaps(&mut merged, o);
    }
    merged
}

/// Track counterpart of [`enriched_album`].
pub(super) fn enriched_track(mut new: TrackMetadata, old: Option<&TrackMetadata>) -> TrackMetadata {
    let Some(o) = old else { return new };
    if !(o.sonic_profile.trim().is_empty() && o.liner_notes.trim().is_empty()) {
        new.sonic_profile.clear();
        new.liner_notes.clear();
        new.generated_by.clone_from(&o.generated_by);
    }
    let found_lyrics = new.has_lyrics();
    keep_known_lyrics(&mut new, old);
    let mut merged = merge_track_rerun(new, old);
    fill_gaps(&mut merged, o);
    merged.is_instrumental &= !found_lyrics;
    for (f, src) in o.field_sources.iter().filter(|(_, s)| *s == "user") {
        merged.field_sources.insert(f.clone(), src.clone());
    }
    merged
}

/// Gives every field `new` leaves empty the value of `old`, with where it came from.
fn fill_gaps<T: serde::Serialize + serde::de::DeserializeOwned>(new: &mut T, old: &T) {
    use serde_json::Value;
    let is_gap = |v: &Value| match v {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    };
    // Through JSON, like `carry_user_state`, so a field added to the struct is never forgotten here.
    let (Ok(Value::Object(mut o)), Ok(Value::Object(mut n))) = (serde_json::to_value(old), serde_json::to_value(&*new)) else { return };
    let old_sources = o.remove("field_sources").unwrap_or_default();
    let mut sources = n.remove("field_sources").unwrap_or_default();
    for (field, value) in o {
        if is_gap(&value) || !n.get(&field).is_none_or(is_gap) {
            continue;
        }
        if let (Some(src), Some(sources)) = (old_sources.get(&field), sources.as_object_mut()) {
            sources.insert(field.clone(), src.clone());
        }
        n.insert(field, value);
    }
    if sources.is_object() {
        n.insert("field_sources".into(), sources);
    }
    if let Ok(merged) = serde_json::from_value(Value::Object(n)) {
        *new = merged;
    }
}

#[cfg(test)]
mod tests {
    use super::{carry_user_state, enriched_album, enriched_track, keep_known_lyrics, merge_album_rerun, merge_track_rerun, should_replace};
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
        let mut untimed = TrackMetadata { lyrics_lrc: Some("LRCLIB".into()), ..Default::default() };
        keep_known_lyrics(&mut untimed, Some(&old));
        assert_eq!(untimed.lyrics_lrc.as_deref(), Some("[00:01.00] Quên"), "unless they cannot run as karaoke and the old ones can");
    }

    const PLACEHOLDER: &str = "Configure an AI Engine in Settings";

    #[test]
    fn a_background_lookup_never_replaces_an_ai_dossier_with_its_placeholder() {
        let mut old = AlbumMetadata {
            review_summary: "AI review".into(),
            production_notes: Some("Warm tape".into()),
            edition_notes: Some("First pressing".into()),
            engineers: vec!["Fred Plaut".into()],
            awards: vec!["Grammy".into()],
            generated_by: "claude".into(),
            ..Default::default()
        };
        old.field_sources.insert("engineers".into(), "ai".into());
        let found = AlbumMetadata {
            review_summary: PLACEHOLDER.into(),
            edition_notes: Some("FLAC 16-bit".into()),
            record_label: Some("Columbia".into()),
            online_source: Some("iTunes".into()),
            match_confidence: Some(MatchConfidence::Text),
            generated_by: "Online catalog".into(),
            ..Default::default()
        };
        let m = enriched_album(found.clone(), Some(&old));
        assert_eq!(
            (m.review_summary.as_str(), m.production_notes.as_deref(), m.edition_notes.as_deref()),
            ("AI review", Some("Warm tape"), Some("First pressing"))
        );
        assert_eq!((m.engineers.as_slice(), m.source_of("engineers"), m.awards.len()), (["Fred Plaut".to_string()].as_slice(), Some("ai"), 1));
        assert_eq!((m.record_label.as_deref(), m.online_source.as_deref(), m.generated_by.as_str()), (Some("Columbia"), Some("iTunes"), "claude"));
        assert_eq!(enriched_album(found.clone(), None), found, "with nothing saved the lookup is stored as it is");
        let missed = AlbumMetadata { review_summary: PLACEHOLDER.into(), generated_by: "Online catalog".into(), ..Default::default() };
        assert_eq!(enriched_album(missed, Some(&m)).review_summary, "AI review", "nor when it matched nothing");
    }

    #[test]
    fn a_retried_lookup_keeps_the_cover_of_the_same_release_only() {
        let old = AlbumMetadata {
            cover_path: Some("/covers/a.jpg".into()),
            barcode: Some("1".into()),
            itunes_collection_id: Some(7),
            online_source: Some("iTunes".into()),
            ..Default::default()
        };
        let again = |id| AlbumMetadata {
            itunes_collection_id: Some(id),
            online_source: Some("iTunes".into()),
            match_confidence: Some(MatchConfidence::Text),
            ..Default::default()
        };
        assert_eq!(enriched_album(again(7), Some(&old)).cover_path.as_deref(), Some("/covers/a.jpg"));
        let other = enriched_album(again(8), Some(&old));
        assert_eq!((other.cover_path, other.barcode), (None, None), "another release's facts do not mix in");
    }

    #[test]
    fn a_background_lookup_adds_lyrics_and_keeps_the_rest_of_the_track() {
        let mut old = TrackMetadata {
            sonic_profile: "Crisp".into(),
            liner_notes: "1959".into(),
            composers: vec!["Miles Davis".into()],
            instrumentation: vec!["Trumpet".into()],
            energy: Some(40),
            is_instrumental: true,
            generated_by: "claude".into(),
            ..Default::default()
        };
        old.field_sources.insert("composers".into(), "ai".into());
        old.field_sources.insert("title".into(), "user".into());
        let found = TrackMetadata {
            title: "So What".into(),
            sonic_profile: "FLAC".into(),
            liner_notes: PLACEHOLDER.into(),
            lyrics_lrc: Some("[00:01.00] So".into()),
            lyrics_source: Some("LRCLIB Synced".into()),
            generated_by: "Local + LRCLIB".into(),
            ..Default::default()
        };
        let m = enriched_track(found, Some(&old));
        assert_eq!((m.sonic_profile.as_str(), m.liner_notes.as_str(), m.generated_by.as_str()), ("Crisp", "1959", "claude"));
        assert_eq!((m.composers.len(), m.instrumentation.len(), m.energy), (1, 1, Some(40)));
        assert_eq!((m.lyrics_source.as_deref(), m.is_instrumental), (Some("LRCLIB Synced"), false), "a track with lyrics is sung");
        assert_eq!((m.source_of("composers"), m.source_of("title")), (Some("ai"), Some("user")));
        assert!(enriched_track(TrackMetadata::default(), Some(&old)).is_instrumental);
    }
}
