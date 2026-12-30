//! The navigation glyph is static. Only the full pet in a chat or editor
//! listens for pointer movement, in window coordinates after layout.
use super::{Playback, beta_raster, clip, simple};
use crate::readability::ui_px;
use gpui::*;
use gpui_kit::component::ActiveTheme as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
struct PetHeadSpec {
    id: String,
    pose_override: Option<&'static str>,
    mono: bool,
    side: f32,
}

struct IsolatedPetHeadView {
    spec: Rc<RefCell<PetHeadSpec>>,
    playback: Playback,
    last_clip_key: String,
    looking: usize,
    wake: Option<(Instant, Task<()>)>,
}

impl Render for IsolatedPetHeadView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow().clone();
        let reduced = cx.reduce_motion();
        let allow_tracking = spec.pose_override.is_none_or(is_ambient_preset_pose);
        let looking = if reduced || !allow_tracking {
            4
        } else {
            self.looking
        };
        let pose = if reduced {
            "paused"
        } else if let Some(active_pose) = spec.pose_override {
            if is_ambient_preset_pose(active_pose) && looking != 4 {
                LOOK[looking]
            } else {
                active_pose
            }
        } else {
            LOOK[looking]
        };
        let paused = reduced || !window.is_window_active() || crate::tray::is_hidden_in_tray();
        let clip_key = format!("{}:{pose}:{}", spec.id, spec.mono);
        if self.last_clip_key != clip_key {
            self.last_clip_key = clip_key;
            self.playback = Playback::default();
            self.wake = None;
        }
        let pic_frame = clip(&spec.id, pose, spec.mono, true).map(|pic| {
            let frame = self.playback.show(&pic, paused);
            if !paused && pic.frame_count() > 1 {
                let delay = self
                    .playback
                    .frame_delay()
                    .map(|d| d.saturating_add(Duration::from_millis(1)))
                    .unwrap_or(Duration::from_millis(120))
                    .max(Duration::from_millis(16));
                let now = Instant::now();
                let due = now + delay;
                let keep_existing = self
                    .wake
                    .as_ref()
                    .is_some_and(|(at, _)| *at > now && *at <= due + Duration::from_millis(2));
                if !keep_existing {
                    self.wake = Some((
                        due,
                        cx.spawn(async move |weak, cx| {
                            cx.background_executor().timer(delay).await;
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }),
                    ));
                }
            } else {
                self.wake = None;
            }
            (pic, frame)
        });
        let weak_self = cx.weak_entity();
        canvas(
            move |_bounds, _, _| (),
            move |bounds, (), w, cx| {
                if let Some((pic, frame)) = &pic_frame {
                    let _ = w.paint_image(bounds, bounds, Default::default(), 0., pic.clone(), *frame, false);
                }
                if cx.reduce_motion() || !allow_tracking {
                    return;
                }
                let center = bounds.center();
                let weak = weak_self.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let next = gaze(e.position, center);
                        if next != looking {
                            let _ = weak.update(cx, |this, cx| {
                                if this.looking != next {
                                    this.looking = next;
                                    cx.notify();
                                }
                            });
                        }
                    }
                });
            },
        )
        .size(ui_px(spec.side))
        .flex_shrink_0()
    }
}

struct PetHeadSlot {
    entity: Entity<IsolatedPetHeadView>,
    spec: Rc<RefCell<PetHeadSpec>>,
}

struct IsolatedPetHeadElement {
    id: ElementId,
    spec: PetHeadSpec,
}

impl IntoElement for IsolatedPetHeadElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for IsolatedPetHeadElement {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let next_spec = self.spec.clone();
        window.with_element_state::<PetHeadSlot, _>(global_id.unwrap(), |existing, window| {
            let slot = match existing {
                Some(slot) => {
                    let changed = {
                        let mut cur = slot.spec.borrow_mut();
                        if *cur != next_spec {
                            *cur = next_spec;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        slot.entity.update(cx, |_, cx| cx.notify());
                    }
                    slot
                }
                None => {
                    let shared = Rc::new(RefCell::new(next_spec));
                    let shared_for_view = shared.clone();
                    let entity = cx.new(|cx| {
                        cx.observe_window_activation(window, |_, _, cx| cx.notify())
                            .detach();
                        IsolatedPetHeadView {
                            spec: shared_for_view,
                            playback: Playback::default(),
                            last_clip_key: String::new(),
                            looking: 4,
                            wake: None,
                        }
                    });
                    PetHeadSlot {
                        entity,
                        spec: shared,
                    }
                }
            };
            let mut child = slot.entity.clone().into_any_element();
            let layout_id = child.request_layout(window, cx);
            ((layout_id, child), slot)
        })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.paint(window, cx);
    }
}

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
            let beta = beta_raster::BetaDesign::parse(id).or_else(|| {
                simple::Simple::parse(id)
                    .is_none()
                    .then(|| beta_raster::BetaDesign::fallback_flat(id, color))
            });
            let source = match beta {
                Some(design) => beta_raster::glyph(design, color),
                None => simple::glyph(Some(id), color),
            };
            let mut image = image::imageops::resize(
                &source,
                pixels,
                pixels,
                image::imageops::FilterType::CatmullRom,
            );
            if beta.is_some() {
                for p in image.pixels_mut() {
                    p.0.swap(0, 2);
                }
            } else {
                let [_, r, g, b] = color.to_be_bytes();
                for p in image.pixels_mut() {
                    p.0[..3].copy_from_slice(&[b, g, r]);
                }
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

fn is_ambient_preset_pose(pose: &str) -> bool {
    matches!(pose, "coding" | "creative" | "basic")
}

/// Renders an animated vector pet that either displays a live expressive state
/// (e.g. `thinking`, `done`, `coding`, `creative`, `basic`) or smoothly tracks
/// the pointer with natural double-blinking when idle. Runs inside an isolated
/// `Entity<IsolatedPetHeadView>` so frame ticks and gaze changes never dirty
/// `AgentCockpitApp` or sibling retained panels.
pub(crate) fn tracking_with_pose(
    id: &str,
    pose_override: Option<&'static str>,
    mono: bool,
    side: f32,
) -> AnyElement {
    IsolatedPetHeadElement {
        id: ElementId::Name(SharedString::from(format!("pet-head-{id}-{}", side.round() as u32))),
        spec: PetHeadSpec {
            id: id.to_owned(),
            pose_override,
            mono,
            side,
        },
    }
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
        for id in ["simple:12:0:f56ba8", "beta:0:0:5984ff", ""] {
            for side in [14, 18, 21, 28, 42] {
                let icon = icon_image(id, 0xf56ba8, side);
                assert_eq!(icon.frame_count(), 1);
                let data = icon.as_bytes(0).unwrap();
                assert_eq!(data.len(), (side * side * 4) as usize);
                assert!(data.chunks_exact(4).any(|p| p[3] > 160));
                assert!(data.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 128));
            }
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
                assert_eq!(pic.frame_count(), 16);
                assert_ne!(pic.as_bytes(0), pic.as_bytes(1), "{id}/{pose}");
                assert_ne!(pic.as_bytes(0), pic.as_bytes(3), "{id}/{pose}");
                assert_ne!(pic.as_bytes(10), pic.as_bytes(0), "{id}/{pose}");
            }
            assert_ne!(
                clip(&id, LOOK[3], false, false).unwrap().as_bytes(0),
                clip(&id, LOOK[5], false, false).unwrap().as_bytes(0),
                "{id}"
            );
        }
    }
}
