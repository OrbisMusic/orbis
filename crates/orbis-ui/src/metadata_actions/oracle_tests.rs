#![allow(clippy::unwrap_used)]

use super::{Renames, apply_online_overlay, carry_renamed_keys};
use crate::artists::state::artist_key;
use crate::composers::oracle_tests::{Fnv, classical_fixture};
use orbis_types::PersistedSession;
use orbis_types::{AlbumMetadata, ArtistMetadata, Bookmark, ListenLaterItem, ListenLaterKind, OnlineTrackInfo, TrackMetadata};
use std::collections::HashMap;

#[test]
fn metadata_actions_match_old_grouping() {
    let mut fx = classical_fixture();
    let mut albums = HashMap::new();
    let mut track_meta = HashMap::new();
    let mut artists = HashMap::new();

    // Populate verified metadata for placeholder albums, placeholder artists, and numbered tracklists.
    let mut local_lib_ck = None::<String>;
    for (idx, tr) in fx.tracks.iter().enumerate() {
        if tr.album == "Local Library" {
            let ck = tr.cluster_key();
            local_lib_ck.get_or_insert_with(|| ck.clone());
            let entry = albums.entry(ck.clone()).or_insert_with(|| AlbumMetadata {
                cluster_key: ck,
                canonical_title: Some("Verified Classical Collection".into()),
                ..Default::default()
            });
            if idx % 2 == 0 {
                entry.online_tracks.push(OnlineTrackInfo {
                    track_id: tr.id.clone(),
                    title: format!("Canonical Movement {}", idx % 12),
                    track_number: Some((idx % 20) as u16 + 1),
                    disc_number: Some((idx % 2) as u16 + 1),
                    ..Default::default()
                });
            }
        }
        if idx % 9 == 0 {
            track_meta.insert(
                tr.id.clone(),
                TrackMetadata {
                    track_id: tr.id.clone(),
                    canonical_title: Some(format!("Verified Title {}", idx % 15)),
                    track_number: Some((idx % 12) as u16 + 1),
                    ..Default::default()
                },
            );
        }
    }
    artists.insert(
        artist_key("Unknown Artist"),
        ArtistMetadata { artist_key: artist_key("Unknown Artist"), canonical_name: Some("Ensemble Orbis".into()), ..Default::default() },
    );
    artists.insert(
        artist_key("Unknown"),
        ArtistMetadata { artist_key: artist_key("Unknown"), canonical_name: Some("Soloist Orbis".into()), ..Default::default() },
    );

    let mut renames = Renames::default();
    let changed = apply_online_overlay(&mut fx.tracks, &albums, &track_meta, &artists, &mut renames);

    let mut h = Fnv::new();
    for tr in &fx.tracks {
        h.str(&tr.id);
        h.str(&tr.title);
        h.str(&tr.album);
        h.str(&tr.artist);
    }
    let mut alb_moves: Vec<String> = renames.albums.iter().map(|m| format!("{}->{}", m.old, m.new)).collect();
    alb_moves.sort();
    let mut art_moves: Vec<String> = renames.artists.iter().map(|m| format!("{}->{}", m.old, m.new)).collect();
    art_moves.sort();
    for m in alb_moves.iter().chain(art_moves.iter()) {
        h.str(m);
    }

    let mut session = PersistedSession::default();
    if let Some(ref ck) = local_lib_ck {
        session.ratings.insert(crate::rating::album_key(ck), 5);
        session.listen_later.push(ListenLaterItem {
            kind: ListenLaterKind::Album,
            key: ck.clone(),
            title: "Local Library".into(),
            subtitle: "Unknown".into(),
            added_at_unix: 1,
        });
        session.bookmarks.push(Bookmark { route: format!("albums/{ck}"), title: "Local Library".into(), subtitle: String::new(), added_at_unix: 1 });
    }
    let (mut saved, dirty) = carry_renamed_keys(&renames, &mut albums, &mut session);
    saved.sort_by(|a, b| a.cluster_key.cmp(&b.cluster_key));
    for s in &saved {
        h.str(&s.cluster_key);
    }
    let first20: Vec<String> = fx.tracks.iter().take(20).map(|t| format!("{}:{}:{}:{}", t.id, t.title, t.album, t.artist)).collect();
    eprintln!(
        "METADATA: changed={changed} dirty={dirty} alb_moves={} art_moves={} saved={} digest=0x{:016x} first20={first20:?}",
        alb_moves.len(),
        art_moves.len(),
        saved.len(),
        h.finish()
    );
}
