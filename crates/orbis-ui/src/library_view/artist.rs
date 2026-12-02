//! What the Artists page reads besides its grid and its tracks table: the open artist's page, the library's artist
//! count while the grid filters, and which of the artists a profile names the library has. Each is read once per
//! catalog change (`epoch`) and kept through a change until the new answer lands, so nothing flashes.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::QueryRequest;
use orbis_types::artist_view::ArtistDetail;
use std::collections::HashSet;

#[derive(Default)]
pub struct ArtistPage {
    epoch: u64,
    /// `(artist key, page)`; the page is `None` when the library has no such artist.
    detail: Option<(String, Option<ArtistDetail>)>,
    /// `(epoch, key)` of the last page read sent; a failed read is not retried before the next change.
    detail_asked: Option<(u64, String)>,
    total: Option<u64>,
    total_asked: Option<u64>,
    /// The artist keys of `named_asked` the library has.
    named: HashSet<String>,
    named_asked: Option<(u64, Vec<String>)>,
}

impl ArtistPage {
    /// Everything read is read again; true when something is shown (the owner repaints so `want_*` asks again).
    pub(super) fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        self.detail.is_some() || self.total.is_some()
    }

    fn begin_detail(&mut self, key: &str) -> Option<u64> {
        if self.detail_asked.as_ref().is_some_and(|(e, k)| *e == self.epoch && k == key) {
            return None;
        }
        self.detail_asked = Some((self.epoch, key.to_owned()));
        Some(self.epoch)
    }

    /// Takes a page read sent at `epoch`; true when what is shown changed.
    fn detail_landed(&mut self, epoch: u64, key: &str, got: Option<Option<ArtistDetail>>) -> bool {
        let Some(page) = got.filter(|_| epoch == self.epoch) else { return false };
        let changed = self.detail.as_ref().map(|(k, p)| (k.as_str(), p)) != Some((key, &page));
        self.detail = Some((key.to_owned(), page));
        changed
    }

    fn begin_total(&mut self) -> Option<u64> {
        (self.total_asked != Some(self.epoch)).then(|| {
            self.total_asked = Some(self.epoch);
            self.epoch
        })
    }

    fn total_landed(&mut self, epoch: u64, got: Option<u64>) -> bool {
        match got {
            Some(n) if epoch == self.epoch && self.total != Some(n) => {
                self.total = Some(n);
                true
            }
            _ => false,
        }
    }

    fn begin_named(&mut self, keys: &[String]) -> Option<u64> {
        if self.named_asked.as_ref().is_some_and(|(e, k)| *e == self.epoch && k == keys) {
            return None;
        }
        self.named_asked = Some((self.epoch, keys.to_vec()));
        Some(self.epoch)
    }

    fn named_landed(&mut self, epoch: u64, got: Option<Vec<String>>) -> bool {
        match got {
            Some(found) if epoch == self.epoch => {
                let found: HashSet<String> = found.into_iter().collect();
                std::mem::replace(&mut self.named, found) != self.named
            }
            _ => false,
        }
    }
}

impl LibraryPages {
    /// Artist `key`'s last page read: `Some(None)` once the library is known to have no such artist, `None` before the
    /// first answer (another artist's page is not shown).
    pub fn artist_detail(&self, key: &str) -> Option<Option<&ArtistDetail>> {
        self.artist_page.detail.as_ref().filter(|(k, _)| k == key).map(|(_, d)| d.as_ref())
    }

    /// Reads artist `key`'s page if the catalog changed since the last read; call (via `after_render`) while it is shown.
    pub fn want_artist_detail(&mut self, key: &str, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.artist_page.begin_detail(key) else { return };
        let (queries, key) = (self.cache.queries.clone(), key.to_owned());
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::ArtistDetail(key.clone(), r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.artist_page.detail_landed(epoch, &key, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    /// How many artists the library has (the grid's own total counts only the artists it keeps).
    pub fn artist_total(&self) -> Option<u64> {
        self.artist_page.total
    }

    /// Reads the artist count if the catalog changed since the last read; call (via `after_render`) while the grid filters.
    pub fn want_artist_total(&mut self, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.artist_page.begin_total() else { return };
        let queries = self.cache.queries.clone();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(QueryRequest::ArtistTotal).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.artist_page.total_landed(epoch, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    /// Whether the library has the artist `key`, among the keys last asked of `want_artists_named`.
    pub fn artist_named(&self, key: &str) -> bool {
        self.artist_page.named.contains(key)
    }

    /// Asks which of `keys` the library has (a profile's similar artists and lineup) unless that was asked this change.
    pub fn want_artists_named(&mut self, keys: Vec<String>, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.artist_page.begin_named(&keys) else { return };
        let queries = self.cache.queries.clone();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::ArtistsPresent(keys, r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.artist_page.named_landed(epoch, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::ArtistPage;

    #[test]
    fn each_read_goes_out_once_per_change_and_a_stale_answer_is_dropped() {
        let mut p = ArtistPage::default();
        let first = p.begin_detail("a").unwrap();
        assert_eq!(p.begin_detail("a"), None, "asked this epoch");
        assert!(p.begin_detail("b").is_some(), "another artist");
        p.invalidate();
        assert!(!p.detail_landed(first, "a", Some(None)), "read before the change: dropped");
        assert!(p.detail.is_none());
        let again = p.begin_detail("a").unwrap();
        assert!(p.detail_landed(again, "a", Some(None)), "a missing artist is an answer too");
        assert!(!p.detail_landed(again, "a", Some(None)), "the same answer repaints nothing");

        let keys = vec!["x".to_string(), "y".to_string()];
        let epoch = p.begin_named(&keys).unwrap();
        assert_eq!(p.begin_named(&keys), None);
        assert!(p.named_landed(epoch, Some(vec!["x".into()])));
        assert!(!p.named_landed(epoch, Some(vec!["x".into()])));
        assert!(!p.named_landed(epoch, None), "a failed read changes nothing");
    }
}
