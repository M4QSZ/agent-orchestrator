//! Pixel art shared by the desktop companion and the assistant preview.
#[path = "head.rs"]
mod head;
pub(crate) use head::{icon, tracking};
#[path = "simple.rs"]
pub(crate) mod simple;
#[path = "picker.rs"]
mod picker;
pub(crate) use picker::picker;
use gpui::RenderImage;
use std::time::{Duration, Instant};

// GPUI's img deliberately pauses on inactive windows. The floating pet is
// normally inactive, so derive its frame directly from elapsed clip time.
#[derive(Default)]
pub(crate) struct Playback {
    clip: Option<(Arc<RenderImage>, Instant)>,
    frame_ends: Vec<u128>,
    frame: usize,
    next: Duration,
}

impl Playback {
    pub(crate) fn show(&mut self, pic: &Arc<RenderImage>, reduced: bool) -> usize {
        if reduced || pic.frame_count() < 2 {
            self.clip = None;
            self.frame = 0;
        } else if self.clip.as_ref().is_none_or(|(old, _)| old.id != pic.id) {
            // Frame lengths are immutable. Share the same boundaries between
            // display refreshes, even while the app is in the background.
            self.frame_ends.clear();
            let mut end = 0;
            for i in 0..pic.frame_count() {
                end += Duration::from(pic.delay(i)).as_millis().max(1);
                self.frame_ends.push(end);
            }
            self.clip = Some((pic.clone(), Instant::now()));
            self.frame = 0;
            self.next = Duration::from_millis(self.frame_ends[0] as u64);
        } else {
            self.tick();
        }
        self.frame
    }

    pub(crate) fn tick(&mut self) -> bool {
        // Most movement ticks, including the long open-eyed hold, reuse the
        // current frame. Look up a new index only after crossing its boundary.
        if self.frame_delay() != Some(Duration::ZERO) {
            return false;
        }
        let Some((_, start)) = &self.clip else { return false };
        let elapsed = start.elapsed().as_millis();
        let phase = elapsed % self.frame_ends.last().unwrap();
        let frame = self.frame_ends.partition_point(|end| *end <= phase);
        self.next = Duration::from_millis((elapsed - phase + self.frame_ends[frame]) as u64);
        std::mem::replace(&mut self.frame, frame) != frame
    }

    /// A stationary pet only needs a repaint at an actual frame boundary.
    pub(crate) fn frame_delay(&self) -> Option<Duration> {
        self.clip.as_ref().map(|(_, start)| self.next.saturating_sub(start.elapsed()))
    }
}

fn canonical_action(action: &'static str) -> &'static str {
    match action {
        "wall-left" | "wall-right" => "climb",
        "ceiling" | "ceiling-right" | "walk-left" => "walk",
        "greet-left" => "greet",
        other => other,
    }
}

pub(crate) fn orient(mut pixels: image::RgbaImage, pose: &str) -> image::RgbaImage {
    use image::imageops;
    if matches!(pose, "wall-left" | "walk-left" | "ceiling-right" | "greet-left") {
        imageops::flip_horizontal_in_place(&mut pixels);
    }
    match pose {
        "wall-left" => imageops::rotate90(&pixels),
        "wall-right" => imageops::rotate270(&pixels),
        "ceiling" | "ceiling-right" => imageops::rotate180(&pixels),
        _ => pixels,
    }
}

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub(super) static META: LazyLock<serde_json::Value> = LazyLock::new(|| {
    let mut meta: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/pets/pets.json"
    )))
    .unwrap();
    if let Some(effects) = ART["effects"].as_array() {
        meta["states"].as_array_mut().unwrap().extend(effects.iter().cloned());
    }
    meta
});

pub(super) static ART: LazyLock<serde_json::Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/pets/v4.json"
    )))
    .unwrap()
});

pub(super) fn decode(value: &serde_json::Value) -> Option<image::RgbaImage> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(value.as_str()?)
        .ok()?;
    Some(image::load_from_memory(&bytes).ok()?.into_rgba8())
}

static SCENES: LazyLock<Vec<image::RgbaImage>> = LazyLock::new(|| {
    ART["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| decode(value).unwrap())
        .collect()
});

#[path = "cache.rs"]
mod cache;
type Clips = cache::Clips<(String, &'static str, bool, bool, bool)>;

// Only offer designs the renderer understands. Older profiles may instead
// contain a text avatar. Preview the assistant glyph without rewriting the ID.
pub(crate) fn has_art(id: &str) -> bool {
    simple::Simple::parse(id).is_some() || ART["pets"][id]["atlas"].is_string()
}

pub(super) fn clip(
    id: &str,
    action: &'static str,
    mono: bool,
    large: bool,
) -> Option<Arc<RenderImage>> {
    cached_clip(id, action, mono, large, false)
}

pub(super) fn desktop_clip(id: &str, action: &'static str, mono: bool) -> Option<Arc<RenderImage>> {
    cached_clip(id, action, mono, true, true)
}

fn cached_clip(
    id: &str,
    action: &'static str,
    mono: bool,
    large: bool,
    grounded: bool,
) -> Option<Arc<RenderImage>> {
    if let Some(pet) = simple::Simple::parse(id) {
        return Some(simple::animation(pet, action, mono, grounded));
    }
    static CACHE: LazyLock<Mutex<Clips>> = LazyLock::new(|| Mutex::new(Clips::new(48 << 20)));
    let mut cache = CACHE.lock().ok()?;
    let key = (id.to_owned(), action, mono, large, grounded);
    if let Some(image) = cache.get(&key) {
        return Some(image);
    }
    let art = &ART["pets"][id];
    // Reuse the decoded atlas across poses and across instances of one species,
    // while capping retained atlases so browsing all pets never bloats RAM.
    const MAX_CACHED_SHEETS: usize = 8;
    struct SheetCache {
        clock: u64,
        entries: HashMap<String, (u64, Arc<image::RgbaImage>)>,
    }
    static SHEETS: LazyLock<Mutex<SheetCache>> = LazyLock::new(|| {
        Mutex::new(SheetCache {
            clock: 0,
            entries: HashMap::new(),
        })
    });
    let mut guard = SHEETS.lock().ok()?;
    let sheets = &mut *guard;
    let sheet = if let Some((used, sheet)) = sheets.entries.get_mut(id) {
        sheets.clock = sheets.clock.wrapping_add(1);
        *used = sheets.clock;
        sheet.clone()
    } else {
        let sheet = Arc::new(decode(&art["atlas"])?);
        if sheets.entries.len() >= MAX_CACHED_SHEETS
            && let Some(oldest_key) = sheets
                .entries
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(k, _)| k.clone())
        {
            sheets.entries.remove(&oldest_key);
        }
        sheets.clock = sheets.clock.wrapping_add(1);
        let stamp = sheets.clock;
        sheets.entries.insert(id.to_owned(), (stamp, sheet.clone()));
        sheet
    };
    drop(guard);
    let surface = action;
    let action = canonical_action(action);
    let gaze = action
        .strip_prefix("look-")
        .and_then(|n| n.parse::<usize>().ok());
    let frozen = action == "paused";
    let portrait = action == "portrait";
    let action = if portrait || gaze.is_some() || frozen {
        "idle"
    } else {
        action
    };
    let (row, spec) = META["states"]
        .as_array()?
        .iter()
        .enumerate()
        .find(|(_, item)| item["id"] == action)?;
    let row = gaze.map_or(row, |index| {
        META["states"].as_array().unwrap().len() + index
    });
    let pet = META["pets"]
        .as_array()?
        .iter()
        .find(|item| item["id"] == id)?;
    let tempo = pet["motion"]["tempo"].as_f64()?;
    let frame_ms = if matches!(action, "walk" | "climb") { 105. } else { spec["ms"].as_f64()? } * tempo;
    let side = META["frame"].as_u64()? as u32;
    let mut frames = Vec::new();
    let count = if frozen {
        1
    } else {
        spec["frames"].as_u64()? as u32
    };
    // Shift the entire clip together so animated feet retain their stride.
    // Only the roaming pet touches an edge. Sidebar portraits stay centered.
    let inset = if grounded {
        (0..side)
            .find(|gap| {
                (0..side * count)
                    .any(|x| sheet.get_pixel(x, (row as u32 + 1) * side - 1 - gap)[3] != 0)
            })
            .unwrap_or(0)
    } else {
        0
    };
    for col in 0..count {
        let mut pixels =
            image::imageops::crop_imm(&*sheet, col * side, row as u32 * side, side, side).to_image();
        if inset > 0 {
            let mut aligned = image::RgbaImage::new(side, side);
            image::imageops::overlay(&mut aligned, &pixels, 0, inset.into());
            pixels = aligned;
        }
        pixels = orient(pixels, surface);
        for pixel in pixels.pixels_mut() {
            if mono {
                let gray = ((54 * pixel[0] as u32 + 183 * pixel[1] as u32 + 19 * pixel[2] as u32)
                    >> 8) as u8;
                pixel.0[..3].fill(gray);
            } else {
                pixel.0.swap(0, 2);
            }
        }
        if portrait {
            // Fade the landscape (never the sprite) into either light or dark glass.
            let mut scene = SCENES.get(art["scene"].as_u64()? as usize)?.clone();
            for (x, y, pixel) in scene.enumerate_pixels_mut() {
                if mono {
                    let gray = ((54 * pixel[0] as u32
                        + 183 * pixel[1] as u32
                        + 19 * pixel[2] as u32)
                        >> 8) as u8;
                    pixel.0[..3].fill(gray);
                } else {
                    pixel.0.swap(0, 2);
                }
                let edge = (x.min(119_u32.saturating_sub(y)).min(y) as f32 / 13.).min(1.);
                let fade = ((143 - x) as f32 / 64.).min(1.);
                let a = edge * fade;
                pixel[3] = (241. * a * a * (3. - 2. * a)) as u8;
            }
            let sprite =
                image::imageops::resize(&pixels, 96, 96, image::imageops::FilterType::Nearest);
            image::imageops::overlay(&mut scene, &sprite, 14, 12);
            pixels = scene;
        } else if large {
            // Pre-scale oversized sprites on the pixel grid before GPUI's linear sampling.
            pixels = image::imageops::resize(
                &pixels,
                side * 4,
                side * 4,
                image::imageops::FilterType::Nearest,
            );
        }
        // A short blink after a long open-eyed hold, including the tiny sidebar avatar.
        let ms = match (action, col) {
            ("idle", 0) => 1850.,
            ("idle", 3) => 100.,
            ("done", 9) => 2000.,
            _ => frame_ms,
        };
        let delay = image::Delay::from_numer_denom_ms(ms.round() as u32, 1);
        frames.push(image::Frame::from_parts(pixels, 0, 0, delay));
    }
    let image = Arc::new(RenderImage::new(frames));
    cache.insert(key, image.clone());
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_accepts_saved_designs_and_atlas_characters_only() {
        assert!(has_art("simple:11:3:00acfe"));
        assert!(has_art("rana"));
        for id in ["", "unknown", "simple:11:3:bad", "\u{1f43e}"] {
            assert!(!has_art(id));
        }
    }
    #[test]
    fn inactive_player_loops_and_freezes_for_reduced_motion() {
        for id in ["rana", "simple:4:1:f56ba8"] {
            let clip = desktop_clip(id, "walk", false).unwrap();
            let mut clock = Playback::default();
            assert_eq!(clock.show(&clip, false), 0);
            clock.clip.as_mut().unwrap().1 -= Duration::from(clip.delay(0));
            assert!(clock.tick());
            assert_eq!(clock.frame, 1);
            assert_eq!(clock.show(&clip, true), 0);
            assert!(!clock.tick());
            assert_eq!(clock.frame_delay(), None);
        }
    }

    #[test]
    fn stationary_playback_waits_for_the_next_visible_change() {
        for id in ["rana", "simple:4:1:f56ba8"] {
            let idle = desktop_clip(id, "idle", false).unwrap();
            let paused = desktop_clip(id, "paused", false).unwrap();
            let mut clock = Playback::default();
            assert_eq!(clock.frame_delay(), None);
            clock.show(&idle, false);
            assert!(clock.frame_delay().unwrap() > Duration::from_secs(1));
            clock.show(&paused, false);
            assert_eq!(clock.frame_delay(), None);
            clock.show(&idle, true);
            assert_eq!(clock.frame_delay(), None);
        }
    }
    #[test]
    fn roaming_clips_touch_their_supporting_surface() {
        for (pose, edge) in ["walk", "wall-left", "wall-right", "ceiling"]
            .into_iter()
            .zip(0..)
        {
            let clip = desktop_clip("rana", pose, false).unwrap();
            let side = 192;
            assert!(
                (0..clip.frame_count()).any(|i| {
                    let data = clip.as_bytes(i).unwrap();
                    (0..side).any(|p| {
                        let index = match edge {
                            0 => (side - 1) * side + p,
                            1 => p * side,
                            2 => (p + 1) * side - 1,
                            _ => p,
                        };
                        data[index * 4 + 3] > 0
                    })
                }),
                "{pose}"
            );
        }
    }
    #[test]
    fn portrait_edges_fade_without_fading_the_sprite() {
        let pic = clip("rana", "portrait", false, false).unwrap();
        let pixels = pic.as_bytes(0).unwrap();
        assert_eq!(pixels.len(), 144 * 120 * 4);
        let alpha = |x: usize, y: usize| pixels[(y * 144 + x) * 4 + 3];
        for y in 0..120 {
            assert_eq!(alpha(0, y) + alpha(143, y), 0);
        }
        for x in 0..144 {
            assert_eq!(alpha(x, 0) + alpha(x, 119), 0);
        }
        assert_eq!(alpha(62, 60), 255);
    }
    #[test]
    fn all_characters_have_visible_actions_and_directional_eyes() {
        for (id, art) in ART["pets"].as_object().unwrap() {
            let sheet = decode(&art["atlas"]).unwrap();
            let tile = |row, column| {
                image::imageops::crop_imm(&sheet, column * 48u32, row * 48u32, 48, 48).to_image()
            };
            for (row, spec) in META["states"].as_array().unwrap().iter().enumerate() {
                for col in 0..spec["frames"].as_u64().unwrap() as u32 {
                    assert!(
                        tile(row as u32, col).pixels().filter(|p| p[3] > 0).count() > 100,
                        "{id} {row} {col}"
                    );
                }
            }
            let gaze = META["states"].as_array().unwrap().len() as u32;
            assert_ne!(tile(gaze+3, 0), tile(gaze+5, 0), "{id}");
            assert_eq!(clip(id, "paused", false, false).unwrap().frame_count(), 1);
        }
    }
}
