//! Bounded LRU downscaled thumbnail cache with automatic Metal/GPU texture eviction.
//!
//! Replaces raw `gpui::img(path)` on thumbnails/avatars so 4K/Retina screenshots (20–33 MB each
//! uncompressed in RAM + Metal atlas) are decoded & resized off-thread to tiny BGRA textures
//! (~150 KB each). Evicted textures are released across windows on the UI thread.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

use gpui::{
    AnyWindowHandle, Bounds, ImageCacheError, Img, Pixels, RenderImage, StatefulInteractiveElement,
    px,
};

const MAX_CACHE_ENTRIES: usize = 96;
const MAX_CACHE_BYTES: usize = 24 * 1024 * 1024;
// A single 4K RGBA source takes ~32 MiB before resizing. The LRU limit alone
// doesn't protect against opening a whole gallery of large files at once.
const MAX_DECODES: usize = 2;
const MAX_FAILED: usize = 256;
const RECHECK: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ThumbKey {
    path: Arc<Path>,
    max_dim: u32,
}

type FileStamp = (SystemTime, u64);

#[derive(Clone, Copy)]
struct Checked {
    at: Instant,
    stamp: Option<FileStamp>,
}

struct CachedThumb {
    image: Arc<RenderImage>,
    bytes: usize,
    used: u64,
    checked: Checked,
}

#[derive(Default)]
struct ThumbStore {
    entries: HashMap<ThumbKey, CachedThumb>,
    clock: u64,
    in_flight: HashSet<ThumbKey>,
    // A deferred window tries again at the next completion. Never queue every
    // file from a gallery the user may already have scrolled past.
    waiting: HashSet<AnyWindowHandle>,
    failed: HashMap<ThumbKey, Checked>,
    total_bytes: usize,
    pending_gpu_drops: Vec<Arc<RenderImage>>,
}

enum Current {
    Ready(Arc<RenderImage>),
    Failed,
    Pending,
}

struct Job {
    previous: Option<FileStamp>,
}

enum Loaded {
    Unchanged,
    Decoded(Arc<RenderImage>, usize),
    Failed,
}

impl Job {
    // Only called on the background executor. Even metadata on a cloud mount
    // can block the drawing thread. Unchanged files require no new texture.
    fn run(&self, key: &ThumbKey) -> (Loaded, Checked) {
        let stamp = std::fs::metadata(&key.path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        let result = if stamp.is_some() && stamp == self.previous {
            Loaded::Unchanged
        } else {
            match decode_downscaled_bgra(&key.path, key.max_dim) {
                Ok((image, bytes)) => Loaded::Decoded(image, bytes),
                Err(_) => Loaded::Failed,
            }
        };
        (
            result,
            Checked {
                at: Instant::now(),
                stamp,
            },
        )
    }
}

impl ThumbStore {
    // Only visible hits advance an access counter,
    // without walking a deque or allocating a new path on either pass.
    fn request(&mut self, key: &ThumbKey, now: Instant) -> (Current, Option<Job>) {
        let (current, checked) = if let Some(hit) = self.entries.get_mut(key) {
            self.clock = self.clock.wrapping_add(1);
            hit.used = self.clock;
            (Current::Ready(hit.image.clone()), Some(hit.checked))
        } else if let Some(failure) = self.failed.get(key) {
            (Current::Failed, Some(*failure))
        } else {
            (Current::Pending, None)
        };
        if checked.is_some_and(|c| now.saturating_duration_since(c.at) < RECHECK)
            || self.in_flight.len() >= MAX_DECODES
            || !self.in_flight.insert(key.clone())
        {
            return (current, None);
        }
        (
            current,
            Some(Job {
                previous: checked.and_then(|c| c.stamp),
            }),
        )
    }

    fn evict(&mut self, key: &ThumbKey) {
        if let Some(old) = self.entries.remove(key) {
            self.total_bytes -= old.bytes;
            self.pending_gpu_drops.push(old.image);
        }
    }

    // Return whether the requesting window actually needs a repaint.
    fn finish(&mut self, key: ThumbKey, loaded: Loaded, checked: Checked) -> bool {
        self.in_flight.remove(&key);
        match loaded {
            Loaded::Unchanged => {
                if let Some(hit) = self.entries.get_mut(&key) {
                    hit.checked = checked;
                }
                false
            }
            Loaded::Failed => {
                self.evict(&key);
                if self.failed.len() >= MAX_FAILED
                    && !self.failed.contains_key(&key)
                    && let Some((oldest, _)) = self.failed.iter().min_by_key(|(_, c)| c.at)
                {
                    self.failed.remove(&oldest.clone());
                }
                // A cloud file may become readable again with the same timestamp and
                // length. Only a successful decode can satisfy an unchanged check.
                self.failed.insert(key, Checked { stamp: None, ..checked }).is_none()
            }
            Loaded::Decoded(image, bytes) => {
                self.evict(&key);
                self.failed.remove(&key);
                // Even a square at the highest quantized size fits on its own.
                debug_assert!(bytes <= MAX_CACHE_BYTES);
                while self.entries.len() >= MAX_CACHE_ENTRIES
                    || self.total_bytes + bytes > MAX_CACHE_BYTES
                {
                    let Some((oldest, _)) = self.entries.iter().min_by_key(|(_, hit)| hit.used)
                    else {
                        break;
                    };
                    self.evict(&oldest.clone());
                }
                self.clock = self.clock.wrapping_add(1);
                self.total_bytes += bytes;
                self.entries.insert(
                    key,
                    CachedThumb {
                        image,
                        bytes,
                        used: self.clock,
                        checked,
                    },
                );
                true
            }
        }
    }
}

static THUMB_STORE: LazyLock<Mutex<ThumbStore>> =
    LazyLock::new(|| Mutex::new(ThumbStore::default()));

fn quantize_max_dim(px_target: u32) -> u32 {
    if px_target <= 96 {
        96
    } else if px_target <= 256 {
        256
    } else if px_target <= 384 {
        360
    } else {
        720
    }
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

/// Evicts least-recently-used thumbnails down to `max_bytes` when the window goes
/// inactive/backgrounded so RAM and GPU texture memory stay minimal while idle.
pub(crate) fn trim_idle_to(max_bytes: usize) {
    let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
    while st.total_bytes > max_bytes {
        let Some(oldest) = st
            .entries
            .iter()
            .min_by_key(|(_, v)| v.used)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        st.evict(&oldest);
    }
    if st.failed.len() > 64 {
        st.failed.clear();
        st.failed.shrink_to_fit();
    }
}

/// Returns unused heap / working-set pages back to the OS on idle transitions
/// (rate-limited to once per 30s so rapid window switching never causes page-fault churn).
pub(crate) fn trim_os_memory() {
    static LAST_TRIM: LazyLock<Mutex<Option<Instant>>> = LazyLock::new(|| Mutex::new(None));
    let Ok(mut guard) = LAST_TRIM.lock() else {
        return;
    };
    let now = Instant::now();
    if guard.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(30)) {
        return;
    }
    *guard = Some(now);
    drop(guard);

    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn SetProcessWorkingSetSize(
                h_process: *mut core::ffi::c_void,
                dw_min: usize,
                dw_max: usize,
            ) -> i32;
        }
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        unsafe {
            let _ = malloc_trim(0);
        }
    }
}

// Do not let offscreen rows evict visible thumbnails on every refresh. Allow
// a small margin for scroll and previews whose intrinsic size isn't known yet.
fn near_viewport(bounds: Bounds<Pixels>, clip: Bounds<Pixels>) -> bool {
    // An auto-height preview inside an overflow-hidden card can initially have
    // a zero-height clip as well. Permit this bootstrap, never a clipped row.
    let intrinsic = bounds.size.height == px(0.) && clip.size.height == px(0.);
    clip.size.width > px(0.)
        && (clip.size.height > px(0.) || intrinsic)
        && clip.dilate(px(32.)).intersects(&bounds)
}

/// Returns a GPUI `Img` backed by a bounded, off-thread downscaled thumbnail cache.
/// `logical_max_px` is the max display dimension in logical pixels (scaled by `window.scale_factor()`).
pub(crate) fn thumbnail_img(path: PathBuf, logical_max_px: f32) -> Img {
    let path: Arc<Path> = path.into();
    // GPUI queries the source in layout, before it knows the scroll clip, and
    // again in paint. Layout may use existing dimensions but never starts I/O.
    let visible = Rc::new(Cell::new(None));
    let paint_visible = visible.clone();
    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        if paint_visible.get() == Some(false) {
            return None;
        }
        let phys_target = (logical_max_px * window.scale_factor()).round().max(48.0) as u32;
        let key = ThumbKey {
            path: path.clone(),
            max_dim: quantize_max_dim(phys_target),
        };
        let handle = window.window_handle();
        let (current, job) = {
            let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
            if paint_visible.get().is_none() {
                return st.entries.get(&key).map(|entry| Ok(entry.image.clone()));
            }
            let (current, job) = st.request(&key, Instant::now());
            if job.is_none() && matches!(current, Current::Pending) {
                st.waiting.insert(handle);
            }
            (current, job)
        };
        if let Some(job) = job {
            cx.spawn(async move |cx| {
                let (key, loaded, checked) = cx
                    .background_executor()
                    .spawn(async move {
                        let (loaded, checked) = job.run(&key);
                        (key, loaded, checked)
                    })
                    .await;
                let (mut windows, drops) = {
                    let mut st = THUMB_STORE.lock().unwrap_or_else(|e| e.into_inner());
                    let changed = st.finish(key, loaded, checked);
                    let mut waiting = std::mem::take(&mut st.waiting);
                    if changed {
                        waiting.insert(handle);
                    }
                    (waiting, std::mem::take(&mut st.pending_gpu_drops))
                };
                if !drops.is_empty() {
                    cx.update(|app| {
                        for image in drops {
                            app.drop_image(image, None);
                        }
                    });
                }
                for win in windows.drain() {
                    let _ = win.update(cx, |_, window, _| window.refresh());
                }
            })
            .detach();
        }
        match current {
            Current::Ready(image) => Some(Ok(image)),
            Current::Failed => Some(Err(ImageCacheError::Other(Arc::new(anyhow::anyhow!(
                "thumbnail decode failed"
            ))))),
            Current::Pending => None,
        }
    })
    .on_prepaint(move |info, window, _| {
        visible.set(Some(near_viewport(
            info.bounds,
            window.content_mask().bounds,
        )));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: usize) -> ThumbKey {
        ThumbKey {
            path: PathBuf::from(format!("img_{n}.png")).into(),
            max_dim: 96,
        }
    }

    fn sample() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(vec![image::Frame::new(
            image::RgbaImage::new(8, 8),
        )]))
    }

    fn checked() -> Checked {
        Checked {
            at: Instant::now(),
            stamp: None,
        }
    }

    #[test]
    fn downscales_and_reloads_a_file_replaced_in_place() {
        let path =
            std::env::temp_dir().join(format!("cockpit_thumb_test_{}.png", std::process::id()));
        let mut store = ThumbStore::default();
        let k = ThumbKey {
            path: path.clone().into(),
            max_dim: 300,
        };
        let save = |w| {
            image::RgbaImage::from_pixel(w, 800, image::Rgba([20, 120, 220, 255]))
                .save(&path)
                .unwrap()
        };
        save(1200);
        let (current, job) = store.request(&k, Instant::now());
        assert!(matches!(current, Current::Pending));
        let (loaded, first) = job.unwrap().run(&k);
        assert!(store.finish(k.clone(), loaded, first));
        let original = store.entries[&k].image.clone();
        let size = original.size(0);
        assert!(size.width.0 <= 300 && size.height.0 <= 300);
        assert!(store.total_bytes <= 300 * 300 * 4);
        assert!(store.request(&k, first.at).1.is_none());

        let (current, job) = store.request(&k, first.at + RECHECK);
        assert!(matches!(current, Current::Ready(ref i) if Arc::ptr_eq(i, &original)));
        let (loaded, next) = job.unwrap().run(&k);
        assert!(matches!(loaded, Loaded::Unchanged));
        assert!(!store.finish(k.clone(), loaded, next));
        assert!(store.pending_gpu_drops.is_empty());

        save(40);
        let job = store.request(&k, next.at + RECHECK).1.unwrap();
        let (loaded, next) = job.run(&k);
        assert!(store.finish(k.clone(), loaded, next));
        assert!(!Arc::ptr_eq(&store.entries[&k].image, &original));
        assert!(Arc::ptr_eq(&store.pending_gpu_drops[0], &original));
        std::fs::remove_file(path).unwrap();
        let job = store.request(&k, next.at + RECHECK).1.unwrap();
        let (loaded, last) = job.run(&k);
        assert!(store.finish(k.clone(), loaded, last));
        assert!(store.entries.is_empty());
        assert_eq!(store.total_bytes, 0);
        assert!(matches!(
            store.request(&k, last.at),
            (Current::Failed, None)
        ));
    }

    #[test]
    fn bounds_entries_bytes_and_keeps_recent_hits() {
        let mut store = ThumbStore::default();
        let image = sample();
        for i in 0..MAX_CACHE_ENTRIES {
            store.finish(key(i), Loaded::Decoded(image.clone(), 256), checked());
        }
        store.request(&key(0), Instant::now());
        store.finish(
            key(MAX_CACHE_ENTRIES),
            Loaded::Decoded(image.clone(), 256),
            checked(),
        );
        assert_eq!(store.entries.len(), MAX_CACHE_ENTRIES);
        assert!(store.entries.contains_key(&key(0)));
        assert!(!store.entries.contains_key(&key(1)));
        assert_eq!(store.pending_gpu_drops.len(), 1);
        for i in 100..120 {
            store.finish(
                key(i),
                Loaded::Decoded(image.clone(), 720 * 720 * 4),
                checked(),
            );
            assert!(store.total_bytes <= MAX_CACHE_BYTES);
        }
        assert_eq!(store.entries.len(), MAX_CACHE_BYTES / (720 * 720 * 4));
        assert_eq!(
            store.total_bytes,
            store.entries.values().map(|t| t.bytes).sum::<usize>()
        );
    }

    #[test]
    fn only_clipped_in_rows_and_nearby_intrinsic_previews_are_loaded() {
        use gpui::{point, size};
        let clip = Bounds::new(point(px(20.), px(80.)), size(px(320.), px(300.)));
        let row = |i: usize| {
            Bounds::new(
                point(px(30.), px(80. + i as f32 * 124.)),
                size(px(118.), px(100.)),
            )
        };
        assert_eq!(
            (0..10_000).filter(|i| near_viewport(row(*i), clip)).count(),
            3
        );
        let preview = Bounds::new(clip.origin, size(px(320.), px(0.)));
        assert!(near_viewport(preview, clip));
        assert!(near_viewport(preview, preview));
        assert!(!near_viewport(row(0), preview));
    }

    #[test]
    fn burst_deduplicates_and_frees_slots_on_failure() {
        let mut store = ThumbStore::default();
        let now = Instant::now();
        for i in 0..10_000 {
            let k = key(i);
            assert_eq!(store.request(&k, now).1.is_some(), i < MAX_DECODES);
            assert!(store.request(&k, now).1.is_none());
        }
        assert_eq!(store.in_flight.len(), MAX_DECODES);
        let old = Checked { at: now, stamp: Some((SystemTime::UNIX_EPOCH, 512)) };
        store.finish(key(0), Loaded::Failed, old);
        assert!(store.failed[&key(0)].stamp.is_none());
        assert!(store.request(&key(0), old.at).1.is_none());
        assert!(store.request(&key(MAX_DECODES), old.at).1.is_some());
        assert_eq!(store.in_flight.len(), MAX_DECODES);
    }

    #[test]
    fn failures_are_bounded_and_recover_only_on_demand() {
        let mut store = ThumbStore::default();
        for i in 0..(MAX_FAILED * 2) {
            store.finish(key(i), Loaded::Failed, checked());
        }
        assert_eq!(store.failed.len(), MAX_FAILED);
        let k = key(MAX_FAILED * 2 - 1);
        let failed = store.failed[&k];
        for _ in 0..1000 {
            assert!(matches!(
                store.request(&k, failed.at),
                (Current::Failed, None)
            ));
        }
        assert!(store.request(&k, failed.at + RECHECK).1.is_some());
        assert!(store.request(&k, failed.at + RECHECK).1.is_none());
        assert!(!store.finish(k.clone(), Loaded::Failed, checked()));
        assert!(store.finish(k.clone(), Loaded::Decoded(sample(), 256), checked()));
        assert!(!store.failed.contains_key(&k));
        assert!(matches!(
            store.request(&k, Instant::now()),
            (Current::Ready(_), None)
        ));
    }
}
