//! Share the measured card height between the GPUI backdrop and native blur.
use super::super::preview_panel::LiveGlassBounds;
use crate::macos_glass::{GlassPanelLayout, GlassPanelRect};
use gpui::{IntoElement, Styled};
use std::{cell::Cell, rc::Rc};

fn visible_card(
    slot: GlassPanelRect,
    measured_height: Option<f32>,
    zoom: f32,
) -> Option<GlassPanelRect> {
    let height = measured_height? / zoom;
    if !height.is_finite() || height <= 0.0 {
        return None;
    }
    Some(GlassPanelRect {
        h: slot.h.min(f64::from(height)),
        ..slot
    })
}

/// All card trackers run in prepaint, including those nested in retained views.
/// Sync at paint time so opening a short panel never exposes a full-height hole.
pub(super) fn sync_after_layout(
    mut layout: GlassPanelLayout,
    card: LiveGlassBounds,
    previous: Rc<Cell<Option<GlassPanelLayout>>>,
) -> gpui::AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            layout.right_panel = layout.right_panel.and_then(|slot| {
                visible_card(
                    slot,
                    card.get().map(|bounds| f32::from(bounds.size.height)),
                    crate::readability::zoom_factor(),
                )
            });
            if previous.get() != Some(layout) {
                crate::macos_glass::sync_window_glass_panels(window, layout);
                previous.set(Some(layout));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT: GlassPanelRect = GlassPanelRect {
        x: 1018.0,
        y_top: 44.0,
        w: 448.0,
        h: 856.0,
    };

    #[test]
    fn compact_glass_stops_at_content_at_any_zoom() {
        for zoom in [0.75, 1.0, 1.25, 2.0] {
            for height in [482.0, 734.0] {
                let card = visible_card(SLOT, Some(height * zoom), zoom).unwrap();
                assert_eq!(card, GlassPanelRect { h: f64::from(height), ..SLOT });
            }
        }
    }

    #[test]
    fn missing_card_keeps_backdrop_and_tall_card_fits_window() {
        assert_eq!(visible_card(SLOT, None, 1.0), None);
        assert_eq!(visible_card(SLOT, Some(0.0), 1.0), None);
        assert_eq!(visible_card(SLOT, Some(1000.0), 1.0), Some(SLOT));
    }
}
