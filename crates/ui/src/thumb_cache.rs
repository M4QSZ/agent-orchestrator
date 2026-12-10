//! Bounded LRU downscaled thumbnail cache with automatic Metal/GPU texture eviction.
//!
//! Replaces raw `gpui::img(path)` on thumbnails/avatars so 4K/Retina screenshots (20–33 MB each
//! uncompressed in RAM + Metal atlas) are decoded & resized off-thread to tiny BGRA textures
//! (~150 KB each) and evicted cleanly via `window.drop_image(...)` once out of the LRU window.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use gpui::{ImageCacheError, Img, RenderImage};

const MAX_CACHE_ENTRIES: usize = 24;
const MAX_CACHE_BYTES: usize = 6 * 1024 * 1024; // 6 MB hard pixel budget

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ThumbKey {
    path: PathBuf,
    max_dim: u32,
    mtime_secs: u64,
}

struct CachedThumb {
    image: Arc<RenderImage>,
    bytes: usize,
}

#[derive(Default)]
struct ThumbStore {
    entries: HashMap<ThumbKey, CachedThumb>,
    lru: VecDeque<ThumbKey>,
    in_flight: HashSet<ThumbKey>,
    failed: HashSet<ThumbKey>,
    total_bytes: usize,
    pending_gpu_drops: Vec<Arc<RenderImage>>,
}

impl ThumbStore {
    fn touch(&mut self, key: &ThumbKey) {
        if let Some(pos) = self.lru.iter().position(|k| k == key) {
            self.lru.remove(pos);
        }
        self.lru.push_back(key.clone());
    }

    fn insert(&mut self, key: ThumbKey, image: Arc<RenderImage>, bytes: usize) {
        self.in_flight.remove(&key);
        self.failed.remove(&key);
        if let Some(old) = self.entries.insert(key.clone(), CachedThumb { image, bytes }) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            self.pending_gpu_drops.push(old.image);
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.touch(&key);
        while self.entries.len() > MAX_CACHE_ENTRIES || self.total_bytes > MAX_CACHE_BYTES {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            if oldest == key && self.entries.len() == 1 {
                self.lru.push_front(oldest);
                break;
            }
            if let Some(evicted) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(evicted.bytes);
                self.pending_gpu_drops.push(evicted.image);
            }
        }
        if self.failed.len() > 64 {
            self.failed.clear();
        }
    }
}

static THUMB_STORE: LazyLock<Mutex<ThumbStore>> = LazyLock::new(|| Mutex::new(ThumbStore::default()));

fn quantize_max_dim(px_target: u32) -> u32 {
    if px_target <= 96 {
        96
    } else if px_target <= 360 {
        360
    } else {
        720
    }
}

fn file_mtime_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn decode_downscaled_bgra(path: &Path, max_dim: u32) -> Result<(Arc<RenderImage>, usize), String> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("format {}: {e}", path.display()))?;
    let mut img = reader
        .decode()
        .map_err(|e| format!("decode {}: {e}", path.display()))?;
    if img.width() > max_dim || img.height() > max_dim {
        img = img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle);
    }
    let mut rgba = img.into_rgba8();
    // GPUI RenderImage expects premultiplied/straight BGRA bytes on macOS/Windows/Linux.
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let bytes = rgba.len();
    let frame = image::Frame::new(rgba);
    Ok((Arc::new(RenderImage::new(vec![frame])), bytes))
}

/// Queues any standalone `RenderImage` (e.g. replaced CDP screencast frame) to be evicted
/// from GPUI's Metal/GPU atlas on the next paint via `drain_gpu_drops`.
pub(crate) fn queue_gpu_drop(img: Arc<RenderImage>) {
    let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
    st.pending_gpu_drops.push(img);
}

/// Decodes in-memory JPEG/PNG bytes into a downscaled BGRA `RenderImage` so streaming
/// previews (such as CDP screencast) never leak raw full-size textures into GPUI's atlas.
pub(crate) fn decode_bytes_downscaled_bgra(bytes: &[u8], max_dim: u32) -> Option<Arc<RenderImage>> {
    let mut img = image::load_from_memory(bytes).ok()?;
    if img.width() > max_dim || img.height() > max_dim {
        img = img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle);
    }
    let mut rgba = img.into_rgba8();
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}

/// Drops any evicted thumbnail textures from GPUI's Metal/GPU atlas.
pub(crate) fn drain_gpu_drops(window: &mut gpui::Window) {
    let drops = {
        let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
        if st.pending_gpu_drops.is_empty() {
            return;
        }
        std::mem::take(&mut st.pending_gpu_drops)
    };
    for img in drops {
        let _ = window.drop_image(img);
    }
}

/// Returns a GPUI `Img` backed by a bounded, off-thread downscaled thumbnail cache.
/// `logical_max_px` is the max display dimension in logical pixels (scaled by `window.scale_factor()`).
pub(crate) fn thumbnail_img(path: PathBuf, logical_max_px: f32) -> Img {
    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        drain_gpu_drops(window);
        let phys_target = (logical_max_px * window.scale_factor()).round().max(48.0) as u32;
        let max_dim = quantize_max_dim(phys_target);
        let key = ThumbKey {
            path: path.clone(),
            max_dim,
            mtime_secs: file_mtime_secs(&path),
        };

        let should_spawn = {
            let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(hit) = st.entries.get(&key).map(|e| e.image.clone()) {
                st.touch(&key);
                return Some(Ok(hit));
            }
            if st.failed.contains(&key) {
                return Some(Err(ImageCacheError::Other(Arc::new(anyhow::anyhow!(
                    "thumbnail decode failed"
                )))));
            }
            st.in_flight.insert(key.clone())
        };

        if should_spawn {
            let win_handle = window.window_handle();
            let bg_path = key.path.clone();
            let bg_key = key.clone();
            cx.spawn(async move |cx| {
                let decoded = cx
                    .background_executor()
                    .spawn(async move { decode_downscaled_bgra(&bg_path, max_dim) })
                    .await;
                {
                    let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
                    match decoded {
                        Ok((img, bytes)) => st.insert(bg_key, img, bytes),
                        Err(_) => {
                            st.in_flight.remove(&bg_key);
                            st.failed.insert(bg_key);
                        }
                    }
                }
                let _ = win_handle.update(cx, |_, window, _| {
                    window.refresh();
                });
            })
            .detach();
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscales_large_image_and_enforces_lru_cap() {
        let dir = std::env::temp_dir().join(format!("cockpit_thumb_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img_path = dir.join("big.png");
        let big = image::RgbaImage::from_pixel(1200, 800, image::Rgba([20, 120, 220, 255]));
        big.save(&img_path).unwrap();

        let (rendered, bytes) = decode_downscaled_bgra(&img_path, 300).unwrap();
        let size = rendered.size(0);
        assert!(size.width.0 <= 300 && size.height.0 <= 300);
        assert!(bytes <= 300 * 300 * 4);

        let mut store = ThumbStore::default();
        for i in 0..(MAX_CACHE_ENTRIES + 6) {
            let k = ThumbKey {
                path: PathBuf::from(format!("img_{i}.png")),
                max_dim: 96,
                mtime_secs: 1,
            };
            store.insert(k, rendered.clone(), 4096);
        }
        assert_eq!(store.entries.len(), MAX_CACHE_ENTRIES);
        assert_eq!(store.pending_gpu_drops.len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
