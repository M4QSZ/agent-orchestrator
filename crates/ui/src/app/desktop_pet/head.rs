//! The navigation glyph is static. Only the full pet in a chat or editor
//! listens for pointer movement, in window coordinates after layout.
use super::{clip, simple};
use crate::readability::ui_px;
use gpui::*;
use gpui_kit::component::ActiveTheme as _;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

// Keep the chosen hue on light surfaces, including the nearly white pearl.
fn icon_color(accent: u32, dark: bool) -> u32 {
    let [_, r, g, b] = accent.to_be_bytes().map(u32::from);
    let brightness = (54 * r + 183 * g + 19 * b) >> 8;
    if dark || brightness <= 144 {
        return accent;
    }
    let shade = |v: u32| (v * 144 / brightness) as u8;
    u32::from_be_bytes([0, shade(r), shade(g), shade(b)])
}

fn icon_image(id: &str, color: u32, pixels: u32) -> Arc<RenderImage> {
    type Glyphs = HashMap<(String, u32, u32), Arc<RenderImage>>;
    static CACHE: LazyLock<Mutex<Glyphs>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= 64 {
        for (_, old) in cache.drain() {
            crate::thumb_cache::queue_gpu_drop(old);
        }
    }
    cache
        .entry((id.into(), color, pixels))
        .or_insert_with(|| {
            // Downsample the coverage mask once at the display's native scale.
            // Sampling the 128px artwork directly skips strokes on small icons.
            let source = simple::glyph(Some(id), color);
            let mut image = image::imageops::resize(
                &source,
                pixels,
                pixels,
                image::imageops::FilterType::CatmullRom,
            );
            let [_, r, g, b] = color.to_be_bytes();
            for p in image.pixels_mut() {
                p.0[..3].copy_from_slice(&[b, g, r]);
            }
            Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
        })
        .clone()
}

pub(crate) fn icon(id: Option<&str>, accent: u32, side: f32) -> AnyElement {
    let id = id.unwrap_or_default().to_owned();
    canvas(
        move |_, w, cx| {
            let color = icon_color(accent, cx.theme().is_dark());
            let pixels = (side * w.scale_factor()).round().clamp(1., 128.) as u32;
            icon_image(&id, color, pixels)
        },
        |bounds, pic, w, _| {
            let _ = w.paint_image(bounds, bounds, Default::default(), 0., pic, 0, false);
        },
    )
    .size(ui_px(side))
    .flex_shrink_0()
    .into_any_element()
}

const LOOK: [&str; 9] = [
    "look-0", "look-1", "look-2", "look-3", "idle", "look-5", "look-6", "look-7", "look-8",
];
fn gaze(p: Point<Pixels>, center: Point<Pixels>) -> usize {
    let dx = (p.x - center.x).as_f32();
    let dy = (p.y - center.y).as_f32();
    let dead = (dx.abs().max(dy.abs()) * 0.4).max(6.);
    let axis = |v: f32| {
        if v < -dead {
            0
        } else if v > dead {
            2
        } else {
            1
        }
    };
    axis(dx) + 3 * axis(dy)
}

#[allow(dead_code)]
pub(crate) fn tracking(id: &str, mono: bool, side: f32) -> AnyElement {
    tracking_with_pose(id, None, mono, side)
}

/// Renders an animated vector pet that either displays a live expressive state
/// (e.g. `thinking`, `done`, `coding`, `creative`, `basic`) or smoothly tracks
/// the pointer with natural double-blinking when idle.
pub(crate) fn tracking_with_pose(
    id: &str,
    pose_override: Option<&'static str>,
    mono: bool,
    side: f32,
) -> AnyElement {
    let id = id.to_owned();
    canvas(
        move |bounds, w, cx| {
            let reduced = cx.reduce_motion();
            let looking = if reduced || pose_override.is_some() {
                4
            } else {
                gaze(w.mouse_position(), bounds.center())
            };
            let pose = if reduced {
                "paused"
            } else if let Some(active_pose) = pose_override {
                active_pose
            } else {
                LOOK[looking]
            };
            let mut body = clip(&id, pose, mono, true)
                .map(|pic| {
                    img(pic)
                        .id("tracking-pet-image")
                        .size(ui_px(side))
                        .into_any_element()
                })
                .unwrap_or_else(|| div().into_any_element());
            body.prepaint_as_root(
                bounds.origin,
                bounds.size.map(AvailableSpace::Definite),
                w,
                cx,
            );
            (body, looking)
        },
        move |bounds, (mut body, looking), w, cx| {
            body.paint(w, cx);
            if cx.reduce_motion() || pose_override.is_some() {
                return;
            }
            let center = bounds.center();
            let view = w.current_view();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && gaze(e.position, center) != looking {
                    cx.notify(view);
                }
            });
        },
    )
    .size(ui_px(side))
    .flex_shrink_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{LOOK, clip, gaze, icon_color, icon_image};
    use gpui::{point, px};

    #[test]
    fn sidebar_glyphs_are_static_at_native_scale_and_readable_on_light_surfaces() {
        assert_eq!(icon_color(0xe7eaf7, true), 0xe7eaf7);
        assert_ne!(icon_color(0xe7eaf7, false), 0xe7eaf7);
        assert_eq!(icon_color(0x5984ff, false), 0x5984ff);
        for side in [14, 18, 21, 28, 42] {
            let icon = icon_image("simple:12:0:f56ba8", 0xf56ba8, side);
            assert_eq!(icon.frame_count(), 1);
            let data = icon.as_bytes(0).unwrap();
            assert_eq!(data.len(), (side * side * 4) as usize);
            assert!(data.chunks_exact(4).any(|p| p[3] > 160));
            assert!(data.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 128));
        }
    }

    #[test]
    fn tracks_all_directions_and_centers_over_button() {
        let center = point(px(250.), px(50.));
        for index in 0..9 {
            let pos = point(
                px(150. + 100. * (index % 3) as f32),
                px(-50. + 100. * (index / 3) as f32),
            );
            assert_eq!(gaze(pos, center), index);
        }
        assert_eq!(gaze(point(px(1200.), px(90.)), center), 5);
    }

    #[test]
    fn full_vector_bodies_follow_and_double_blink() {
        for shape in [0, 4, 12, 13, 14, 15] {
            let id = format!("simple:{shape}:0:5984ff");
            for pose in LOOK {
                let pic = clip(&id, pose, false, false).unwrap();
                assert_eq!(pic.frame_count(), 6);
                assert_ne!(pic.as_bytes(0), pic.as_bytes(1), "{id}/{pose}");
                assert_ne!(pic.as_bytes(0), pic.as_bytes(3), "{id}/{pose}");
            }
            assert_ne!(
                clip(&id, LOOK[3], false, false).unwrap().as_bytes(0),
                clip(&id, LOOK[5], false, false).unwrap().as_bytes(0),
                "{id}"
            );
        }
    }
}
