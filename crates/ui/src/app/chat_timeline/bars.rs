//! Vista GPUI aislada que anima la línea de tiempo adaptativa con `orchestrator_core::chat_timeline`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AppContext as _, Context, Element, IntoElement, ParentElement, Render, Styled, Window, div,
};
use gpui_kit::component::v_flex;
use orchestrator_core::chat_timeline::{
    BAND_COUNT, RenderedBar, SlotKind, TimelineAnimator, TimelineConfig, TimelineFrameInput,
    TimelineSlotInput, TimelineStyle, VoiceActivity,
};

use crate::readability::ui_px;

#[derive(Clone, PartialEq)]
pub(super) struct AdaptiveBarsSpec {
    pub thread_salt: usize,
    pub slots: Vec<TimelineSlotInput>,
    pub hovered: bool,
    pub hover_slot: Option<usize>,
    pub voice: VoiceActivity,
    pub system_audio_active: bool,
    pub rail_width: f32,
    pub rail_height: f32,
    pub full_stack_height: f32,
    pub game_mode: bool,
    pub panels_sliding: bool,
    pub is_dark: bool,
    pub fg: gpui::Rgba,
    pub primary: gpui::Rgba,
    pub voice_col: gpui::Rgba,
    pub star_col: gpui::Rgba,
    pub err: gpui::Rgba,
}

#[derive(Default)]
pub(super) struct TimelineBarsBridge {
    pub bounds: Option<(f32, f32)>,
    pub cursor_slot: Option<f32>,
    entity: Option<gpui::WeakEntity<TimelineAdaptiveBarsView>>,
}

pub(super) fn set_live_cursor(
    bridge: &Rc<RefCell<TimelineBarsBridge>>,
    cursor: Option<f32>,
    cx: &mut gpui::App,
) {
    let wake = {
        let mut guard = bridge.borrow_mut();
        let changed = match (guard.cursor_slot, cursor) {
            (Some(a), Some(b)) => (a - b).abs() >= 0.015,
            (None, None) => false,
            _ => true,
        };
        if !changed {
            return;
        }
        guard.cursor_slot = cursor;
        guard.entity.as_ref().and_then(|w| w.upgrade())
    };
    if let Some(ent) = wake {
        ent.update(cx, |_, cx| cx.notify());
    }
}

struct TimelineAdaptiveBarsView {
    anim_id: u64,
    spec: Rc<RefCell<AdaptiveBarsSpec>>,
    bridge: Rc<RefCell<TimelineBarsBridge>>,
    animator: TimelineAnimator,
    last_thread_salt: usize,
    last_tick: Option<Instant>,
}

impl Drop for TimelineAdaptiveBarsView {
    fn drop(&mut self) {
        crate::usage_ring::unsubscribe_shared_anim(self.anim_id);
    }
}

impl TimelineAdaptiveBarsView {
    fn new(
        spec: Rc<RefCell<AdaptiveBarsSpec>>,
        bridge: Rc<RefCell<TimelineBarsBridge>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let salt = spec.borrow().thread_salt;
        cx.observe_window_activation(window, |view, _, cx| {
            view.last_tick = None;
            cx.notify();
        })
        .detach();
        Self {
            anim_id: crate::usage_ring::next_shared_anim_id(),
            spec,
            bridge,
            animator: TimelineAnimator::new(),
            last_thread_salt: salt,
            last_tick: None,
        }
    }
}

fn blend_rgba(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    let k = t.clamp(0.0, 1.0);
    gpui::Rgba::new(
        a.red + (b.red - a.red) * k,
        a.green + (b.green - a.green) * k,
        a.blue + (b.blue - a.blue) * k,
        a.alpha + (b.alpha - a.alpha) * k,
    )
}

fn bar_color(bar: &RenderedBar, spec: &AdaptiveBarsSpec) -> gpui::Rgba {
    let neutral = bar.kind != SlotKind::Error
        && bar.kind != SlotKind::Running
        && !bar.is_active
        && !bar.is_starred;
    let base = if bar.kind == SlotKind::Error {
        spec.err
    } else if bar.kind == SlotKind::Running || bar.is_active {
        spec.primary
    } else if bar.is_starred {
        spec.star_col
    } else {
        spec.fg
    };
    let mut col = blend_rgba(base, spec.primary, bar.primary_mix);
    col = blend_rgba(col, spec.voice_col, bar.voice_mix);
    let tone = if neutral && !spec.is_dark && bar.primary_mix < 0.2 && bar.voice_mix < 0.2 {
        0.88
    } else {
        1.0
    };
    let alpha = (bar.opacity * tone).clamp(0.14, 1.0);
    gpui::Rgba::new(col.red, col.green, col.blue, alpha)
}

fn system_audio_bands(allow_audio: bool) -> ([f32; BAND_COUNT], bool) {
    if !allow_audio {
        return ([0.0; BAND_COUNT], false);
    }
    let (raw, _energy, active) = orchestrator_runtime::system_audio::snapshot();
    let mut out = [0.0_f32; BAND_COUNT];
    let n = raw.len().min(BAND_COUNT);
    out[..n].copy_from_slice(&raw[..n]);
    (out, active)
}

impl Render for TimelineAdaptiveBarsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow();
        if spec.thread_salt != self.last_thread_salt {
            self.animator.reset();
            self.last_thread_salt = spec.thread_salt;
            self.last_tick = None;
        }

        let window_active = window.is_window_active() && !crate::tray::is_hidden_in_tray();
        let reduce_motion = cx.reduce_motion();
        let allow_audio =
            window_active && !reduce_motion && !spec.game_mode && !spec.panels_sliding;
        let (system_bands, system_active) = system_audio_bands(allow_audio);

        let now = Instant::now();
        let dt = match self.last_tick {
            None => 0.0,
            Some(prev) => {
                let raw = now.saturating_duration_since(prev).as_secs_f32();
                // Avoid a multi-frame jump on the first frame after waking from idle rest.
                if raw > 0.08 {
                    1.0 / 60.0
                } else {
                    raw.clamp(0.001, 0.05)
                }
            }
        };
        self.last_tick = Some(now);

        let config = TimelineConfig {
            style: TimelineStyle::Adaptive,
            rail_width: spec.rail_width,
            rail_height: spec.rail_height,
            reduce_motion,
            compact_scale: 1.0,
        };
        let live_cursor = if spec.hovered {
            self.bridge.borrow().cursor_slot
        } else {
            None
        };
        let input = TimelineFrameInput {
            hovered: spec.hovered,
            hover_slot: spec.hover_slot,
            hover_cursor_slot: live_cursor.or_else(|| spec.hover_slot.map(|i| i as f32)),
            voice: if window_active { spec.voice } else { VoiceActivity::Idle },
            voice_bands_override: None,
            system_bands,
            system_active,
            elapsed_secs: crate::usage_ring::shared_anim_elapsed_secs() as f32,
        };
        let frame = self.animator.step(&spec.slots, config, input, dt);

        if window_active && !reduce_motion && frame.animating {
            let cadence = if spec.hovered {
                crate::usage_ring::AnimCadence::Interactive
            } else if spec.voice != VoiceActivity::Idle || system_active {
                crate::usage_ring::AnimCadence::Smooth
            } else {
                crate::usage_ring::AnimCadence::Ambient
            };
            crate::usage_ring::subscribe_shared_anim_entity_with(
                self.anim_id,
                "timeline_bars",
                cadence,
                cx,
            );
        } else {
            crate::usage_ring::unsubscribe_shared_anim(self.anim_id);
        }

        let slot_pitch = frame.slot_pitch;
        let full_stack_height = spec.full_stack_height.max(frame.total_height);

        // Left-aligned dots-to-capsules rail: crisp 4px dots at rest extrude smoothly rightward.
        v_flex()
            .w_full()
            .h(ui_px(full_stack_height))
            .pl(ui_px(3.))
            .items_start()
            .justify_center()
            .children(frame.bars.iter().map(|bar| {
                let col = bar_color(bar, &spec);
                let bar_h = ui_px(bar.height);
                div()
                    .w_full()
                    .h(ui_px(slot_pitch))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_start()
                    .child(div().w(ui_px(bar.width)).h(bar_h).rounded_full().bg(col))
            }))
    }
}

struct TimelineAdaptiveBarsSlot {
    entity: gpui::Entity<TimelineAdaptiveBarsView>,
    spec: Rc<RefCell<AdaptiveBarsSpec>>,
}

pub(super) struct TimelineAdaptiveBarsElement {
    pub id: gpui::ElementId,
    pub spec: AdaptiveBarsSpec,
    pub bridge: Rc<RefCell<TimelineBarsBridge>>,
}

impl IntoElement for TimelineAdaptiveBarsElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TimelineAdaptiveBarsElement {
    type RequestLayoutState = gpui::AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let next_spec = self.spec.clone();
        window.with_element_state::<TimelineAdaptiveBarsSlot, _>(
            global_id.unwrap(),
            |existing, window| {
                let slot = match existing {
                    Some(slot) => {
                        let changed = {
                            let mut guard = slot.spec.borrow_mut();
                            if *guard != next_spec {
                                *guard = next_spec;
                                true
                            } else {
                                false
                            }
                        };
                        if changed {
                            let ent = slot.entity.clone();
                            cx.defer(move |cx| {
                                ent.update(cx, |_, cx| cx.notify());
                            });
                        }
                        self.bridge.borrow_mut().entity = Some(slot.entity.downgrade());
                        slot
                    }
                    None => {
                        let shared = Rc::new(RefCell::new(next_spec));
                        let shared_for_view = shared.clone();
                        let bridge_for_view = self.bridge.clone();
                        let entity = cx.new(|cx| {
                            TimelineAdaptiveBarsView::new(shared_for_view, bridge_for_view, window, cx)
                        });
                        self.bridge.borrow_mut().entity = Some(entity.downgrade());
                        TimelineAdaptiveBarsSlot {
                            entity,
                            spec: shared,
                        }
                    }
                };
                let mut child = slot.entity.clone().into_any_element();
                let layout_id = child.request_layout(window, cx);
                ((layout_id, child), slot)
            },
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        self.bridge.borrow_mut().bounds =
            Some((f32::from(bounds.origin.y), f32::from(bounds.size.height)));
        child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        child: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        child.paint(window, cx);
    }
}
