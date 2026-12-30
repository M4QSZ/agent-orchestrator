//! Contenedor seleccionable unificado para párrafos con emojis 2D planos (`flat_emoji`).
//! Permite subrayar y copiar texto + código inline + enlaces + emojis como un solo bloque sin saltos rotos.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, Style, TextLayout, Window,
};
use gpui_kit::base::{
    TextSelectionHandle, TextSelectionRegistration, TextSelectionRun,
};

use crate::chat_clipboard::current_selection_order;

pub(crate) use crate::selectable_flow_items::{SelectableFlowEmoji, SelectableFlowToken};

#[derive(Clone)]
pub(crate) struct FlowCopyPart {
    pub(crate) order: u64,
    pub(crate) lead_space: bool,
    pub(crate) trail_space: bool,
    pub(crate) line_ix: usize,
    pub(crate) text: String,
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) layout: Option<TextLayout>,
}

#[derive(Default)]
pub(crate) struct FlowFrameData {
    pub(crate) handle: Option<TextSelectionHandle>,
    pub(crate) text_bounds: Vec<Bounds<Pixels>>,
    pub(crate) runs: Vec<TextSelectionRun>,
    pub(crate) parts: Vec<FlowCopyPart>,
}

#[derive(Clone, Default)]
pub(crate) struct FlowCollector(pub(crate) Rc<RefCell<FlowFrameData>>);

impl FlowCollector {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn snapshot(&self, cx: &App) -> Option<(Point<Pixels>, Point<Pixels>)> {
        let handle = self.0.borrow().handle.clone()?;
        let pts = handle.snapshot(cx)?.window_points()?;
        Some((pts.anchor(), pts.cursor()))
    }
}

pub(crate) fn bounds_in_selection_band(
    bounds: Bounds<Pixels>,
    start: Point<Pixels>,
    end: Point<Pixels>,
) -> bool {
    let top = start.y.min(end.y);
    let bottom = start.y.max(end.y);
    if bounds.bottom() <= top || bounds.top() > bottom {
        return false;
    }
    let mid_x = bounds.center().x;
    let same_line = |p: Point<Pixels>| p.y >= bounds.top() && p.y < bounds.bottom();
    if same_line(start) && same_line(end) {
        let left = start.x.min(end.x);
        let right = start.x.max(end.x);
        return mid_x >= left && mid_x <= right;
    }
    let (top_pt, bot_pt) = if start.y < end.y { (start, end) } else { (end, start) };
    if same_line(top_pt) {
        mid_x >= top_pt.x
    } else if same_line(bot_pt) {
        mid_x <= bot_pt.x
    } else {
        true
    }
}

pub(crate) fn range_in_layout(
    text: &str,
    layout: &TextLayout,
    start: Point<Pixels>,
    end: Point<Pixels>,
) -> Option<std::ops::Range<usize>> {
    if text.is_empty() || text.len() != layout.len() {
        return None;
    }
    let lh = layout.line_height();
    let mut range: Option<std::ops::Range<usize>> = None;
    for (offset, ch) in text.char_indices() {
        let next = offset + ch.len_utf8();
        let Some(pos) = layout.position_for_index(offset) else {
            continue;
        };
        let char_w = layout
            .position_for_index(next)
            .filter(|n| n.y == pos.y)
            .map_or(lh * 0.5, |n| n.x - pos.x);
        let cell = Bounds::from_corners(pos, Point::new(pos.x + char_w, pos.y + lh));
        if bounds_in_selection_band(cell, start, end) {
            range.get_or_insert(offset..offset).end = next;
        }
    }
    range
}

fn assemble_selected_flow_text(
    parts: &[FlowCopyPart],
    start: Point<Pixels>,
    end: Point<Pixels>,
) -> String {
    let mut ordered: Vec<&FlowCopyPart> = parts.iter().collect();
    ordered.sort_by_key(|p| p.order);
    let mut out = String::new();
    let mut last_line: Option<usize> = None;
    let mut prev_had_trail = false;

    for part in ordered {
        let slice = match &part.layout {
            Some(layout) => {
                let Some(range) = range_in_layout(&part.text, layout, start, end) else {
                    continue;
                };
                &part.text[range]
            }
            None => {
                if !bounds_in_selection_band(part.bounds, start, end) {
                    continue;
                }
                part.text.as_str()
            }
        };
        if slice.is_empty() {
            continue;
        }
        if let Some(prev_line) = last_line {
            if part.line_ix > prev_line {
                out.push('\n');
            } else if (prev_had_trail || part.lead_space)
                && !out.ends_with(' ')
                && !slice.starts_with(' ')
            {
                out.push(' ');
            }
        }
        out.push_str(slice);
        last_line = Some(part.line_ix);
        prev_had_trail = part.trail_space;
    }
    out
}

/// Elemento raíz de un bloque con emojis planos que registra un único `TextSelectionHandle`.
pub(crate) struct SelectableFlowBlock {
    id: ElementId,
    collector: FlowCollector,
    content: AnyElement,
}

impl SelectableFlowBlock {
    pub(crate) fn new(
        id: impl Into<ElementId>,
        collector: FlowCollector,
        content: AnyElement,
    ) -> Self {
        Self {
            id: id.into(),
            collector,
            content,
        }
    }
}

pub(crate) struct RetainedFlowHandle {
    handle: TextSelectionHandle,
    parts_cell: Rc<RefCell<Vec<FlowCopyPart>>>,
    last_ranges: Rc<RefCell<Vec<Option<std::ops::Range<usize>>>>>,
}

impl IntoElement for SelectableFlowBlock {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableFlowBlock {
    type RequestLayoutState = RetainedFlowHandle;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, RetainedFlowHandle) {
        let retained = window.with_element_state(
            global_id.expect("SelectableFlowBlock requires a stable id"),
            |existing: Option<RetainedFlowHandle>, _| {
                let state = existing.unwrap_or_else(|| {
                    let handle = TextSelectionHandle::new("", cx);
                    let parts_cell: Rc<RefCell<Vec<FlowCopyPart>>> =
                        Rc::new(RefCell::new(Vec::new()));
                    let handle_copy = handle.clone();
                    let parts_copy = parts_cell.clone();
                    handle.copy_with(
                        move |cx| {
                            let Some(pts) =
                                handle_copy.snapshot(cx).and_then(|s| s.window_points())
                            else {
                                return String::new();
                            };
                            assemble_selected_flow_text(
                                &parts_copy.borrow(),
                                pts.anchor(),
                                pts.cursor(),
                            )
                        },
                        cx,
                    );
                    RetainedFlowHandle {
                        handle,
                        parts_cell,
                        last_ranges: Rc::new(RefCell::new(Vec::new())),
                    }
                });
                let out = RetainedFlowHandle {
                    handle: state.handle.clone(),
                    parts_cell: state.parts_cell.clone(),
                    last_ranges: state.last_ranges.clone(),
                };
                (out, state)
            },
        );
        self.collector.0.borrow_mut().handle = Some(retained.handle.clone());
        let child_layout = self.content.request_layout(window, cx);
        let layout_id = window.request_layout(
            Style {
                display: gpui::Display::Flex,
                ..Default::default()
            },
            [child_layout],
            cx,
        );
        (layout_id, retained)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut RetainedFlowHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.collector.0.borrow_mut().text_bounds.clear();
        self.content.prepaint(window, cx);
        let text_bounds = {
            let b = self.collector.0.borrow();
            if b.text_bounds.is_empty() {
                vec![bounds]
            } else {
                b.text_bounds.clone()
            }
        };
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let reg = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_document_order(current_selection_order())
            .with_text_bounds(text_bounds)
            .with_rendered_element(&state.handle, window, cx);
        state.handle.register(reg, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        state: &mut RetainedFlowHandle,
        _: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        {
            let mut data = self.collector.0.borrow_mut();
            data.runs.clear();
            data.parts.clear();
        }
        self.content.paint(window, cx);
        let (runs, parts) = {
            let data = self.collector.0.borrow();
            (data.runs.clone(), data.parts.clone())
        };
        *state.parts_cell.borrow_mut() = parts;
        let projection = state.handle.update_runs(&runs, cx);
        let mut prev = state.last_ranges.borrow_mut();
        if prev.as_slice() != projection.ranges() {
            prev.clear();
            prev.extend(projection.ranges().iter().cloned());
            window.refresh();
        }
    }
}
