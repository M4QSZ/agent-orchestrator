//! Smooth plush-vector pet art shared by desktop companions and assistant previews.
//! All legacy pixel-art / bitmap sprites have been retired.
#[path = "head.rs"]
mod head;
pub(crate) use head::{icon, tracking_with_pose};
#[path = "beta_gestures.rs"]
mod beta_gestures;
#[path = "beta_raster.rs"]
pub(crate) mod beta_raster;
#[path = "simple.rs"]
pub(crate) mod simple;
#[path = "picker.rs"]
mod picker;
pub(crate) use picker::picker;
use gpui::RenderImage;
use std::sync::Arc;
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
        "hop-sync-left" => "hop-sync",
        "curious-left" => "curious",
        other => other,
    }
}

pub(crate) fn orient(mut pixels: image::RgbaImage, pose: &str) -> image::RgbaImage {
    use image::imageops;
    if matches!(
        pose,
        "wall-left" | "walk-left" | "ceiling-right" | "greet-left" | "hop-sync-left" | "curious-left"
    ) {
        imageops::flip_horizontal_in_place(&mut pixels);
    }
    match pose {
        "wall-left" => imageops::rotate90(&pixels),
        "wall-right" => imageops::rotate270(&pixels),
        "ceiling" | "ceiling-right" => imageops::rotate180(&pixels),
        _ => pixels,
    }
}

#[path = "cache.rs"]
mod cache;

/// Supports all three vector companion styles:
/// Classic (`simple:`), Dark Glass + Neon (`glass:`), and Flat Geometric Glyph (`beta:`).
pub(crate) fn has_art(id: &str) -> bool {
    simple::Simple::parse(id).is_some() || beta_raster::BetaDesign::parse(id).is_some()
}

pub(in crate::app) fn clip(
    id: &str,
    action: &'static str,
    mono: bool,
    _large: bool,
) -> Option<Arc<RenderImage>> {
    cached_clip(id, action, mono, false)
}

pub(super) fn desktop_clip(id: &str, action: &'static str, mono: bool) -> Option<Arc<RenderImage>> {
    cached_clip(id, action, mono, true)
}

fn cached_clip(
    id: &str,
    action: &'static str,
    mono: bool,
    grounded: bool,
) -> Option<Arc<RenderImage>> {
    if let Some(beta) = beta_raster::BetaDesign::parse(id) {
        return Some(beta_raster::animation(beta, action, mono, grounded));
    }
    let pet = simple::Simple::parse(id).or_else(|| simple::Simple::migrate_legacy(id, 0))?;
    Some(simple::animation(pet, action, mono, grounded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_accepts_vector_designs_only_and_rejects_pixel_pets() {
        assert!(has_art("simple:11:3:00acfe"));
        assert!(has_art("simple:12:0:5984ff")); // Nimbus
        assert!(has_art("simple:13:2:ffcb43")); // Luma
        assert!(has_art("simple:14:0:15b7f5")); // Dew
        assert!(has_art("simple:15:1:f56ba8")); // Mochi
        assert!(has_art("glass:0:0:15bfa7"));
        assert!(has_art("beta:0:2:5984ff"));
        for id in ["", "unknown", "rana", "gato", "robot", "simple:16:0:00acfe", "glass:10:0:15bfa7", "beta:0:5:5984ff", "simple:11:3:bad", "\u{1f43e}"] {
            assert!(!has_art(id), "expected {id:?} to be rejected from catalog");
        }
    }

    #[test]
    fn beta_glass_and_flat_track_cursor_gaze_and_blink() {
        for id in [
            "glass:0:0:15bfa7",
            "glass:3:3:5984ff",
            "beta:0:0:f56ba8",
            "beta:0:3:15bfa7",
            "beta:5:3:ffcb43",
        ] {
            let left = clip(id, "look-3", false, false).unwrap();
            let right = clip(id, "look-5", false, false).unwrap();
            let up = clip(id, "look-1", false, false).unwrap();
            let down = clip(id, "look-7", false, false).unwrap();
            assert_eq!(left.frame_count(), 16);
            assert_ne!(left.as_bytes(0), right.as_bytes(0), "{id} eyes should follow cursor horizontally");
            assert_ne!(up.as_bytes(0), down.as_bytes(0), "{id} eyes should follow cursor vertically");
            assert_ne!(left.as_bytes(0), left.as_bytes(1), "{id} should blink");
            assert_ne!(left.as_bytes(10), left.as_bytes(0), "{id} should breathe smoothly");
        }
    }

    #[test]
    fn inactive_player_loops_and_freezes_for_reduced_motion() {
        for id in ["simple:4:1:f56ba8", "simple:12:0:5984ff", "simple:15:2:15bfa7"] {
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
        for id in ["simple:4:1:f56ba8", "simple:13:2:ffcb43"] {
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
            let clip = desktop_clip("simple:14:0:15b7f5", pose, false).unwrap();
            let side = 128;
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
    fn expressive_and_social_clips_render_distinct_animated_frames() {
        for id in ["simple:12:0:5984ff", "beta:0:0:15bfa7", "glass:0:0:5984ff"] {
            for pose in [
                "idle",
                "thinking",
                "permission",
                "error",
                "done",
                "pet",
                "eat",
                "sleep",
                "dizzy",
                "walk",
                "climb",
                "drag",
                "greet",
                "greet-left",
                "hop-sync",
                "hop-sync-left",
                "curious",
                "curious-left",
                "coding",
                "creative",
                "basic",
            ] {
                let pic = desktop_clip(id, pose, false).unwrap();
                assert!(pic.frame_count() >= 12, "{id}/{pose}");
                assert!(
                    (1..pic.frame_count()).any(|i| pic.as_bytes(i) != pic.as_bytes(0)),
                    "{id}/{pose} should animate across frames"
                );
            }
            assert_eq!(clip(id, "paused", false, false).unwrap().frame_count(), 1);
        }
    }

    #[test]
    fn flat_and_glass_roaming_clips_touch_supporting_surface_and_keep_hops() {
        for id in ["beta:0:0:15bfa7", "glass:0:0:5984ff"] {
            for (pose, edge) in ["walk", "wall-left", "wall-right", "ceiling"]
                .into_iter()
                .zip(0..)
            {
                let clip = desktop_clip(id, pose, false).unwrap();
                let side = 128;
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
                    "{id}/{pose}"
                );
            }
            // Grounded done hop should vary vertically across frames instead of pinning to bottom.
            let done = desktop_clip(id, "done", false).unwrap();
            let top_y = |frame: usize| {
                let data = done.as_bytes(frame).unwrap();
                (0..128)
                    .find(|&y| (0..128).any(|x| data[(y * 128 + x) * 4 + 3] > 0))
                    .unwrap_or(128)
            };
            assert!(
                (1..done.frame_count()).any(|i| top_y(i) != top_y(0)),
                "{id}/done should preserve vertical hop"
            );
        }
    }

    #[test]
    fn flat_and_glass_have_no_feet_on_walk_or_climb_while_keeping_hands() {
        for id in ["beta:0:0:15bfa7", "glass:0:0:5984ff"] {
            let design = beta_raster::BetaDesign::parse(id).unwrap();
            for pose in ["walk", "climb"] {
                let blank = tiny_skia::Pixmap::new(128, 128).unwrap();
                let out = beta_gestures::animate_and_decorate(design, pose, 4, 1, 12, blank);
                assert!(
                    out.data().iter().all(|&b| b == 0),
                    "{id}/{pose} must not paint feet"
                );
            }
            for pose in ["greet", "hop-sync", "thinking", "eat"] {
                let blank = tiny_skia::Pixmap::new(128, 128).unwrap();
                let out = beta_gestures::animate_and_decorate(design, pose, 4, 1, 16, blank);
                assert!(
                    out.data().iter().any(|&b| b != 0),
                    "{id}/{pose} should keep expressive hands/props"
                );
            }
        }
    }
}
