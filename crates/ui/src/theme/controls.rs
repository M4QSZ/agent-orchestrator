//! Shared Cockpit and Cluster dimensions in logical pixels.
//! The body begins inside the panel border. Only nested rows add indentation.

/// Concentric corner radius for nested surfaces: `max(outer - inset, MICRO)` scaled by zoom.
/// Keeps child cards, inset rails, and media frames optically parallel to their parent frame.
#[inline]
pub(crate) fn concentric_radius(outer_logical: f32, inset_logical: f32) -> gpui::Pixels {
    let inner = (outer_logical - inset_logical.max(0.0)).max(super::radius::MICRO);
    crate::readability::ui_px(inner)
}

/// Translucent alpha border for nested cards and surfaces across dark, light, and glass themes,
/// falling back to a solid high-contrast border when High Contrast mode is active.
#[inline]
pub(crate) fn surface_border(p: &super::ActivePalette) -> gpui::Rgba {
    if p.high_contrast {
        p.border
    } else if p.glass {
        p.glass_border()
    } else {
        p.hairline
    }
}

/// Applies squircle corner smoothing on macOS and Linux while preserving crisp
/// standard Fluent rounding on Windows.
#[inline]
pub(crate) fn platform_smoothing(el: gpui::Div) -> gpui::Div {
    use gpui::{Styled as _, prelude::FluentBuilder as _};
    el.when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
}

/// Shared inset surface for Appearance and Accessibility. Let the parent modal
/// supply glass and use its opaque fallback when high contrast is enabled.
pub(crate) fn settings_surface(card: gpui::Div) -> gpui::Div {
    use gpui::Styled;
    let p = super::current_palette();
    platform_smoothing(
        card.p_3()
            .rounded(super::radius::surface())
            .bg(if p.is_dark && !p.high_contrast { p.row_hover } else { p.pill_bg })
            .border_1()
            .border_color(surface_border(&p)),
    )
}

/// GPU-rendered top specular lens sheen for Liquid Glass floating cards on Windows 10/11 & Linux.
/// Placed behind card content (non-interactive) to replicate the subtle curved-glass catch-light
/// of macOS `NSGlassEffectView` without obscuring text or blocking pointer events.
pub(crate) fn liquid_glass_specular_sheen(is_dark: bool) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _, div, linear_color_stop, linear_gradient, rgba};
    let top = if is_dark { rgba(0xffffff1a) } else { rgba(0xffffff62) };
    let mid = if is_dark { rgba(0xffffff06) } else { rgba(0xffffff1c) };
    let clear = rgba(0x00000000);
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(crate::readability::ui_px(56.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.0),
            linear_color_stop(clear, 1.0),
        ))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(crate::readability::ui_px(24.))
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(mid, 0.0),
                    linear_color_stop(clear, 1.0),
                )),
        )
}

/// GPU-rendered refractive rim & inner bevel for Liquid Glass floating cards on Windows 10/11 & Linux.
/// Non-interactive (zero hitboxes) so all clicks and drags pass through unimpeded.
pub(crate) fn liquid_glass_specular_rim(is_dark: bool, radius: gpui::Pixels) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _, div, linear_color_stop, linear_gradient, px, rgba};
    let clear = rgba(0x00000000);
    let top_peak = if is_dark { rgba(0xffffff74) } else { rgba(0xffffffd8) };
    let top_edge = if is_dark { rgba(0xffffff18) } else { rgba(0xffffff44) };
    let bot_peak = if is_dark { rgba(0xffffff2c) } else { rgba(0xffffff84) };
    let side_peak = if is_dark { rgba(0xffffff30) } else { rgba(0xffffff70) };
    let inner_bevel = if is_dark { rgba(0xffffff18) } else { rgba(0xffffff4c) };
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .overflow_hidden()
        // Soft luminous inner bevel (1px inset) for physical glass thickness
        .child(
            div()
                .absolute()
                .inset(px(1.))
                .rounded((radius - px(1.)).max(px(0.)))
                .border_1()
                .border_color(inner_bevel),
        )
        // Bright top specular catch-light bar (two mirrored halves peaking near top-center-left)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(1.))
                .flex()
                .child(
                    div().w_1_2().h_full().bg(linear_gradient(
                        90.,
                        linear_color_stop(top_edge, 0.0),
                        linear_color_stop(top_peak, 1.0),
                    )),
                )
                .child(
                    div().w_1_2().h_full().bg(linear_gradient(
                        90.,
                        linear_color_stop(top_peak, 0.0),
                        linear_color_stop(top_edge, 1.0),
                    )),
                ),
        )
        // Subtle left-edge refractive catch-light fading smoothly down the card
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .bottom_0()
                .w(px(1.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(side_peak, 0.0),
                    linear_color_stop(clear, 0.65),
                )),
        )
        // Soft bottom caustic reflection rim
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(1.))
                .flex()
                .child(
                    div().w_1_2().h_full().bg(linear_gradient(
                        90.,
                        linear_color_stop(clear, 0.0),
                        linear_color_stop(bot_peak, 1.0),
                    )),
                )
                .child(
                    div().w_1_2().h_full().bg(linear_gradient(
                        90.,
                        linear_color_stop(bot_peak, 0.0),
                        linear_color_stop(clear, 1.0),
                    )),
                ),
        )
}

pub(crate) const HEADER_INSET: f32 = 14.;
pub(crate) const HEADER_CTRL_SIZE: f32 = 26.;
pub(crate) const CAPTION_TOP: f32 = 13.;
pub(crate) const CAPTION_WIDTH: f32 = 28.;
pub(crate) const CAPTION_GAP: f32 = 2.;

// Win32 requests a hit before it delivers the next pointer position to GPUI.
// Replayed GPUI frames can also lack window-control metadata. Use the actual
// client coordinates of this message, including when the window is zoomed.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn caption_at(x: i32, y: i32, width: i32, dpi: u32) -> Option<gpui::WindowControlArea> {
    use gpui::WindowControlArea::{Close, Max, Min};
    let physical = |dip: f32| (dip * dpi as f32 / 96.).round() as i32;
    if !(physical(CAPTION_TOP)..physical(CAPTION_TOP + HEADER_CTRL_SIZE)).contains(&y) {
        return None;
    }
    for (index, action) in [Close, Max, Min].into_iter().enumerate() {
        let right = HEADER_INSET + index as f32 * (CAPTION_WIDTH + CAPTION_GAP);
        if (width - physical(right + CAPTION_WIDTH)..width - physical(right)).contains(&x) {
            return Some(action);
        }
    }
    None
}

#[test]
fn caption_buttons_keep_their_own_hit_areas_after_dpi_and_size_changes() {
    use gpui::WindowControlArea::{Close, Max, Min};
    for dpi in [96, 120, 144, 168, 192, 240] {
        for width in [390, 680, 1366, 1920, 3440] {
            let scaled = |v: i32| (v * dpi + 48) / 96;
            let at = |right, top| caption_at(width - scaled(right), scaled(top), width, dpi as u32);
            for (right, action) in [(28, Close), (58, Max), (88, Min)] {
                for x in [right - 11, right, right + 11] {
                    for y in [15, 26, 37] {
                        assert_eq!(at(x, y), Some(action));
                    }
                }
                assert_eq!(at(right, 5), None);
                assert_eq!(at(right, 42), None);
            }
            for gap in [2, 43, 73, 104] {
                assert_eq!(at(gap, 26), None);
            }
        }
    }
}

pub(crate) const HEADER_ICON_SIZE: f32 = 14.;
pub(crate) const HEADER_HEIGHT: f32 = 36.;
pub(crate) const BODY_INSET: f32 = 10.;
pub(crate) const ACTION_CENTER: f32 = HEADER_INSET + HEADER_CTRL_SIZE / 2.;
pub(crate) const ACTION_SIZE: f32 = 20.;
pub(crate) const ACTION_PAD: f32 = inset(ACTION_SIZE);
pub(crate) const NAV_ICON: f32 = HEADER_ICON_SIZE;
pub(crate) const ICON_PAD: f32 = inset(NAV_ICON);
pub(crate) const ICON_GAP: f32 = 10.;
pub(crate) const LABEL_X: f32 = ACTION_CENTER + NAV_ICON / 2. + ICON_GAP;
pub(crate) const ROW_H: f32 = 30.;
pub(crate) const PILL_H: f32 = 34.;
pub(crate) const PILL_GAP: f32 = 6.;
// Account for the one-pixel border on both sides of a sidebar pill.
pub(crate) const PILL_ICON_PAD: f32 = ICON_PAD - 1.;
pub(crate) const PILL_ACTION_PAD: f32 = inset(HEADER_CTRL_SIZE) - 1.;
pub(crate) const ROW_GAP: f32 = 2.;
pub(crate) const CAPTION: f32 = 11.;
pub(crate) const MENU_ROW: f32 = 36.;
pub(crate) const MENU_ICON: f32 = 16.;
pub(crate) const MENU_GAP: f32 = 10.;
pub(crate) const PICKER_H: f32 = 44.;

/// Primary action, drafts shortcut and assistant share the same geometry and hover.
/// Its one-pixel border counts towards the icon and action column insets.
pub(crate) fn sidebar_pill(active: bool) -> gpui::Div {
    use gpui::{InteractiveElement as _, Styled as _};
    let pal = super::current_palette();
    gpui_kit::component::h_flex()
        .w_full()
        .min_w_0()
        .h(crate::readability::ui_px(PILL_H))
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(if active { pal.row_active_border } else { pal.hairline })
        .bg(if active { pal.row_active } else { pal.pill_bg })
        .hover(move |s| s.bg(pal.pill_active_bg))
}

pub(crate) const fn inset(size: f32) -> f32 {
    ACTION_CENTER - BODY_INSET - size / 2.
}

pub(crate) const fn label_gap(size: f32) -> f32 {
    LABEL_X - ACTION_CENTER - size / 2.
}


/// The keyboard and pointer share the same on-screen glass range.
pub(crate) fn opacity_key(current: u8, key: &str) -> Option<u8> {
    use super::{MAX_GLASS_OPACITY_PCT as MAX, MIN_GLASS_OPACITY_PCT as MIN};
    let next = match key {
        "home" => MIN,
        "end" => MAX,
        "left" | "down" => current.saturating_sub(1),
        "right" | "up" => current.saturating_add(1),
        "pageup" => current.saturating_add(5),
        "pagedown" => current.saturating_sub(5),
        _ => return None,
    };
    Some(next.clamp(MIN, MAX))
}

#[test]
fn opacity_keyboard_stays_in_range_and_leaves_navigation_keys_alone() {
    assert_eq!(opacity_key(55, "left"), Some(54));
    assert_eq!(opacity_key(55, "up"), Some(56));
    assert_eq!(opacity_key(55, "home"), Some(20));
    assert_eq!(opacity_key(55, "end"), Some(95));
    assert_eq!(opacity_key(20, "down"), Some(20));
    assert_eq!(opacity_key(95, "right"), Some(95));
    assert_eq!(opacity_key(93, "pageup"), Some(95));
    assert_eq!(opacity_key(23, "pagedown"), Some(20));
    assert_eq!(opacity_key(55, "tab"), None);
    assert_eq!(opacity_key(55, "escape"), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_pills_keep_the_same_height_radius_and_columns_when_selected() {
        use gpui::{Styled as _, div, px};

        let height = 34.;
        let mut expected = div().h(px(height)).rounded_full();
        for active in [false, true] {
            let mut pill = sidebar_pill(active);
            assert_eq!(pill.style().size.height, expected.style().size.height);
            let corners = &pill.style().corner_radii;
            let round = &expected.style().corner_radii;
            assert_eq!(corners.top_left, round.top_left);
            assert_eq!(corners.top_right, round.top_right);
            assert_eq!(corners.bottom_left, round.bottom_left);
            assert_eq!(corners.bottom_right, round.bottom_right);
        }
        assert_eq!(PILL_GAP, 6.);
        assert!(HEADER_CTRL_SIZE <= height - 2.);
        let icon = BODY_INSET + 1. + PILL_ICON_PAD;
        assert_eq!(icon + NAV_ICON / 2., ACTION_CENTER);
        assert_eq!(icon + NAV_ICON + ICON_GAP, LABEL_X);
        assert_eq!(BODY_INSET + 1. + PILL_ACTION_PAD + HEADER_CTRL_SIZE / 2., ACTION_CENTER);
    }

    #[test]
    fn sidebar_columns_stay_symmetric() {
        for width in [244., 260., 280., 420.] {
            for size in [NAV_ICON, ACTION_SIZE, 22., HEADER_CTRL_SIZE, 28.] {
                for border in [0., 1.] {
                    let padding = inset(size) - border;
                    let edge = BODY_INSET + border + padding;
                    assert!(padding >= 0.);
                    assert_eq!(edge + size / 2., ACTION_CENTER);
                    assert_eq!(edge + size + label_gap(size), LABEL_X);
                    assert_eq!(width - edge - size / 2., width - ACTION_CENTER);
                }
            }
        }
    }

    #[test]
    fn concentric_radius_tracks_nested_insets_and_clamps_to_micro() {
        assert_eq!(
            concentric_radius(super::super::radius::PANEL, 8.0),
            super::super::radius::control()
        );
        assert_eq!(
            concentric_radius(super::super::radius::SURFACE, 4.0),
            super::super::radius::control()
        );
        assert_eq!(
            concentric_radius(super::super::radius::CONTROL, 2.0),
            super::super::radius::compact()
        );
        assert_eq!(
            concentric_radius(super::super::radius::COMPACT, 24.0),
            super::super::radius::micro()
        );
    }

    #[test]
    fn surface_border_uses_alpha_across_dark_light_and_glass_and_solid_in_high_contrast() {
        let mut p = super::super::current_palette();
        p.high_contrast = false;
        p.glass = false;
        let opaque_bd = surface_border(&p);
        assert!(opaque_bd.alpha > 0.0 && opaque_bd.alpha < 1.0);

        p.glass = true;
        for is_dark in [true, false] {
            p.is_dark = is_dark;
            let glass_bd = surface_border(&p);
            assert!(glass_bd.alpha > 0.0 && glass_bd.alpha < 1.0);
        }

        p.high_contrast = true;
        let hc_bd = surface_border(&p);
        assert_eq!(
            (hc_bd.red, hc_bd.green, hc_bd.blue, hc_bd.alpha),
            (p.border.red, p.border.green, p.border.blue, p.border.alpha)
        );
    }
}
