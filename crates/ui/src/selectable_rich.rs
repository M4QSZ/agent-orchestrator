//! Elemento `SelectableStyledText` con resaltado de selección y enlaces clicables sin interferir con arrastres.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, Element, ElementId, GlobalElementId, HighlightStyle,
    Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseUpEvent, PaintQuad, Pixels, Point, SharedString, Style, StyledText,
    TextLayout, Window, transparent_black,
};
use gpui_kit::base::{
    TextSelectionHandle, TextSelectionRegistration, TextSelectionRun, Theme,
};

use crate::chat_clipboard::current_selection_order;

pub(crate) fn selection_quad_bounds(
    start: Point<Pixels>,
    end: Point<Pixels>,
    bounds: Bounds<Pixels>,
    line_height: Pixels,
) -> Vec<Bounds<Pixels>> {
    if start.y == end.y {
        return vec![Bounds::from_corners(
            start,
            Point::new(end.x, end.y + line_height),
        )];
    }
    let mut quads = vec![Bounds::from_corners(
        start,
        Point::new(bounds.right(), start.y + line_height),
    )];
    if end.y > start.y + line_height {
        quads.push(Bounds::from_corners(
            Point::new(bounds.left(), start.y + line_height),
            Point::new(bounds.right(), end.y),
        ));
    }
    quads.push(Bounds::from_corners(
        Point::new(bounds.left(), end.y),
        Point::new(end.x, end.y + line_height),
    ));
    quads
}

pub(crate) fn paint_selection_quads(
    layout: &TextLayout,
    range: Range<usize>,
    color: Hsla,
    window: &mut Window,
) {
    let (Some(start), Some(end)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return;
    };
    for bounds in selection_quad_bounds(start, end, layout.bounds(), layout.line_height()) {
        window.paint_quad(
            PaintQuad::new(bounds)
                .background(color)
                .corner_radii(Corners::default())
                .border_widths(Edges::default())
                .border_color(transparent_black())
                .border_style(BorderStyle::default()),
        );
    }
}

pub(crate) type LinkOpenFn = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Texto estilizado (`StyledText`) seleccionable y con enlaces clicables sin abrir URL al arrastrar.
pub(crate) struct SelectableStyledText {
    id: ElementId,
    text: SharedString,
    styled_text: StyledText,
    links: Vec<(Range<usize>, String)>,
    on_open_link: Option<LinkOpenFn>,
}

impl SelectableStyledText {
    pub(crate) fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        links: Vec<(Range<usize>, String)>,
        on_open_link: Option<LinkOpenFn>,
    ) -> Self {
        let text = text.into();
        let styled_text = if highlights.is_empty() {
            StyledText::new(text.clone())
        } else {
            StyledText::new(text.clone()).with_highlights(highlights)
        };
        Self {
            id: id.into(),
            text,
            styled_text,
            links,
            on_open_link,
        }
    }

    /// Variante ligera sin resaltados ni enlaces, inmune a layouts sin medir y sin allocs
    /// de `selected_text()` cuando no hay selección activa.
    pub(crate) fn plain(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self::new(id, text, Vec::new(), Vec::new(), None)
    }
}

struct SelectableStyledState {
    handle: TextSelectionHandle,
    mouse_down_pos: Rc<Cell<Option<Point<Pixels>>>>,
    last_ranges: Rc<RefCell<Vec<Option<Range<usize>>>>>,
}

impl IntoElement for SelectableStyledText {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableStyledText {
    type RequestLayoutState = (
        TextSelectionHandle,
        Rc<Cell<Option<Point<Pixels>>>>,
        Rc<RefCell<Vec<Option<Range<usize>>>>>,
    );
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
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let pair = window.with_element_state(
            global_id.expect("SelectableStyledText requires a stable id"),
            |retained: Option<SelectableStyledState>, _| {
                let state = retained.unwrap_or_else(|| SelectableStyledState {
                    handle: TextSelectionHandle::new(self.text.clone(), cx),
                    mouse_down_pos: Rc::new(Cell::new(None)),
                    last_ranges: Rc::new(RefCell::new(Vec::new())),
                });
                let out = (
                    state.handle.clone(),
                    state.mouse_down_pos.clone(),
                    state.last_ranges.clone(),
                );
                (out, state)
            },
        );
        let (layout_id, ()) = self.styled_text.request_layout(global_id, inspector_id, window, cx);
        let outer = window.request_layout(
            Style {
                display: gpui::Display::Flex,
                ..Default::default()
            },
            [layout_id],
            cx,
        );
        (outer, pair)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.styled_text
            .prepaint(global_id, inspector_id, bounds, &mut (), window, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_document_order(current_selection_order())
            .with_text_bounds(vec![bounds])
            .with_rendered_element(&state.0, window, cx);
        state.0.register(registration, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled_text.layout().clone();
        // `paint_background` devuelve `Err` sin hacer panic cuando Taffy omitió medir o
        // prepaint el nodo (p. ej. inline fragments, contenedor oculto o ancho 0). Evita
        // el crash `measurement has not been performed` en `TextLayout::measured()`.
        if layout.paint_background(window, cx).is_err() {
            return;
        }
        let projection = state.0.update_runs(
            &[TextSelectionRun::new(self.text.clone(), layout.clone(), bounds)
                .with_document_order(0)],
            cx,
        );
        {
            let mut prev = state.2.borrow_mut();
            if prev.as_slice() != projection.ranges() {
                prev.clear();
                prev.extend(projection.ranges().iter().cloned());
                window.refresh();
            }
        }
        let color = Theme::global(cx).tokens.colors.selection;
        for range in projection.ranges().iter().flatten().cloned() {
            paint_selection_quads(&layout, range, color, window);
        }
        let _ = layout.paint_foreground(window, cx);

        if !self.links.is_empty()
            && let Some(open_link) = self.on_open_link.clone()
        {
            let down_hb = hitbox.clone();
            let down_pos = state.1.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, _| {
                if phase.bubble() && ev.button == MouseButton::Left && down_hb.is_hovered(window) {
                    down_pos.set(Some(ev.position));
                }
            });
            let up_hb = hitbox.clone();
            let up_pos = state.1.clone();
            let links = self.links.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if !phase.bubble() || ev.button != MouseButton::Left {
                    return;
                }
                let Some(start) = up_pos.take() else { return };
                let dx = f32::from(ev.position.x - start.x).abs();
                let dy = f32::from(ev.position.y - start.y).abs();
                if dx > 4.0 || dy > 4.0 || !up_hb.is_hovered(window) {
                    return;
                }
                if let Ok(offset) = layout.index_for_position(ev.position)
                    && let Some((_, url)) = links.iter().find(|(r, _)| r.contains(&offset))
                {
                    open_link(url, window, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px};

    #[test]
    fn computes_single_and_multiline_selection_quads() {
        let bounds = Bounds::from_corners(point(px(10.), px(0.)), point(px(210.), px(60.)));
        let single = selection_quad_bounds(point(px(20.), px(0.)), point(px(80.), px(0.)), bounds, px(20.));
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].left(), px(20.));
        assert_eq!(single[0].right(), px(80.));

        let multi = selection_quad_bounds(point(px(20.), px(0.)), point(px(50.), px(40.)), bounds, px(20.));
        assert_eq!(multi.len(), 3);
        assert_eq!(multi[1].left(), px(10.));
        assert_eq!(multi[1].right(), px(210.));
    }
}
