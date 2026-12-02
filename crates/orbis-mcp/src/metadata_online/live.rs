#![allow(clippy::print_stdout)]

use super::*;

#[tokio::test]
#[ignore = "hits iTunes / MusicBrainz / Wikipedia"]
async fn live_catalog_lookups_return_real_data() {
    let it = lookup_release("Miles Davis", "Kind of Blue", &MatchHints::default()).await.expect("release");
    println!("{} | {} | {:?} | {:?} | {} tracks | cover {:?}", it.source, it.album_title, it.release_date, it.genre, it.tracks.len(), it.cover_url);
    assert!(!it.tracks.is_empty());
    let mb = mb_release("Miles Davis", "Kind of Blue", &MatchHints::default()).await;
    if let Some(mb) = &mb {
        println!(
            "MB {} | {:?} | {:?} | {:?} | {} tracks | isrc0 {:?}",
            mb.album_title,
            mb.label,
            mb.catalog_number,
            mb.barcode,
            mb.tracks.len(),
            mb.tracks.first().and_then(|t| t.isrc.clone())
        );
    } else {
        println!("MB release: none (server busy?)");
    }
    let (t, r) = lookup_track("Radiohead", "Karma Police").await.expect("track");
    println!("track {} #{:?} on {} ({:?})", t.title, t.track_number, r.album_title, r.release_date);
    let a = lookup_artist("Radiohead").await.expect("artist");
    println!(
        "artist {} {:?} {:?} from {:?} members {:?} img {:?} wiki {:?}",
        a.name,
        a.artist_type,
        a.active_from,
        a.origin,
        a.members,
        a.image_url,
        a.wiki_extract.as_deref().map(|s| &s[..s.len().min(80)])
    );
    assert!(a.image_url.is_some() && a.wiki_extract.is_some());
    let dir = std::env::temp_dir().join(format!("orbis-live-{}", std::process::id()));
    let img = download_image(a.image_url.as_deref().unwrap(), &dir).await;
    println!("downloaded {img:?}");
    assert!(img.is_some());
    if let Some(url) = mb.and_then(|m| m.cover_url) {
        println!("caa cover {:?}", download_image(&url, &dir).await);
    }
    let _ = std::fs::remove_dir_all(dir);
}
