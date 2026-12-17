//! Keep active clips warm while bounding the cost of browsing colors and designs.
use gpui::RenderImage;
use std::{collections::HashMap, hash::Hash, sync::Arc};

struct Entry {
    image: Arc<RenderImage>,
    used: u64,
    size: usize,
}
pub(super) struct Clips<K> {
    entries: HashMap<K, Entry>,
    clock: u64,
    bytes: usize,
    limit: usize,
}
impl<K: Eq + Hash> Clips<K> {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            clock: 0,
            bytes: 0,
            limit,
        }
    }
    pub(super) fn get(&mut self, key: &K) -> Option<Arc<RenderImage>> {
        let entry = self.entries.get_mut(key)?;
        self.clock = self.clock.wrapping_add(1);
        entry.used = self.clock;
        Some(entry.image.clone())
    }
    pub(super) fn insert(&mut self, key: K, image: Arc<RenderImage>) {
        let size = (0..image.frame_count())
            .filter_map(|f| image.as_bytes(f))
            .map(<[u8]>::len)
            .sum::<usize>();
        if size > self.limit {
            return;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.bytes -= old.size;
            crate::thumb_cache::queue_gpu_drop(old.image);
        }
        while self.bytes + size > self.limit || self.entries.len() >= 192 {
            let Some(old) = self.entries.values().map(|e| e.used).min() else {
                break;
            };
            self.entries.retain(|_, e| {
                if e.used == old {
                    self.bytes -= e.size;
                    crate::thumb_cache::queue_gpu_drop(Arc::clone(&e.image));
                    false
                } else {
                    true
                }
            });
        }
        self.clock = self.clock.wrapping_add(1);
        self.entries.insert(
            key,
            Entry {
                image,
                size,
                used: self.clock,
            },
        );
        self.bytes += size;
    }
}
#[cfg(test)]
mod tests {
    use super::{Arc, Clips, RenderImage};
    fn frame() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::new(8, 8),
        )]))
    }
    #[test]
    fn changing_colors_does_not_purge_a_playing_clip() {
        let mut cache = Clips::new(512);
        cache.insert(0, frame());
        let active = cache.get(&0).unwrap();
        for i in 1..100 {
            assert!(Arc::ptr_eq(&cache.get(&0).unwrap(), &active));
            cache.insert(i, frame());
            assert_eq!(cache.bytes, 512);
        }
        assert!(cache.get(&98).is_none());
        assert!(cache.get(&99).is_some());
    }
}
