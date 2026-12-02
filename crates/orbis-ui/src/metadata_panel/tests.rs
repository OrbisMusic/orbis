use super::chips::{DossierBadge, dossier_badge};
use orbis_types::{AlbumMetadata, MatchConfidence};

#[test]
fn dossier_badge_never_verifies_old_or_ai_only_records() {
    let old = AlbumMetadata { online_source: Some("iTunes".into()), ..Default::default() };
    assert_eq!(dossier_badge(&old), DossierBadge::Unknown, "pre-provenance records are not verified");
    let mut ai = AlbumMetadata::default();
    ai.field_sources.insert("awards".into(), "ai".into());
    assert_eq!(dossier_badge(&ai), DossierBadge::Unmatched);
    let mut v = AlbumMetadata { match_confidence: Some(MatchConfidence::Exact), online_source: Some("MusicBrainz".into()), ..Default::default() };
    v.field_sources.insert("record_label".into(), "musicbrainz".into());
    assert_eq!(dossier_badge(&v), DossierBadge::Verified { confidence: MatchConfidence::Exact, source: "MusicBrainz".into() });
    let mut ai_assisted =
        AlbumMetadata { match_confidence: Some(MatchConfidence::AiAssisted), online_source: Some("MusicBrainz".into()), ..Default::default() };
    ai_assisted.field_sources.insert("record_label".into(), "musicbrainz".into());
    assert_eq!(dossier_badge(&ai_assisted), DossierBadge::AiAssisted { source: "MusicBrainz".into() }, "an AI-identified release is never shown as verified");
    let mut tags_only = AlbumMetadata::default();
    tags_only.field_sources.insert("catalog_number".into(), "tags".into());
    assert_eq!(dossier_badge(&tags_only), DossierBadge::Unmatched, "no catalog match: not 'Verified' even with tag facts");
}
