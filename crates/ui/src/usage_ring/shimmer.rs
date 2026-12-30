//! Indicadores "Brillo editorial" aislados en micro-vistas GPU: núcleo respirante y barrido de texto.

use crate::readability::ui_px;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Element, ElementId, Entity, FontWeight,
    GlobalElementId, HighlightStyle, Hsla, InspectorElementId, IntoElement, LayoutId, PaintQuad,
    ParentElement, Pixels, Render, SharedString, Styled, StyledText, Window, canvas, div, size,
};

use super::animations::{
    AnimCadence, next_shared_anim_id, shared_anim_elapsed_secs,
    subscribe_shared_anim_entity_with, unsubscribe_shared_anim,
};

#[derive(Clone, PartialEq)]
enum EditorialSpec {
    BreathDot { size: f32, color: Hsla },
    ShimmerText { text: SharedString, color: Hsla },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BreathDotMetrics {
    pub outer_halo_size: f32,
    pub outer_halo_alpha: f32,
    pub inner_halo_size: f32,
    pub inner_halo_alpha: f32,
    pub core_size: f32,
    pub core_alpha: f32,
}

pub(super) fn breath_dot_metrics(size_px: f32, elapsed_secs: f64, paused: bool) -> BreathDotMetrics {
    let wave = if paused {
        0.55_f32
    } else {
        let phase = ((elapsed_secs / 2.0).fract() as f32) * std::f32::consts::TAU;
        0.5 - 0.5 * phase.cos()
    };
    // Fixed concentric diameters (13/9/5 on 15px) prevent 1px PaintQuad stepping;
    // quadratic outer bloom breathes radially in pure GPU alpha at 60 FPS.
    BreathDotMetrics {
        outer_halo_size: size_px * (13.0 / 15.0),
        outer_halo_alpha: 0.02 + 0.16 * wave * wave,
        inner_halo_size: size_px * (9.0 / 15.0),
        inner_halo_alpha: 0.10 + 0.24 * wave,
        core_size: size_px * (5.0 / 15.0),
        core_alpha: 0.70 + 0.30 * wave,
    }
}

pub(super) fn shimmer_runs(
    text: &str,
    base: Hsla,
    elapsed_secs: f64,
    paused: bool,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if text.is_empty() {
        return Vec::new();
    }
    if paused {
        return vec![(
            0..text.len(),
            HighlightStyle { color: Some(base), ..Default::default() },
        )];
    }
    let chars: Vec<(usize, usize)> = text
        .char_indices()
        .map(|(start, ch)| (start, start + ch.len_utf8()))
        .collect();
    let n = chars.len().max(1) as f32;
    let cycle = (elapsed_secs / 2.1).fract() as f32;
    let head = -0.35 + cycle * 1.70;
    let sigma = 0.24_f32;
    chars
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| {
            let pos = (i as f32 + 0.5) / n;
            let dist = (pos - head) / sigma;
            let glow = (-0.5 * dist * dist).exp();
            let alpha = (base.alpha * (0.56 + 0.44 * glow)).clamp(0.0, 1.0);
            let col = Hsla { alpha, ..base };
            (start..end, HighlightStyle { color: Some(col), ..Default::default() })
        })
        .collect()
}

struct EditorialAnimView {
    id: u64,
    spec: Rc<RefCell<EditorialSpec>>,
}

impl Drop for EditorialAnimView {
    fn drop(&mut self) {
        unsubscribe_shared_anim(self.id);
    }
}

impl Render for EditorialAnimView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow().clone();
        let paused = !window.is_window_active()
            || cx.reduce_motion()
            || crate::tray::is_hidden_in_tray();
        let elapsed_secs = if paused {
            unsubscribe_shared_anim(self.id);
            0.0
        } else {
            let label = match spec {
                EditorialSpec::BreathDot { .. } => "editorial_breath",
                EditorialSpec::ShimmerText { .. } => "editorial_shimmer",
            };
            subscribe_shared_anim_entity_with(self.id, label, AnimCadence::Interactive, cx);
            shared_anim_elapsed_secs()
        };

        match spec {
            EditorialSpec::BreathDot { size: side, color } => {
                let m = breath_dot_metrics(side, elapsed_secs, paused);
                let outer_col = Hsla { alpha: (color.alpha * m.outer_halo_alpha).clamp(0.0, 1.0), ..color };
                let inner_col = Hsla { alpha: (color.alpha * m.inner_halo_alpha).clamp(0.0, 1.0), ..color };
                let core_col = Hsla { alpha: (color.alpha * m.core_alpha).clamp(0.0, 1.0), ..color };
                div()
                    .size(ui_px(side))
                    .flex_shrink_0()
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let center = bounds.center();
                                for (diam, bg) in [
                                    (m.outer_halo_size, outer_col),
                                    (m.inner_halo_size, inner_col),
                                    (m.core_size, core_col),
                                ] {
                                    let q = Bounds::centered_at(center, size(ui_px(diam), ui_px(diam)));
                                    window.paint_quad(
                                        PaintQuad::new(q).corner_radii(ui_px(diam * 0.5)).background(bg),
                                    );
                                }
                            },
                        )
                        .size_full(),
                    )
                    .into_any_element()
            }
            EditorialSpec::ShimmerText { text, color } => {
                let runs = shimmer_runs(text.as_ref(), color, elapsed_secs, paused);
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color)
                    .child(StyledText::new(text).with_highlights(runs))
                    .into_any_element()
            }
        }
    }
}

struct EditorialSlot {
    entity: Entity<EditorialAnimView>,
    spec: Rc<RefCell<EditorialSpec>>,
}

struct EditorialElement {
    id: ElementId,
    spec: EditorialSpec,
}

impl IntoElement for EditorialElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EditorialElement {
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
        window.with_element_state::<EditorialSlot, _>(global_id.unwrap(), |existing, window| {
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
                    let shared = Rc::new(RefCell::new(next_spec));
                    let view_spec = shared.clone();
                    let entity = cx.new(|cx| {
                        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
                        EditorialAnimView {
                            id: next_shared_anim_id(),
                            spec: view_spec,
                        }
                    });
                    EditorialSlot { entity, spec: shared }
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

/// Núcleo respirante suave en GPU (Brillo editorial) sin saltos de píxel.
pub fn thinking_breath_dot(id: impl Into<ElementId>, color: Hsla) -> AnyElement {
    EditorialElement {
        id: id.into(),
        spec: EditorialSpec::BreathDot { size: 15.0, color },
    }
    .into_any_element()
}

/// Texto con barrido suave de luz en GPU (Brillo editorial) para verbos vivos.
pub fn editorial_shimmer_text(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    color: Hsla,
) -> AnyElement {
    EditorialElement {
        id: id.into(),
        spec: EditorialSpec::ShimmerText {
            text: text.into(),
            color,
        },
    }
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{breath_dot_metrics, shimmer_runs};
    use gpui::hsla;

    #[test]
    fn breath_dot_keeps_constant_geometry_and_holds_paused_frame() {
        let mut min_core_a = f32::MAX;
        let mut max_core_a = f32::MIN;
        for step in 0..24 {
            let m = breath_dot_metrics(15.0, step as f64 * 0.09, false);
            assert!((m.outer_halo_size - 13.0).abs() < 1e-4);
            assert!((m.inner_halo_size - 9.0).abs() < 1e-4);
            assert!((m.core_size - 5.0).abs() < 1e-4);
            assert!(m.outer_halo_alpha >= 0.02 && m.outer_halo_alpha <= 0.19);
            assert!(m.inner_halo_alpha >= 0.10 && m.inner_halo_alpha <= 0.35);
            assert!(m.core_alpha >= 0.70 && m.core_alpha <= 1.0);
            min_core_a = min_core_a.min(m.core_alpha);
            max_core_a = max_core_a.max(m.core_alpha);
        }
        assert!(max_core_a - min_core_a > 0.25);
        let p = breath_dot_metrics(15.0, 99.0, true);
        assert!(p.inner_halo_alpha > 0.20 && p.core_alpha > 0.85);
    }

    #[test]
    fn shimmer_runs_cover_multibyte_utf8_cleanly() {
        let base = hsla(0.12, 0.2, 0.8, 1.0);
        let text = "Pensando…";
        let runs = shimmer_runs(text, base, 0.8, false);
        assert_eq!(runs.len(), text.chars().count());
        assert_eq!(runs.first().unwrap().0.start, 0);
        assert_eq!(runs.last().unwrap().0.end, text.len());
        let paused = shimmer_runs(text, base, 0.8, true);
        assert_eq!(paused.len(), 1);
        assert_eq!(paused[0].0, 0..text.len());
    }
}
