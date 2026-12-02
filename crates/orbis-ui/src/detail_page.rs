//! What an artist or genre page shows from its (possibly huge) set of tracks, built once per catalog edit,
//! page and like instead of on every frame: a genre can hold half a million tracks.

use crate::album_card::AlbumCardData;
use crate::library_logic::album_index_groups;
use crate::state::OrbisApp;
use orbis_types::Track;
use std::rc::Rc;
use std::sync::Arc;

pub struct DetailPage {
    /// Every track id of the page, for Play / Shuffle / Remove (cloned per click, never per frame).
    pub ids: Arc<[String]>,
    pub total_secs: f64,
    pub any_liked: bool,
    pub albums: Vec<DetailAlbum>,
}

/// One album edition among the page's tracks.
pub struct DetailAlbum {
    pub key: String,
    /// Position in `OrbisApp::tracks` of the track whose cover stands for the album.
    pub lead: usize,
    pub ids: Arc<[String]>,
}

impl DetailAlbum {
    /// The card for this album; `subtitle` is the line under the title (artist, or format on an artist page).
    pub(crate) fn card(&self, tracks: &[Track], subtitle: impl FnOnce(&Track) -> String) -> AlbumCardData {
        let lead = &tracks[self.lead];
        AlbumCardData {
            key: self.key.clone(),
            lead_id: lead.id.clone(),
            album: lead.album.clone(),
            artist: subtitle(lead),
            cover_path: lead.cover_path.clone(),
            track_ids: Arc::clone(&self.ids),
        }
    }
}

pub fn build_detail_page(tracks: &[Track], members: &[usize], is_liked: impl Fn(&str) -> bool) -> DetailPage {
    let refs: Vec<&Track> = members.iter().map(|&i| &tracks[i]).collect();
    let albums = album_index_groups(&refs)
        .into_iter()
        .map(|(key, ix)| {
            let lead = ix.iter().copied().find(|&j| refs[j].cover_path.is_some()).unwrap_or(ix[0]);
            DetailAlbum { key, lead: members[lead], ids: ix.iter().map(|&j| refs[j].id.clone()).collect() }
        })
        .collect();
    DetailPage {
        ids: refs.iter().map(|t| t.id.clone()).collect(),
        total_secs: refs.iter().map(|t| t.duration).sum(),
        any_liked: refs.iter().any(|t| is_liked(&t.id)),
        albums,
    }
}

impl OrbisApp {
    /// The page `page` ("artist:<key>", "genre:<name>") over the tracks at `members`; one page is cached at a time.
    pub fn detail_page(&self, page: &str, members: &[usize]) -> Rc<DetailPage> {
        let fp = crate::tracks::TracksViewState::tracks_fingerprint(&self.tracks, self.tracks_rev);
        let liked = self.liked_set();
        self.detail_page_cache
            .get((fp, page, members.len(), self.liked_rev, self.session.liked.len()), || build_detail_page(&self.tracks, members, |id| liked.contains(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(id: &str, album: &str, cover: bool) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            album: album.into(),
            artist: "A".into(),
            genre: "Jazz".into(),
            duration: 60.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: cover.then(|| "c.jpg".into()),
            audio_path: Default::default(),
        }
    }

    #[test]
    fn page_groups_members_into_albums_with_a_covered_lead() {
        let tracks = vec![tr("x", "Other", true), tr("1", "Dawn", false), tr("2", "Dawn", true), tr("3", "Dusk", false)];
        let page = build_detail_page(&tracks, &[1, 2, 3], |id| id == "3");
        assert_eq!(&*page.ids, ["1", "2", "3"]);
        assert_eq!(page.total_secs, 180.0);
        assert!(page.any_liked);
        assert_eq!(page.albums.len(), 2);
        // The lead is the album's first covered track, as a position in the whole library.
        assert_eq!((page.albums[0].lead, &*page.albums[0].ids), (2, &["1".to_string(), "2".to_string()][..]));
        assert_eq!(page.albums[1].lead, 3);
    }
}
