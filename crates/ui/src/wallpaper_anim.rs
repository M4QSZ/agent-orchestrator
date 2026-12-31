//! Animated wallpaper engine (GIF + Video) for Cockpit Desktop (Windows, macOS, Linux).
//! Static images delegate directly to `crate::thumb_cache::thumbnail_img`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use gpui::{AnyWindowHandle, ImageCacheError, Img, RenderImage};
use image::AnimationDecoder;
use image::imageops::FilterType;

use crate::wallpaper_video::{ActiveVideoStream, VideoFrameSlot, spawn_video_stream};

const MAX_GIF_DIM: u32 = 1280;
const MAX_GIF_FRAMES: usize = 240;
const MAX_GIF_BYTES: usize = 48 * 1024 * 1024;
const MIN_FRAME_DELAY: Duration = Duration::from_millis(20);
const MAX_FRAME_DELAY: Duration = Duration::from_millis(2000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WallpaperMediaKind {
    StaticImage,
    AnimatedGif,
    Video,
}

pub(crate) fn classify_wallpaper(path: &Path) -> WallpaperMediaKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "gif" => WallpaperMediaKind::AnimatedGif,
        "mp4" | "webm" | "mov" | "mkv" | "m4v" | "avi" | "ogv" => WallpaperMediaKind::Video,
        _ => WallpaperMediaKind::StaticImage,
    }
}

pub(crate) fn is_animated_wallpaper(path: &Path) -> bool {
    !matches!(classify_wallpaper(path), WallpaperMediaKind::StaticImage)
}

struct AnimKey {
    path: PathBuf,
    revision: u64,
}

impl PartialEq for AnimKey {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && self.path == other.path
    }
}

enum PlaybackMode {
    Idle,
    Gif {
        frames: Vec<(Arc<RenderImage>, Duration)>,
        index: usize,
    },
    Video {
        _stream: ActiveVideoStream,
        slot: Arc<Mutex<VideoFrameSlot>>,
    },
}

struct AnimState {
    key: Option<AnimKey>,
    generation: u64,
    mode: PlaybackMode,
    error: Option<String>,
    pending_gpu_drops: Vec<Arc<RenderImage>>,
}

impl Default for AnimState {
    fn default() -> Self {
        Self {
            key: None,
            generation: 0,
            mode: PlaybackMode::Idle,
            error: None,
            pending_gpu_drops: Vec::new(),
        }
    }
}

impl AnimState {
    fn reset_mode(&mut self) {
        let old = std::mem::replace(&mut self.mode, PlaybackMode::Idle);
        match old {
            PlaybackMode::Idle => {}
            PlaybackMode::Gif { frames, .. } => {
                for (img, _) in frames {
                    self.pending_gpu_drops.push(img);
                }
            }
            PlaybackMode::Video { _stream, slot } => {
                _stream.stop();
                if let Ok(mut guard) = slot.lock() {
                    if let Some(cur) = guard.current.take() {
                        self.pending_gpu_drops.push(cur);
                    }
                    self.pending_gpu_drops.append(&mut guard.pending_drops);
                }
            }
        }
    }
}

static ANIM_STATE: LazyLock<Mutex<AnimState>> = LazyLock::new(|| Mutex::new(AnimState::default()));

/// Returns the last playback error (e.g. missing `ffmpeg` for video wallpapers), if any.
pub(crate) fn last_anim_error() -> Option<String> {
    let st = ANIM_STATE.lock().ok()?;
    if let Some(err) = &st.error {
        return Some(err.clone());
    }
    if let PlaybackMode::Video { slot, .. } = &st.mode
        && let Ok(v) = slot.lock()
    {
        return v.error.clone();
    }
    None
}

/// Stops any active animated wallpaper (kills `ffmpeg` stream, releases GIF frames).
pub(crate) fn stop_wallpaper_anim(cx: &mut gpui::App) {
    let drops = {
        let mut st = ANIM_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if st.key.is_none() && matches!(st.mode, PlaybackMode::Idle) {
            return;
        }
        st.key = None;
        st.error = None;
        st.generation = st.generation.wrapping_add(1);
        st.reset_mode();
        std::mem::take(&mut st.pending_gpu_drops)
    };
    for img in drops {
        cx.drop_image(img, None);
    }
}

/// Decodes an animated GIF into BGRA `RenderImage` frames with bounded memory.
pub(crate) fn decode_gif_frames(
    path: &Path,
    max_dim: u32,
) -> Result<Vec<(Arc<RenderImage>, Duration)>, String> {
    let file = File::open(path).map_err(|e| format!("open gif: {e}"))?;
    let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(file))
        .map_err(|e| format!("decode gif header: {e}"))?;
    let raw_frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|e| format!("decode gif frames: {e}"))?;

    let mut out = Vec::with_capacity(raw_frames.len().min(MAX_GIF_FRAMES));
    let mut total_bytes: usize = 0;

    for frame in raw_frames.into_iter().take(MAX_GIF_FRAMES) {
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = if den == 0 { 100 } else { (num / den).max(20) };
        let delay = Duration::from_millis(delay_ms as u64).clamp(MIN_FRAME_DELAY, MAX_FRAME_DELAY);

        let mut rgba = frame.into_buffer();
        let (w, h) = rgba.dimensions();
        if w > max_dim || h > max_dim {
            let scale = (max_dim as f32 / w.max(h) as f32).min(1.0);
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            rgba = image::imageops::resize(&rgba, nw, nh, FilterType::Triangle);
        }

        let bytes = rgba.as_raw().len();
        if !out.is_empty() && total_bytes.saturating_add(bytes) > MAX_GIF_BYTES {
            break;
        }
        total_bytes = total_bytes.saturating_add(bytes);

        for px in rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let img = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
        out.push((img, delay));
    }

    if out.is_empty() {
        return Err("gif has no frames".into());
    }
    Ok(out)
}

fn ensure_started(path: PathBuf, revision: u64, kind: WallpaperMediaKind, win: AnyWindowHandle, cx: &mut gpui::App) {
    let key = AnimKey {
        path: path.clone(),
        revision,
    };
    let (generation, drops, video_setup) = {
        let mut st = ANIM_STATE.lock().unwrap_or_else(|e| e.into_inner());
        if st.key.as_ref() == Some(&key) {
            return;
        }
        st.generation = st.generation.wrapping_add(1);
        let next_gen = st.generation;
        st.key = Some(key);
        st.error = None;
        st.reset_mode();

        let video_setup = if kind == WallpaperMediaKind::Video {
            let slot = Arc::new(Mutex::new(VideoFrameSlot::default()));
            let (tx, rx) = flume::bounded(1);
            let stream = spawn_video_stream(path.clone(), slot.clone(), tx);
            st.mode = PlaybackMode::Video {
                _stream: stream,
                slot: slot.clone(),
            };
            Some((slot, rx))
        } else {
            None
        };
        let drops = std::mem::take(&mut st.pending_gpu_drops);
        (next_gen, drops, video_setup)
    };

    for img in drops {
        cx.drop_image(img, None);
    }

    if let Some((slot, rx)) = video_setup {
        cx.spawn(async move |cx| {
            while rx.recv_async().await.is_ok() {
                let (still_active, frame_drops) = {
                    let st = ANIM_STATE.lock().unwrap_or_else(|e| e.into_inner());
                    if st.generation != generation {
                        break;
                    }
                    let drops = slot
                        .lock()
                        .map(|mut s| std::mem::take(&mut s.pending_drops))
                        .unwrap_or_default();
                    (true, drops)
                };
                if !still_active {
                    break;
                }
                if !frame_drops.is_empty() {
                    cx.update(|app| {
                        for img in frame_drops {
                            app.drop_image(img, None);
                        }
                    });
                }
                if win.update(cx, |_, window, _| window.refresh()).is_err() {
                    let _ = cx.update(|app| stop_wallpaper_anim(app));
                    break;
                }
            }
        })
        .detach();
        return;
    }

    // Animated GIF decode + frame timer
    cx.spawn(async move |cx| {
        let decoded = cx
            .background_executor()
            .spawn(async move { decode_gif_frames(&path, MAX_GIF_DIM) })
            .await;

        let initial_delay = {
            let mut st = ANIM_STATE.lock().unwrap_or_else(|e| e.into_inner());
            if st.generation != generation {
                return;
            }
            match decoded {
                Ok(frames) => {
                    let first_delay = frames.first().map(|(_, d)| *d).unwrap_or(MIN_FRAME_DELAY);
                    let multi = frames.len() > 1;
                    st.mode = PlaybackMode::Gif { frames, index: 0 };
                    multi.then_some(first_delay)
                }
                Err(err) => {
                    st.error = Some(err);
                    None
                }
            }
        };

        if win.update(cx, |_, window, _| window.refresh()).is_err() {
            return;
        }
        let Some(mut delay) = initial_delay else {
            return;
        };

        loop {
            cx.background_executor().timer(delay).await;
            let next = {
                let mut st = ANIM_STATE.lock().unwrap_or_else(|e| e.into_inner());
                if st.generation != generation {
                    break;
                }
                match &mut st.mode {
                    PlaybackMode::Gif { frames, index } if frames.len() > 1 => {
                        *index = (*index + 1) % frames.len();
                        Some(frames[*index].1)
                    }
                    _ => None,
                }
            };
            let Some(next_delay) = next else {
                break;
            };
            delay = next_delay;
            if win.update(cx, |_, window, _| window.refresh()).is_err() {
                let _ = cx.update(|app| stop_wallpaper_anim(app));
                break;
            }
        }
    })
    .detach();
}

/// Returns the current animated wallpaper frame if available.
pub(crate) fn current_anim_frame() -> Option<Arc<RenderImage>> {
    let st = ANIM_STATE.lock().ok()?;
    match &st.mode {
        PlaybackMode::Idle => None,
        PlaybackMode::Gif { frames, index } => frames.get(*index).map(|(img, _)| img.clone()),
        PlaybackMode::Video { slot, .. } => slot.lock().ok().and_then(|s| s.current.clone()),
    }
}

/// Renders a wallpaper (static photo, animated GIF, or looping video) as a GPUI `Img`.
pub(crate) fn wallpaper_img(path: PathBuf, revision: u64, logical_max_px: f32) -> Img {
    let kind = classify_wallpaper(&path);
    if kind == WallpaperMediaKind::StaticImage {
        return crate::thumb_cache::thumbnail_img(path, logical_max_px);
    }

    gpui::img(move |window: &mut gpui::Window, cx: &mut gpui::App| {
        ensure_started(path.clone(), revision, kind, window.window_handle(), cx);
        if let Some(frame) = current_anim_frame() {
            Some(Ok(frame))
        } else if let Some(err) = last_anim_error() {
            Some(Err(ImageCacheError::Other(Arc::new(anyhow::anyhow!(err)))))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_static_gif_and_video_extensions() {
        assert_eq!(classify_wallpaper(Path::new("bg.png")), WallpaperMediaKind::StaticImage);
        assert_eq!(classify_wallpaper(Path::new("bg.JPG")), WallpaperMediaKind::StaticImage);
        assert_eq!(classify_wallpaper(Path::new("bg.webp")), WallpaperMediaKind::StaticImage);
        assert_eq!(classify_wallpaper(Path::new("loop.gif")), WallpaperMediaKind::AnimatedGif);
        assert_eq!(classify_wallpaper(Path::new("loop.GIF")), WallpaperMediaKind::AnimatedGif);
        assert_eq!(classify_wallpaper(Path::new("clip.mp4")), WallpaperMediaKind::Video);
        assert_eq!(classify_wallpaper(Path::new("clip.WebM")), WallpaperMediaKind::Video);
        assert_eq!(classify_wallpaper(Path::new("clip.mov")), WallpaperMediaKind::Video);
        assert_eq!(classify_wallpaper(Path::new("clip.mkv")), WallpaperMediaKind::Video);
        assert!(is_animated_wallpaper(Path::new("clip.mp4")));
        assert!(is_animated_wallpaper(Path::new("a.gif")));
        assert!(!is_animated_wallpaper(Path::new("a.png")));
    }
}
