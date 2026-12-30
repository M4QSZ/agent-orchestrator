//! Tokens seleccionables de texto y emojis planos dentro de un `SelectableFlowBlock`.

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Edges, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, PaintQuad, Pixels, SharedString, Style, StyledText,
    Window, transparent_black,
};
use gpui_kit::base::{TextSelectionRun, Theme};

use crate::selectable_flow::{
    FlowCollector, FlowCopyPart, bounds_in_selection_band, range_in_layout,
};
use crate::selectable_rich::paint_selection_quads;

/// Token de texto dentro de `SelectableFlowBlock` que pinta su resaltado y registra su `TextLayout`.
pub(crate) struct SelectableFlowToken {
    collector: FlowCollector,
    order: u64,
    line_ix: usize,
    lead_space: bool,
    trail_space: bool,
    text: SharedString,
    styled: StyledText,
}

impl SelectableFlowToken {
    pub(crate) fn new(
        collector: FlowCollector,
        order: u64,
        line_ix: usize,
        lead_space: bool,
        trail_space: bool,
        text: impl Into<SharedString>,
    ) -> Self {
        let text = text.into();
        Self {
            collector,
            order,
            line_ix,
            lead_space,
            trail_space,
            styled: StyledText::new(text.clone()),
            text,
        }
    }
}

impl IntoElement for SelectableFlowToken {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableFlowToken {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        self.styled.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.styled
            .prepaint(id, inspector_id, bounds, &mut (), window, cx);
        self.collector.0.borrow_mut().text_bounds.push(bounds);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled.layout().clone();
        // Omitir tokens cuyo `TextLayout` no fue medido/prepintado (p. ej. inline fragments)
        // para impedir el panic `measurement has not been performed` en `range_in_layout` / `update_runs`.
        if layout.paint_background(window, cx).is_err() {
            return;
        }
        if let Some((start, end)) = self.collector.snapshot(cx)
            && let Some(range) = range_in_layout(&self.text, &layout, start, end)
        {
            let color = Theme::global(cx).tokens.colors.selection;
            paint_selection_quads(&layout, range, color, window);
        }
        let _ = layout.paint_foreground(window, cx);
        let mut data = self.collector.0.borrow_mut();
        data.runs.push(
            TextSelectionRun::new(self.text.clone(), layout.clone(), bounds)
                .with_document_order(self.order),
        );
        data.parts.push(FlowCopyPart {
            order: self.order,
            lead_space: self.lead_space,
            trail_space: self.trail_space,
            line_ix: self.line_ix,
            text: self.text.to_string(),
            bounds,
            layout: Some(layout),
        });
    }
}

/// Envuelve un emoji plano 2D dentro de `SelectableFlowBlock` para resaltar y copiar su carácter Unicode.
pub(crate) struct SelectableFlowEmoji {
    collector: FlowCollector,
    order: u64,
    line_ix: usize,
    emoji: SharedString,
    child: AnyElement,
}

impl SelectableFlowEmoji {
    pub(crate) fn new(
        collector: FlowCollector,
        order: u64,
        line_ix: usize,
        emoji: impl Into<SharedString>,
        child: AnyElement,
    ) -> Self {
        Self {
            collector,
            order,
            line_ix,
            emoji: emoji.into(),
            child,
        }
    }
}

impl IntoElement for SelectableFlowEmoji {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SelectableFlowEmoji {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child_id = self.child.request_layout(window, cx);
        (
            window.request_layout(
                Style {
                    display: gpui::Display::Flex,
                    ..Default::default()
                },
                [child_id],
                cx,
            ),
            (),
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
        self.collector.0.borrow_mut().text_bounds.push(bounds);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((start, end)) = self.collector.snapshot(cx)
            && bounds_in_selection_band(bounds, start, end)
        {
            let color = Theme::global(cx).tokens.colors.selection;
            window.paint_quad(
                PaintQuad::new(bounds)
                    .background(color)
                    .corner_radii(Corners::default())
                    .border_widths(Edges::default())
                    .border_color(transparent_black())
                    .border_style(BorderStyle::default()),
            );
        }
        self.child.paint(window, cx);
        self.collector.0.borrow_mut().parts.push(FlowCopyPart {
            order: self.order,
            lead_space: false,
            trail_space: false,
            line_ix: self.line_ix,
            text: self.emoji.to_string(),
            bounds,
            layout: None,
        });
    }
}
