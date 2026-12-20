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

/// GPU-rendered top specular lens sheen for Liquid Glass floating cards on Windows & Linux.
/// Explicitly rounds both top corners (`inner_radius`) and insets 1px inside the card border so
/// zero square pixels ever bleed outside GPUI's rectangular `overflow_hidden` mask.
pub(crate) fn liquid_glass_specular_sheen(
    is_dark: bool,
    inner_radius: gpui::Pixels,
) -> gpui::Div {
    use gpui::{Styled as _, div, linear_color_stop, linear_gradient, px, rgba};
    let top = if is_dark { rgba(0xffffff07) } else { rgba(0xffffff2c) };
    let clear = rgba(0x00000000);
    div()
        .absolute()
        .top(px(1.))
        .left(px(1.))
        .right(px(1.))
        .h(crate::readability::ui_px(22.))
        .rounded_t(inner_radius)
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.0),
            linear_color_stop(clear, 1.0),
        ))
}

/// Builds the top and bottom curved refractive catch-light stroke paths for a Liquid Glass card
/// of outer `bounds` and logical corner radius `radius_px`, inset cleanly inside the 1px border.
pub(crate) fn build_liquid_glass_rim_arcs(
    bounds: gpui::Bounds<gpui::Pixels>,
    radius_px: f32,
) -> (Option<gpui::Path<gpui::Pixels>>, Option<gpui::Path<gpui::Pixels>>) {
    use gpui::{PathBuilder, point, px};
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w < 8.0 || h < 8.0 {
        return (None, None);
    }
    let inset = 0.75_f32;
    let x0 = f32::from(bounds.origin.x) + inset;
    let y0 = f32::from(bounds.origin.y) + inset;
    let x1 = f32::from(bounds.bottom_right().x) - inset;
    let y1 = f32::from(bounds.bottom_right().y) - inset;
    let max_r = ((x1 - x0) * 0.5).min((y1 - y0) * 0.5).max(0.0);
    let r = (radius_px - inset).clamp(0.0, max_r);
    const K: f32 = 0.552_284_75_f32;
    let k = K * r;
    let pt = |x: f32, y: f32| point(px(x), px(y));

    let top_arc = {
        let mut b = PathBuilder::stroke(px(1.25));
        if r > 0.25 {
            b.move_to(pt(x0, y0 + r));
            b.cubic_bezier_to(pt(x0 + r, y0), pt(x0, y0 + r - k), pt(x0 + r - k, y0));
            b.line_to(pt(x1 - r, y0));
            b.cubic_bezier_to(pt(x1, y0 + r), pt(x1 - r + k, y0), pt(x1, y0 + r - k));
        } else {
            b.move_to(pt(x0, y0));
            b.line_to(pt(x1, y0));
        }
        b.build().ok()
    };

    let bot_arc = {
        let mut b = PathBuilder::stroke(px(1.0));
        if r > 0.25 {
            b.move_to(pt(x0, y1 - r));
            b.cubic_bezier_to(pt(x0 + r, y1), pt(x0, y1 - r + k), pt(x0 + r - k, y1));
            b.line_to(pt(x1 - r, y1));
            b.cubic_bezier_to(pt(x1, y1 - r), pt(x1 - r + k, y1), pt(x1, y1 - r + k));
        } else {
            b.move_to(pt(x0, y1));
            b.line_to(pt(x1, y1));
        }
        b.build().ok()
    };

    (top_arc, bot_arc)
}

/// GPU-rendered macOS-parity refractive rim & inner bevel for Liquid Glass floating cards on
/// Windows 10/11 & Linux. Uses a concentrically rounded inner bevel and curved Bézier stroke arcs
/// (zero unrounded rectangular edge bars) so corners stay razor-clean at every DPI and zoom.
pub(crate) fn liquid_glass_specular_rim(
    is_dark: bool,
    outer_radius_logical: f32,
) -> gpui::Div {
    use gpui::{ParentElement as _, Styled as _, canvas, div, linear_color_stop, linear_gradient, px, rgba};
    let inner_r = concentric_radius(outer_radius_logical, 1.0);
    let inner_bevel = if is_dark { rgba(0xffffff0c) } else { rgba(0xffffff52) };
    let top_stroke = if is_dark { rgba(0xffffff28) } else { rgba(0xffffffb8) };
    let bot_stroke = if is_dark { rgba(0xffffff10) } else { rgba(0xffffff58) };
    let corner_glint = if is_dark { rgba(0xffffff05) } else { rgba(0xffffff20) };
    let clear = rgba(0x00000000);
    div()
        .absolute()
        .inset_0()
        // Subtle diagonal top-left specular catch-light matching macOS Liquid Glass without white wash.
        .child(
            div()
                .absolute()
                .inset(px(1.))
                .rounded(inner_r)
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(corner_glint, 0.0),
                    linear_color_stop(clear, 0.28),
                )),
        )
        // Soft luminous inner bevel (1px inset) rounded concentrically to match the card
        .child(
            div()
                .absolute()
                .inset(px(1.))
                .rounded(inner_r)
                .border_1()
                .border_color(inner_bevel),
        )
        // Curved top refractive catch-light & bottom caustic reflection following the rounded corners
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let radius_px = f32::from(crate::readability::ui_px(outer_radius_logical));
                    let (top_arc, bot_arc) = build_liquid_glass_rim_arcs(bounds, radius_px);
                    if let Some(path) = top_arc {
                        window.paint_path(path, top_stroke);
                    }
                    if let Some(path) = bot_arc {
                        window.paint_path(path, bot_stroke);
                    }
                },
            )
            .absolute()
            .inset_0(),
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

    #[test]
    fn liquid_glass_specular_sheen_and_rim_arcs_stay_concentrically_rounded() {
        use gpui::{Bounds, Styled as _, point, px, size};

        let inner_r = super::super::radius::panel_inner();
        for is_dark in [true, false] {
            let mut sheen = liquid_glass_specular_sheen(is_dark, inner_r);
            let corners = &sheen.style().corner_radii;
            assert_eq!(corners.top_left, Some(inner_r.into()));
            assert_eq!(corners.top_right, Some(inner_r.into()));
        }

        let panel = Bounds::new(point(px(8.), px(8.)), size(px(280.), px(780.)));
        let (top_arc, bot_arc) = build_liquid_glass_rim_arcs(panel, super::super::radius::PANEL);
        assert!(top_arc.is_some(), "expected curved top catch-light arc");
        assert!(bot_arc.is_some(), "expected curved bottom caustic arc");

        let tiny = Bounds::new(point(px(0.), px(0.)), size(px(4.), px(4.)));
        let (no_top, no_bot) = build_liquid_glass_rim_arcs(tiny, super::super::radius::PANEL);
        assert!(no_top.is_none() && no_bot.is_none());
    }
}
