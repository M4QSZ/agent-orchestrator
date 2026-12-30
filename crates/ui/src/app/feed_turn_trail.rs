//! Rastro vivo GPU-aislado (1..3 líneas) con animación suave de desplazamiento hacia atrás a 60 FPS.

#[path = "feed_turn_trail_math.rs"]
mod math;

use crate::readability::ui_px;
use crate::usage_ring::{
    AnimCadence, editorial_shimmer_text, next_shared_anim_id, subscribe_shared_anim_entity_with,
    thinking_breath_dot, unsubscribe_shared_anim,
};
use math::{ANIM_SECS, ROW_H, compute_trail_frame};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Entity, GlobalElementId,
    Hsla, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Render, SharedString,
    Styled, Window, div,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LiveTrailItem {
    pub verb: SharedString,
    pub detail: Option<SharedString>,
}

#[derive(Clone, PartialEq)]
struct TrailSpec {
    turn_id: usize,
    items: Vec<LiveTrailItem>,
    fg: Hsla,
    muted: Hsla,
}

fn render_past_row(item: &LiveTrailItem, y: f32, alpha: f32, muted: Hsla) -> AnyElement {
    let dot_col = Hsla {
        alpha: (muted.alpha * alpha * 0.72).clamp(0.0, 1.0),
        ..muted
    };
    let txt_col = Hsla {
        alpha: (muted.alpha * alpha).clamp(0.0, 1.0),
        ..muted
    };
    div()
        .flex()
        .flex_row()
        .absolute()
        .left_0()
        .right_0()
        .top(ui_px(y))
        .h(ui_px(ROW_H))
        .min_w_0()
        .items_center()
        .gap_2()
        .child(
            div()
                .size(ui_px(15.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(ui_px(5.)).rounded_full().bg(dot_col)),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(txt_col)
                .child(item.verb.clone()),
        )
        .children(item.detail.as_ref().map(|det| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(txt_col)
                .child(det.clone())
        }))
        .into_any_element()
}

struct LiveTrailView {
    anim_id: u64,
    spec: Rc<RefCell<TrailSpec>>,
    current: Vec<LiveTrailItem>,
    exiting: Option<LiveTrailItem>,
    prev_len: usize,
    shifted: bool,
    anim_start: Option<Instant>,
}

impl Drop for LiveTrailView {
    fn drop(&mut self) {
        unsubscribe_shared_anim(self.anim_id);
    }
}

impl LiveTrailView {
    fn sync_from_spec(&mut self, incoming: &[LiveTrailItem], paused: bool) {
        if incoming == self.current.as_slice() {
            return;
        }
        let prev = std::mem::replace(&mut self.current, incoming.to_vec());
        self.prev_len = prev.len().max(1);
        if paused || prev.is_empty() {
            self.exiting = None;
            self.shifted = false;
            self.anim_start = None;
            return;
        }
        if incoming.len() == prev.len() {
            self.shifted = true;
            self.exiting = prev.into_iter().next();
        } else {
            self.shifted = false;
            self.exiting = None;
        }
        self.anim_start = Some(Instant::now());
    }
}

impl Render for LiveTrailView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow().clone();
        let paused = !window.is_window_active()
            || cx.reduce_motion()
            || crate::tray::is_hidden_in_tray();
        self.sync_from_spec(&spec.items, paused);

        let t = match self.anim_start {
            Some(_) if paused => {
                self.anim_start = None;
                self.exiting = None;
                self.shifted = false;
                1.0
            }
            Some(start) => {
                let prog = (start.elapsed().as_secs_f32() / ANIM_SECS).clamp(0.0, 1.0);
                if prog >= 1.0 {
                    self.anim_start = None;
                    self.exiting = None;
                    self.shifted = false;
                    1.0
                } else {
                    prog
                }
            }
            None => 1.0,
        };

        if t < 1.0 {
            subscribe_shared_anim_entity_with(
                self.anim_id,
                "activity_trail_slide",
                AnimCadence::Interactive,
                cx,
            );
        } else {
            unsubscribe_shared_anim(self.anim_id);
        }

        let frame = compute_trail_frame(
            self.current.len(),
            self.prev_len,
            self.shifted,
            self.exiting.is_some(),
            t,
        );
        let len = self.current.len();
        let mut children: Vec<AnyElement> = Vec::with_capacity(len + 1);
        if let (Some(ex_item), Some(ex_lay)) = (self.exiting.as_ref(), frame.exiting) {
            children.push(render_past_row(ex_item, ex_lay.y, ex_lay.alpha, spec.muted));
        }
        for (ix, (item, lay)) in self.current.iter().zip(frame.rows.iter()).enumerate() {
            if ix + 1 == len {
                let active_fg = Hsla {
                    alpha: (spec.fg.alpha * lay.alpha).clamp(0.0, 1.0),
                    ..spec.fg
                };
                let active_muted = Hsla {
                    alpha: (spec.muted.alpha * lay.alpha).clamp(0.0, 1.0),
                    ..spec.muted
                };
                children.push(
                    div()
                        .flex()
                        .flex_row()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(ui_px(lay.y))
                        .h(ui_px(ROW_H))
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(thinking_breath_dot(("think-breath", spec.turn_id), active_fg))
                        .child(editorial_shimmer_text(
                            ("think-verb", spec.turn_id),
                            item.verb.clone(),
                            active_fg,
                        ))
                        .children(item.detail.as_ref().map(|det| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(active_muted)
                                .child(det.clone())
                        }))
                        .into_any_element(),
                );
            } else {
                children.push(render_past_row(item, lay.y, lay.alpha, spec.muted));
            }
        }

        div()
            .relative()
            .w_full()
            .min_w_0()
            .h(ui_px(frame.container_h))
            .overflow_hidden()
            .children(children)
    }
}

struct LiveTrailSlot {
    entity: Entity<LiveTrailView>,
    spec: Rc<RefCell<TrailSpec>>,
}

struct LiveTrailElement {
    id: ElementId,
    spec: TrailSpec,
}

impl IntoElement for LiveTrailElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for LiveTrailElement {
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
        window.with_element_state::<LiveTrailSlot, _>(global_id.unwrap(), |existing, window| {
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
                        cx.defer(move |cx| ent.update(cx, |_, cx| cx.notify()));
                    }
                    slot
                }
                None => {
                    let initial = next_spec.items.clone();
                    let shared = Rc::new(RefCell::new(next_spec));
                    let view_spec = shared.clone();
                    let entity = cx.new(|cx| {
                        cx.observe_window_activation(window, |_, _, cx| cx.notify())
                            .detach();
                        LiveTrailView {
                            anim_id: next_shared_anim_id(),
                            spec: view_spec,
                            prev_len: initial.len().max(1),
                            current: initial,
                            exiting: None,
                            shifted: false,
                            anim_start: None,
                        }
                    });
                    LiveTrailSlot { entity, spec: shared }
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

/// Rastro de actividad vivo (1..3 líneas) con deslizamiento suave al retroceder pasos.
pub(super) fn live_activity_trail(
    turn_id: usize,
    items: Vec<LiveTrailItem>,
    fg: Hsla,
    muted: Hsla,
) -> AnyElement {
    LiveTrailElement {
        id: ("live-activity-trail", turn_id).into(),
        spec: TrailSpec {
            turn_id,
            items,
            fg,
            muted,
        },
    }
    .into_any_element()
}
