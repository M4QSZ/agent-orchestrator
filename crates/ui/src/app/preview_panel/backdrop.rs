use super::*;

impl AgentCockpitApp {
    /// DirectComposition draws GPUI above child HWNDs. Leave a GPU-antialiased rounded
    /// cutout around the WebView2 viewport in every ancestor background (`body` and the right
    /// panel card) so the embedded browser's corners integrate seamlessly like macOS `WKWebView`.
    pub(in crate::app) fn with_browser_backdrop(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
    ) -> gpui::Div {
        self.with_glass_cutout_backdrop(surface, background, outer_radius, Vec::new())
    }

    /// Paints a top or bottom fade scrim across a sidebar/right-panel gutter while punching
    /// exact per-corner rounded cutouts strictly inside `panel_holes` (so zero dark scrim ever
    /// bleeds behind translucent floating glass panels or over Windows WebView2).
    pub(in crate::app) fn with_panel_cutout_scrim(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
    ) -> gpui::Div {
        if panel_holes.is_empty() {
            return surface.bg(background);
        }
        surface.child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let mut holes: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> =
                        Vec::with_capacity(panel_holes.len());
                    let zoom = crate::readability::zoom_factor();
                    for &(x, y, w, h, radius) in &panel_holes {
                        let (hx, hy, hw, hh, hr) = (x * zoom, y * zoom, w * zoom, h * zoom, radius * zoom);
                        if hw >= 2.0 && hh >= 2.0 {
                            let raw = gpui::Bounds::new(
                                gpui::point(px(hx.round()), px(hy.round())),
                                gpui::size(px(hw.round()), px(hh.round())),
                            );
                            let clipped = bounds.intersect(&raw);
                            if !clipped.is_empty() {
                                let same_left = (f32::from(clipped.origin.x) - f32::from(raw.origin.x)).abs() <= 1.0;
                                let same_top = (f32::from(clipped.origin.y) - f32::from(raw.origin.y)).abs() <= 1.0;
                                let same_right = (f32::from(clipped.bottom_right().x) - f32::from(raw.bottom_right().x)).abs() <= 1.0;
                                let same_bottom = (f32::from(clipped.bottom_right().y) - f32::from(raw.bottom_right().y)).abs() <= 1.0;
                                let corners = [
                                    if same_top && same_left { hr } else { 0.0 },
                                    if same_top && same_right { hr } else { 0.0 },
                                    if same_bottom && same_right { hr } else { 0.0 },
                                    if same_bottom && same_left { hr } else { 0.0 },
                                ];
                                holes.push((clipped, corners));
                            }
                        }
                    }
                    if holes.is_empty() {
                        window.paint_quad(gpui::PaintQuad::new(bounds).background(background));
                        return;
                    }
                    if let Some(path) = build_multi_rounded_cutout_path_corners(bounds, 0.0, &holes) {
                        window.paint_path(path, background);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

pub(in crate::app) type LiveGlassBounds =
    std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>;

pub(in crate::app) struct LiveGlassHole {
    pub(in crate::app) card: LiveGlassBounds,
    pub(in crate::app) clip: Option<LiveGlassBounds>,
    pub(in crate::app) radius_logical: f32,
}

/// Zero-cost prepaint bounds tracker placed inside floating Liquid Glass cards and their
/// animated slide slots so the root backdrop cutout aligns pixel-for-pixel every frame.
pub(in crate::app) fn track_glass_bounds(slot: LiveGlassBounds) -> gpui::AnyElement {
    gpui::canvas(
        move |bounds, _, _| {
            slot.set(Some(bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

impl AgentCockpitApp {
    /// Paints `background` across `surface` while punching GPU-antialiased rounded cutouts for
    /// floating Frosted Glass panels (1:1 parity with macOS's `CAShapeLayer` mask) AND for
    /// the native WebView2 viewport on Windows when visible. Automatically deduplicates any inner
    /// hole already enclosed by an outer panel cutout so opposite-winding fill never inverts.
    pub(in crate::app) fn with_glass_cutout_backdrop(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
    ) -> gpui::Div {
        self.with_glass_cutout_backdrop_live(
            surface,
            background,
            outer_radius,
            panel_holes,
            Vec::new(),
        )
    }

    /// Frame-exact variant of [`Self::with_glass_cutout_backdrop`] that reads live GPUI prepaint
    /// bounds from floating Liquid Glass cards (intersected with their animated slide slots),
    /// eliminating zoom rounding drift, 1px border seams, and slide open/close flashes on
    /// Windows 10, Windows 11, and Linux.
    pub(in crate::app) fn with_glass_cutout_backdrop_live(
        &self,
        surface: gpui::Div,
        background: gpui::Background,
        outer_radius: f32,
        panel_holes: Vec<(f32, f32, f32, f32, f32)>,
        live_holes: Vec<LiveGlassHole>,
    ) -> gpui::Div {
        let needs_browser_hole = cfg!(target_os = "windows")
            && self.native_browser_should_be_visible()
            && self.native_browser.active.host.has_tabs();
        if panel_holes.is_empty() && live_holes.is_empty() && !needs_browser_hole {
            return surface.bg(background);
        }
        let viewport = Arc::clone(&self.native_browser_bounds);
        surface.child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let zoom = crate::readability::zoom_factor();
                    let outer_r = (outer_radius * zoom).max(0.0);
                    let mut holes: Vec<(gpui::Bounds<gpui::Pixels>, [f32; 4])> =
                        Vec::with_capacity(live_holes.len() + panel_holes.len() + 1);
                    for live in &live_holes {
                        let Some(raw) = live.card.get() else {
                            continue;
                        };
                        // Inset 0.5px inside the card's 1px border so the backdrop meets the
                        // border's center with zero bright gap and zero double-darkening overlap.
                        let rw = f32::from(raw.size.width) - 1.0;
                        let rh = f32::from(raw.size.height) - 1.0;
                        if rw < 2.0 || rh < 2.0 {
                            continue;
                        }
                        let inset_raw = gpui::Bounds::new(
                            gpui::point(
                                px(f32::from(raw.origin.x) + 0.5),
                                px(f32::from(raw.origin.y) + 0.5),
                            ),
                            gpui::size(px(rw), px(rh)),
                        );
                        let mut clipped = bounds.intersect(&inset_raw);
                        if let Some(clip_bounds) = live.clip.as_ref().and_then(|c| c.get()) {
                            clipped = clipped.intersect(&clip_bounds);
                        }
                        if !clipped.is_empty()
                            && f32::from(clipped.size.width) >= 1.5
                            && f32::from(clipped.size.height) >= 1.5
                        {
                            let hr = (live.radius_logical * zoom - 0.5).max(0.0);
                            let same_left =
                                (f32::from(clipped.origin.x) - f32::from(inset_raw.origin.x)).abs()
                                    <= 1.0;
                            let same_top =
                                (f32::from(clipped.origin.y) - f32::from(inset_raw.origin.y)).abs()
                                    <= 1.0;
                            let same_right = (f32::from(clipped.bottom_right().x)
                                - f32::from(inset_raw.bottom_right().x))
                            .abs()
                                <= 1.0;
                            let same_bottom = (f32::from(clipped.bottom_right().y)
                                - f32::from(inset_raw.bottom_right().y))
                            .abs()
                                <= 1.0;
                            let corners = [
                                if same_top && same_left { hr } else { 0.0 },
                                if same_top && same_right { hr } else { 0.0 },
                                if same_bottom && same_right { hr } else { 0.0 },
                                if same_bottom && same_left { hr } else { 0.0 },
                            ];
                            holes.push((clipped, corners));
                        }
                    }
                    for &(x, y, w, h, radius) in &panel_holes {
                        let (hx, hy, hw, hh, hr) = (
                            x * zoom + 0.5,
                            y * zoom + 0.5,
                            w * zoom - 1.0,
                            h * zoom - 1.0,
                            (radius * zoom - 0.5).max(0.0),
                        );
                        if hw >= 2.0 && hh >= 2.0 {
                            let clipped = bounds.intersect(&gpui::Bounds::new(
                                gpui::point(px(hx), px(hy)),
                                gpui::size(px(hw), px(hh)),
                            ));
                            if !clipped.is_empty() {
                                holes.push((clipped, [hr; 4]));
                            }
                        }
                    }
                    if needs_browser_hole
                        && let Some((bx, by, bw, bh)) = viewport.lock().ok().and_then(|g| *g)
                    {
                        let clipped = bounds.intersect(&gpui::Bounds::new(
                            gpui::point(px(bx.round()), px(by.round())),
                            gpui::size(px(bw.round()), px(bh.round())),
                        ));
                        if !clipped.is_empty()
                            && !holes.iter().any(|(outer_h, _)| bounds_contains(*outer_h, clipped))
                        {
                            holes.push((clipped, [crate::theme::radius::SURFACE_INNER * zoom; 4]));
                        }
                    }
                    if holes.is_empty() {
                        let quad = gpui::PaintQuad::new(bounds)
                            .corner_radii(px(outer_r))
                            .background(background);
                        window.paint_quad(quad);
                        return;
                    }
                    if let Some(path) =
                        build_multi_rounded_cutout_path_corners(bounds, outer_r, &holes)
                    {
                        window.paint_path(path, background);
                    } else if holes.len() == 1 {
                        let hole = holes[0].0;
                        let end = bounds.bottom_right();
                        let inner_end = hole.bottom_right();
                        let widths = gpui::Edges {
                            left: hole.origin.x - bounds.origin.x,
                            right: end.x - inner_end.x,
                            top: hole.origin.y - bounds.origin.y,
                            bottom: end.y - inner_end.y,
                        };
                        window.paint_quad(
                            gpui::PaintQuad::new(bounds)
                                .corner_radii(px(outer_r))
                                .border_widths(widths)
                                .border_color(background),
                        );
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
