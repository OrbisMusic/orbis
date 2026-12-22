use gpui::RenderImage;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

/// Crops are held once in RAM (`RenderImage`) and once in the GPU atlas, so real cost is ~2x this.
const MAX_CROP_BYTES: usize = 32 * 1024 * 1024;
/// Count cap on top of the byte cap: many small crops must not pile up either (1M-track budget).
pub(super) const THUMB_TEXTURES: usize = 96;

/// One window's cover textures, bounded by count and bytes. GPUI keeps decoded sprites in the atlas
/// forever, and a cached view replays its old sprite without painting, so nothing is released inside
/// a frame: `insert` only reports that a release is due; after the window has repainted everything
/// (`mark`, refresh, `flush`), `flush` drops the over-cap entries that frame did not touch.
pub(super) struct Thumbs<K> {
    tick: u64,
    map: HashMap<K, (Arc<RenderImage>, u64)>,
    bytes: usize,
    /// Entries with a tick above this were painted since `mark`, so they are in use and kept.
    mark: u64,
    scheduled: bool,
}

impl<K> Default for Thumbs<K> {
    fn default() -> Self {
        Self { tick: 0, map: HashMap::new(), bytes: 0, mark: 0, scheduled: false }
    }
}

fn image_bytes(img: &RenderImage) -> usize {
    img.as_bytes(0).map_or(0, <[u8]>::len)
}

impl<K: Clone + Eq + Hash> Thumbs<K> {
    pub(super) fn get(&mut self, key: &K) -> Option<Arc<RenderImage>> {
        self.tick += 1;
        let (img, t) = self.map.get_mut(key)?;
        *t = self.tick;
        Some(Arc::clone(img))
    }

    /// True once per overflow: the caller must then run `mark` and `flush` (see `cache.rs`).
    pub(super) fn insert(&mut self, key: K, img: Arc<RenderImage>) -> bool {
        // Two places that show one drawing each made it; the first may be on screen already, so it stays.
        if self.map.contains_key(&key) {
            return false;
        }
        self.bytes += image_bytes(&img);
        self.tick += 1;
        self.map.insert(key, (img, self.tick));
        let due = self.over_cap() && !self.scheduled;
        self.scheduled |= due;
        due
    }

    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }

    fn over_cap(&self) -> bool {
        self.map.len() > THUMB_TEXTURES || self.bytes > MAX_CROP_BYTES
    }

    /// Everything painted up to now counts as possibly in use by a cached view.
    pub(super) fn mark(&mut self) {
        self.mark = self.tick;
    }

    /// Releases the oldest entries not painted since `mark` until under the cap, each exactly once.
    /// What is on screen is never released, so more than the cap visible at once all stay until a later insert.
    pub(super) fn flush(&mut self, mut release: impl FnMut(Arc<RenderImage>)) {
        self.scheduled = false;
        while self.over_cap() {
            let oldest = self.map.iter().filter(|(_, (_, t))| *t <= self.mark).min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone());
            let Some((old, _)) = oldest.and_then(|k| self.map.remove(&k)) else { break };
            self.bytes -= image_bytes(&old);
            release(old);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tex() -> Arc<RenderImage> {
        Arc::new(RenderImage::new([image::Frame::new(image::RgbaImage::new(2, 2))]))
    }

    fn filled(n: usize) -> Thumbs<usize> {
        let mut t = Thumbs::default();
        for i in 0..n {
            t.insert(i, tex());
        }
        t
    }

    #[test]
    fn thumbs_never_hold_more_than_cap_after_a_flush() {
        let mut t = filled(THUMB_TEXTURES + 40);
        t.mark();
        let mut released = 0;
        t.flush(|_| released += 1);
        assert_eq!((t.map.len(), released), (THUMB_TEXTURES, 40));
        assert_eq!(t.bytes, THUMB_TEXTURES * 16);
    }

    #[test]
    fn the_same_picture_twice_is_held_and_counted_once() {
        let (mut t, first) = (Thumbs::default(), tex());
        t.insert(0, first.clone());
        t.insert(0, tex());
        assert!(Arc::ptr_eq(&t.get(&0).unwrap(), &first));
        assert_eq!(t.bytes(), 16);
    }

    #[test]
    fn insert_asks_for_one_release_per_overflow() {
        let mut t = filled(THUMB_TEXTURES);
        assert!(t.insert(999, tex()));
        assert!(!t.insert(1000, tex()), "already scheduled");
        t.mark();
        t.flush(|_| {});
        assert!(t.insert(1001, tex()), "flush re-arms it");
    }

    #[test]
    fn evicted_thumb_is_dropped_once_and_a_touched_one_is_kept() {
        let mut t = filled(THUMB_TEXTURES + 1);
        let (zero, one) = (t.map[&0].0.clone(), t.map[&1].0.clone());
        t.mark();
        t.get(&0).unwrap(); // painted again in the refreshed frame
        let mut released = Vec::new();
        t.flush(|old| released.push(old));
        assert_eq!(released.len(), 1);
        assert!(Arc::ptr_eq(&released[0], &one) && !Arc::ptr_eq(&released[0], &zero));
        assert!(t.map.contains_key(&0) && !t.map.contains_key(&1));
        t.flush(|_| panic!("released twice"));
    }

    #[test]
    fn everything_painted_since_the_mark_stays_even_over_the_cap() {
        let mut t = filled(THUMB_TEXTURES + 5);
        t.mark();
        for i in 0..THUMB_TEXTURES + 5 {
            t.get(&i).unwrap();
        }
        t.flush(|_| panic!("a visible thumb was released"));
        assert_eq!(t.map.len(), THUMB_TEXTURES + 5);
    }
}
