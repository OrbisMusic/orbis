//! The open genre page's facts (size, cover, leading albums), read once per catalog change like the facets.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{GenreFacts, QueryRequest};

/// The last facts read, kept through a catalog change so nothing flashes; `epoch` moves with every change.
#[derive(Default)]
pub struct GenrePage {
    /// `(genre, albums asked, facts)`.
    value: Option<(String, usize, GenreFacts)>,
    epoch: u64,
    /// `(epoch, genre, albums)` of the last read sent; a failed read is not retried before the next change.
    asked: Option<(u64, String, usize)>,
}

impl GenrePage {
    pub(super) fn invalidate(&mut self) {
        self.epoch += 1;
    }

    /// The epoch to read at, unless this epoch's read of this genre was already sent.
    fn begin(&mut self, name: &str, albums: usize) -> Option<u64> {
        if self.asked.as_ref().is_some_and(|(e, n, a)| *e == self.epoch && n == name && *a == albums) {
            return None;
        }
        self.asked = Some((self.epoch, name.to_owned(), albums));
        Some(self.epoch)
    }

    /// Takes a read sent at `epoch`; true when what is shown changed.
    fn landed(&mut self, epoch: u64, name: &str, albums: usize, got: Option<GenreFacts>) -> bool {
        match got {
            Some(f) if epoch == self.epoch && self.value.as_ref().map(|(n, a, v)| (n.as_str(), *a, v)) != Some((name, albums, &f)) => {
                self.value = Some((name.to_owned(), albums, f));
                true
            }
            _ => false,
        }
    }
}

impl LibraryPages {
    /// The last facts read of genre `name`; `None` before the first answer (another genre's are not shown).
    pub fn genre_facts(&self, name: &str) -> Option<&GenreFacts> {
        self.genre_page.value.as_ref().filter(|(n, ..)| n == name).map(|(.., f)| f)
    }

    /// Reads the genre's facts if the catalog changed since the last read; call (via `after_render`) while it is shown.
    pub fn want_genre_facts(&mut self, name: &str, albums: usize, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.genre_page.begin(name, albums) else { return };
        let (queries, name) = (self.cache.queries.clone(), name.to_owned());
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::GenreFacts(name.clone(), albums, r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.genre_page.landed(epoch, &name, albums, got) {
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
    use super::GenrePage;
    use orbis_types::GenreFacts;

    fn of(tracks: u64) -> Option<GenreFacts> {
        Some(GenreFacts { tracks, ..Default::default() })
    }

    #[test]
    fn genre_facts_read_once_per_change_and_genre_and_drop_stale_answers() {
        let mut g = GenrePage::default();
        let first = g.begin("Jazz", 4).unwrap();
        assert_eq!(g.begin("Jazz", 4), None, "one read per catalog state");
        assert!(g.begin("Jazz", 3).is_some(), "another card count is another question");
        g.invalidate();
        assert!(!g.landed(first, "Jazz", 4, of(3)), "read before the change: dropped");
        let second = g.begin("Jazz", 4).unwrap();
        assert!(g.landed(second, "Jazz", 4, of(4)));
        assert!(!g.landed(second, "Jazz", 4, of(4)), "the same answer repaints nothing");
        g.invalidate();
        assert_eq!(g.value.as_ref().map(|v| v.2.tracks), Some(4), "kept through a change until the new answer");
    }
}
