//! Full-app click-through warm/yellow light filter (blue-light reduction overlay).

use gpui::{AnyElement, IntoElement as _, Styled as _, div};
use orchestrator_runtime::app_settings::{
    MAX_WARM_FILTER_PCT, MIN_WARM_FILTER_PCT, clamp_warm_filter_pct,
};

pub(crate) const WARM_FILTER_PRESETS: &[(u8, &str, &str)] = &[
    (25, "Soft", "Suave"),
    (45, "Medium", "Medio"),
    (75, "Night", "Noche"),
    (100, "Max", "Máx"),
];

/// Warm golden-amber tint (`#FFB033`) scaled for eye comfort without washing out contrast.
pub(crate) fn warm_filter_rgba(pct: u8, is_dark: bool) -> gpui::Rgba {
    let pct = clamp_warm_filter_pct(pct);
    let span = f32::from(MAX_WARM_FILTER_PCT - MIN_WARM_FILTER_PCT).max(1.0);
    let t = (f32::from(pct - MIN_WARM_FILTER_PCT) / span).clamp(0.0, 1.0);
    let alpha = if is_dark {
        0.03 + t * 0.17
    } else {
        0.04 + t * 0.22
    };
    gpui::Rgba::new(1.0, 0.69, 0.20, alpha)
}

/// Click-through full-window warm light overlay painted above workspace, modals, and popovers.
/// Intentionally omits `.occlude()` and input listeners so all pointer/scroll events pass through.
pub(crate) fn render_warm_filter_overlay(
    enabled: bool,
    pct: u8,
    is_dark: bool,
) -> Option<AnyElement> {
    if !enabled {
        return None;
    }
    let tint = warm_filter_rgba(pct, is_dark);
    Some(
        gpui::deferred(div().absolute().inset_0().bg(tint))
            .priority(10_000)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_filter_alpha_scales_monotonically_within_legible_bounds() {
        let low_dark = warm_filter_rgba(10, true);
        let mid_dark = warm_filter_rgba(50, true);
        let max_dark = warm_filter_rgba(100, true);
        assert!(low_dark.alpha < mid_dark.alpha && mid_dark.alpha < max_dark.alpha);
        assert!(low_dark.alpha >= 0.02 && max_dark.alpha <= 0.21);

        let low_light = warm_filter_rgba(10, false);
        let max_light = warm_filter_rgba(100, false);
        assert!(low_light.alpha < max_light.alpha);
        assert!(max_light.alpha > max_dark.alpha && max_light.alpha <= 0.27);
        assert!(low_dark.red > low_dark.green && low_dark.green > low_dark.blue);
    }

    #[test]
    fn warm_filter_clamps_out_of_range_inputs() {
        assert_eq!(warm_filter_rgba(0, true), warm_filter_rgba(40, true));
        assert_eq!(warm_filter_rgba(5, false), warm_filter_rgba(10, false));
        assert_eq!(warm_filter_rgba(250, true), warm_filter_rgba(100, true));
    }
}
