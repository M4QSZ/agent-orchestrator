#![cfg(target_os = "linux")]

//! The kit owns the CSD layout and hit zones. Cockpit paints the visible frame.

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Decorations, Element, ElementId,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Render, Stateful, Styled,
    Window, div, point, px,
};
use gpui_kit::base::{Root, RootPlugin};

pub(crate) fn register(cx: &mut App) {
    Root::register_plugin(cx, |_, _| LinuxFrame);
}

struct LinuxFrame;

impl Render for LinuxFrame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

impl RootPlugin for LinuxFrame {
    fn style(&self, surface: &mut Stateful<gpui::Div>, window: &mut Window, _: &mut App) {
        if rounds_client_corners(window) {
            surface.style().corner_radii = div().rounded(radius()).style().corner_radii.clone();
        }
    }

    fn decorate(
        &self,
        child: AnyElement,
        _: &Root,
        _: &mut Window,
        _: &mut App,
    ) -> impl IntoElement {
        ClientFrame { child }
    }
}

pub(crate) fn radius() -> Pixels {
    crate::theme::radius::window()
}

pub(crate) fn rounds_client_corners(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { tiling } if !tiling.is_tiled())
        && !window.is_fullscreen()
        && !window.is_maximized()
}

struct ClientFrame {
    child: AnyElement,
}

impl IntoElement for ClientFrame {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for ClientFrame {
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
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
        let mask = match window.window_decorations() {
            Decorations::Server => None,
            Decorations::Client { tiling } => {
                // Exclude the kit's one-pixel border and shadow from paint only.
                // Prepaint still registers its resize hit zones in the outer margin.
                let padding = gpui_kit::component::window_paddings(window);
                let edge = |padding, tiled| if tiled { px(0.) } else { padding + px(1.) };
                let start = bounds.origin
                    + point(
                        edge(padding.left, tiling.left),
                        edge(padding.top, tiling.top),
                    );
                let end = bounds.bottom_right()
                    - point(
                        edge(padding.right, tiling.right),
                        edge(padding.bottom, tiling.bottom),
                    );
                Some(ContentMask {
                    bounds: Bounds::from_corners(start, end),
                    ..Default::default()
                })
            }
        };
        window.with_content_mask(mask, |window| self.child.paint(window, cx));
    }
}
