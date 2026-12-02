use super::cache::evict_oldest;
use gpui::RenderImage;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

/// Crops are held once in RAM (`RenderImage`) and once in the GPU atlas, so real cost is ~2x this.
const MAX_CROP_BYTES: usize = 64 * 1024 * 1024;
/// Count cap on top of the byte cap: many small crops must not pile up either (1M-track budget).
pub(super) const THUMB_TEXTURES: usize = 160;

/// LRU of cover textures bounded by count and bytes; evicted ones go to the caller's `release`
/// (the window's `drop_image`), since GPUI keeps decoded sprites forever otherwise.
pub(super) struct Thumbs<K> {
    tick: u64,
    map: HashMap<K, (Arc<RenderImage>, u64)>,
    bytes: usize,
}

impl<K> Default for Thumbs<K> {
    fn default() -> Self {
        Self { tick: 0, map: HashMap::new(), bytes: 0 }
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

    pub(super) fn insert(&mut self, key: K, img: Arc<RenderImage>, mut release: impl FnMut(Arc<RenderImage>)) {
        let size = image_bytes(&img);
        while self.map.len() >= THUMB_TEXTURES || self.bytes + size > MAX_CROP_BYTES {
            // cap 0 = always evict the oldest; None once the map is empty.
            let Some(old) = evict_oldest(&mut self.map, 0) else { break };
            self.bytes -= image_bytes(&old);
            release(old);
        }
        self.bytes += size;
        self.tick += 1;
        self.map.insert(key, (img, self.tick));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tex() -> Arc<RenderImage> {
        Arc::new(RenderImage::new([image::Frame::new(image::RgbaImage::new(2, 2))]))
    }

    #[test]
    fn thumbs_never_hold_more_than_160() {
        let mut t = Thumbs::default();
        for i in 0..THUMB_TEXTURES + 40 {
            t.insert(i, tex(), |_| {});
            assert!(t.map.len() <= THUMB_TEXTURES);
        }
        assert_eq!(t.map.len(), THUMB_TEXTURES);
    }

    #[test]
    fn evicted_thumb_is_dropped() {
        let mut t = Thumbs::default();
        let mut released = Vec::new();
        for i in 0..THUMB_TEXTURES {
            t.insert(i, tex(), |_| {});
        }
        t.get(&0).unwrap(); // 0 is now freshest; 1 is the oldest
        let first = t.map[&1].0.clone();
        t.insert(THUMB_TEXTURES, tex(), |old| released.push(old));
        assert_eq!(released.len(), 1);
        assert!(Arc::ptr_eq(&released[0], &first));
        assert!(t.get(&1).is_none() && t.get(&0).is_some());
        assert_eq!(t.bytes, THUMB_TEXTURES * 16);
    }
}
