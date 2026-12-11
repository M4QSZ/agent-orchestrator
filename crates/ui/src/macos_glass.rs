//! Native macOS frosted glass (`NSGlassEffectView` + CoreAnimation cutout backdrop)
//! with cross-platform window backdrop routing for Windows (DWM/WCA Acrylic) and Linux.
//!
//! Architecture:
//! - Bottom layer (`bg_view`): pure CoreAnimation solid `bg_hex` layer (`cornerRadius = 26pt`
//!   windowed / `0pt` fullscreen) with an even-odd `CAShapeLayer` mask punching rounded-rect
//!   (`18pt`) holes ONLY where the floating sidebar and right panel sit.
//!   -> Center chat, outer 8pt gutters, and rounded corner triangles share ONE 100% unified
//!      translucent canvas with zero seam and minimal GPU overhead.
//! - Glass layer (`container_view`): `NSGlassEffectContainerView` hosting ONLY `sidebar_glass`
//!   and `right_glass` (`NSGlassEffectView`) positioned directly inside the punched-out holes
//!   with theme-tinted frosted legibility across the full `55%..=95%` opacity slider range.

use gpui::WindowBackgroundAppearance;

/// Top-left-origin panel rectangle in logical viewport points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlassPanelRect {
    pub(crate) x: f64,
    pub(crate) y_top: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// Logical geometry of the floating panels for native macOS `NSGlassEffectView` sync.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlassPanelLayout {
    pub(crate) viewport_w: f64,
    pub(crate) viewport_h: f64,
    pub(crate) sidebar: Option<GlassPanelRect>,
    pub(crate) chat: Option<GlassPanelRect>,
    pub(crate) right_panel: Option<GlassPanelRect>,
    /// Width of docked left sidebar gutter (`0.0` when closed/overlay).
    pub(crate) left_gutter_w: f64,
    /// Width of docked right panel gutter (`0.0` when closed).
    pub(crate) right_gutter_w: f64,
    /// Height of top dark frosted header scrim (`0.0` if disabled).
    pub(crate) top_scrim_h: f64,
    /// Height of bottom composer fade (`0.0` when welcome hero / no turns).
    pub(crate) bottom_scrim_h: f64,
    /// Max bottom alpha (`0.0..=1.0`) matching the chat composer scrim.
    pub(crate) bottom_scrim_alpha: f64,
}

/// Returns `true` when running on a macOS version with native `NSGlassEffectView` available.
pub(crate) fn has_native_glass_view() -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::sync::OnceLock;

        unsafe extern "C" {
            fn objc_getClass(name: *const c_char) -> *mut c_void;
        }

        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        *AVAILABLE.get_or_init(|| unsafe { !objc_getClass(c"NSGlassEffectView".as_ptr()).is_null() })
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Applies native frosted glass (macOS unified cutout backdrop + per-panel `NSGlassEffectView`,
/// Windows DWM/WCA Acrylic, or Linux compositor blur) to the given GPUI window.
pub(crate) fn apply_window_glass(
    window: &mut gpui::Window,
    glass: bool,
    glass_opacity_pct: u8,
    is_dark: bool,
    bg_hex: u32,
) {
    #[cfg(target_os = "macos")]
    {
        if !glass {
            remove_macos_glass_view(window);
            sync_macos_window_appearance(window, is_dark);
            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
            return;
        }
        if has_native_glass_view() {
            window.set_background_appearance(WindowBackgroundAppearance::Transparent);
            sync_macos_window_appearance(window, is_dark);
            upsert_macos_glass_view(window, glass_opacity_pct, bg_hex);
            return;
        }
        sync_macos_window_appearance(window, is_dark);
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
    }
    #[cfg(target_os = "windows")]
    {
        // Always use Transparent on Windows so DirectComposition keeps an alpha-capable
        // swapchain for both WebView2 and full-window glass, and let `windows_shell`
        // configure DWM Acrylic (Win11) or WCA Acrylic (Win10) without GPUI stacking
        // a second conflicting WCA policy on top of Windows 11 DWM.
        window.set_background_appearance(WindowBackgroundAppearance::Transparent);
        crate::windows_shell::apply_windows_glass(
            glass,
            glass_opacity_pct,
            is_dark,
            bg_hex,
            window.is_window_active(),
        );
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (glass_opacity_pct, is_dark, bg_hex);
        window.set_background_appearance(if glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        });
    }
}

/// Synchronizes the native per-panel `NSGlassEffectView` frames and backdrop cutout holes.
pub(crate) fn sync_window_glass_panels(window: &gpui::Window, layout: GlassPanelLayout) {
    #[cfg(target_os = "macos")]
    {
        if !has_native_glass_view() {
            return;
        }
        update_macos_glass_panels(window, layout);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, layout);
    }
}

/// Keeps the backdrop outer corner radius aligned with windowed (26pt) vs fullscreen (0pt).
pub(crate) fn sync_window_glass_fullscreen(window: &gpui::Window, is_fullscreen: bool) {
    #[cfg(target_os = "macos")]
    {
        if !has_native_glass_view() {
            return;
        }
        update_macos_glass_corner_radius(
            window,
            if is_fullscreen { 0.0 } else { crate::theme::radius::WINDOW as f64 },
        );
    }
    #[cfg(target_os = "windows")]
    {
        let _ = window;
        crate::windows_shell::sync_windows_glass_fullscreen(is_fullscreen);
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (window, is_fullscreen);
    }
}

/// Synchronizes outer rounded window geometry with the platform compositor and returns
/// `(outer_radius_dip, use_ios_smoothing)`:
/// - macOS / Linux CSD: `(26.0, true)` when windowed, `(0.0, false)` in fullscreen.
/// - Windows 11: `(8.0, false)` matching hardware-antialiased `DWMWCP_ROUND` (zero halo/notches).
/// - Windows 10: `(10.0, false)` matching `legacy_frame` client clip.
pub(crate) fn sync_window_rounded_region(
    logical_w: f32,
    logical_h: f32,
    is_fullscreen: bool,
) -> (f32, bool) {
    #[cfg(target_os = "windows")]
    {
        crate::windows_shell::sync_windows_rounded_region(logical_w, logical_h, is_fullscreen)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (logical_w, logical_h);
        if is_fullscreen {
            (0.0, false)
        } else {
            (crate::theme::radius::WINDOW, true)
        }
    }
}

/// Synchronizes inactive-window solid backdrop mode (frees GPU IOSurfaces when unfocused).
pub(crate) fn sync_window_glass_active(window: &gpui::Window, is_active: bool) {
    #[cfg(target_os = "macos")]
    {
        if !has_native_glass_view() {
            return;
        }
        update_macos_glass_active(window, is_active);
    }
    #[cfg(target_os = "windows")]
    {
        let _ = window;
        crate::windows_shell::sync_windows_glass_active(is_active);
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (window, is_active);
    }
}

/// Removes and releases any attached native glass views before window close.
pub(crate) fn cleanup_window_glass(window: &gpui::Window) {
    #[cfg(target_os = "macos")]
    {
        remove_macos_glass_view(window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{GlassPanelLayout, GlassPanelRect};
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void};
    use std::sync::{LazyLock, Mutex};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGColorCreateSRGB(red: f64, green: f64, blue: f64, alpha: f64) -> *mut c_void;
        fn CGColorRelease(color: *mut c_void);
        fn CGPathCreateMutable() -> *mut c_void;
        fn CGPathAddRect(path: *mut c_void, m: *const c_void, rect: NSRect);
        fn CGPathAddRoundedRect(
            path: *mut c_void,
            m: *const c_void,
            rect: NSRect,
            corner_width: f64,
            corner_height: f64,
        );
        fn CGPathRelease(path: *mut c_void);
    }

    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    const PANEL_CORNER_RADIUS: f64 = crate::theme::radius::PANEL as f64;

    struct WindowGlassStack {
        /// Container `NSView` carrying corner radius + even-odd `CAShapeLayer` cutouts
        /// punched strictly behind the floating sidebar & right panel.
        bg_view: usize,
        /// Native behind-window `NSVisualEffectView` inside `bg_view` giving the main chat
        /// canvas genuine frosted translucency when windowed (hidden in fullscreen).
        bg_blur_view: usize,
        /// Translucent theme-colored `NSView` over `bg_blur_view` modulated by the Clear→Tinted slider.
        bg_tint_view: usize,
        /// Retained `CAShapeLayer` mask attached to `bg_view.layer`.
        bg_mask_layer: usize,
        /// Retained `CAGradientLayer` sublayers inside `bg_tint_view.layer` (already masked out of
        /// floating glass panels by `bg_mask_layer`) so top & bottom chat scrims continue seamlessly
        /// across the 8pt/4pt outer gutters around sidebar & right panel with zero vertical seam.
        gutter_scrims: [usize; 4],
        /// `NSGlassEffectContainerView` coordinating sibling frosted glass panels.
        container_view: usize,
        /// Plain `NSView` assigned as `container_view.contentView` hosting sidebar & right glass.
        container_host: usize,
        /// Floating left sidebar `NSGlassEffectView`.
        sidebar_glass: usize,
        /// Floating right side panel `NSGlassEffectView`.
        right_glass: usize,
        /// Last applied opacity percentage (55..=95) and theme background hex.
        last_opacity_pct: u8,
        last_bg_hex: u32,
        /// Cached last applied window outer corner radius.
        last_window_radius: Option<f64>,
        /// Cached last applied window active/focused state (inactive -> solid backdrop).
        last_is_active: bool,
        /// Cached last applied panel layout.
        last_layout: Option<GlassPanelLayout>,
    }

    static GLASS_VIEWS: LazyLock<Mutex<HashMap<usize, WindowGlassStack>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    fn resolve_ns_view_and_window(window: &gpui::Window) -> Option<(*mut c_void, *mut c_void)> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return None;
        };
        let ns_view = appkit.ns_view.as_ptr();
        if ns_view.is_null() {
            return None;
        }
        unsafe {
            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let ns_window = send_0(ns_view, sel_registerName(c"window".as_ptr()));
            if ns_window.is_null() {
                None
            } else {
                Some((ns_view, ns_window))
            }
        }
    }

    unsafe fn apply_layer_corner_radius(view: *mut c_void, radius: f64) {
        unsafe {
            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            send_set_bool(view, sel_registerName(c"setWantsLayer:".as_ptr()), 1);
            let layer = send_0(view, sel_registerName(c"layer".as_ptr()));
            if layer.is_null() {
                return;
            }
            send_set_f64(layer, sel_registerName(c"setCornerRadius:".as_ptr()), radius);
            send_set_bool(
                layer,
                sel_registerName(c"setMasksToBounds:".as_ptr()),
                if radius > 0.0 { 1 } else { 0 },
            );
            let set_curve = sel_registerName(c"setCornerCurve:".as_ptr());
            let responds_sel = sel_registerName(c"respondsToSelector:".as_ptr());
            if send_responds(layer, responds_sel, set_curve) != 0 {
                let ns_string_cls = objc_getClass(c"NSString".as_ptr());
                if !ns_string_cls.is_null() {
                    let continuous = send_cstr(
                        ns_string_cls,
                        sel_registerName(c"stringWithUTF8String:".as_ptr()),
                        c"continuous".as_ptr(),
                    );
                    if !continuous.is_null() {
                        send_set_ptr(layer, set_curve, continuous);
                    }
                }
            }
        }
    }

    unsafe fn set_bg_view_color(view: *mut c_void, bg_hex: u32, alpha: f64) {
        unsafe {
            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            send_set_bool(view, sel_registerName(c"setWantsLayer:".as_ptr()), 1);
            let layer = send_0(view, sel_registerName(c"layer".as_ptr()));
            if layer.is_null() {
                return;
            }
            let r = f64::from((bg_hex >> 16) & 0xff) / 255.0;
            let g = f64::from((bg_hex >> 8) & 0xff) / 255.0;
            let b = f64::from(bg_hex & 0xff) / 255.0;
            let cg = CGColorCreateSRGB(r, g, b, alpha.clamp(0.0, 1.0));
            if !cg.is_null() {
                send_set_ptr(layer, sel_registerName(c"setBackgroundColor:".as_ptr()), cg);
                CGColorRelease(cg);
            }
        }
    }

    unsafe fn set_bg_mask_attached(bg_view: *mut c_void, mask_layer: *mut c_void, attached: bool) {
        unsafe {
            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let layer = send_0(bg_view, sel_registerName(c"layer".as_ptr()));
            if !layer.is_null() {
                send_set_ptr(
                    layer,
                    sel_registerName(c"setMask:".as_ptr()),
                    if attached { mask_layer } else { std::ptr::null_mut() },
                );
            }
        }
    }

    unsafe fn collapse_and_hide_view(view: *mut c_void) {
        unsafe {
            if view.is_null() {
                return;
            }
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            send_set_frame(
                view,
                sel_registerName(c"setFrame:".as_ptr()),
                NSRect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.0,
                    h: 0.0,
                },
            );
            send_set_bool(view, sel_registerName(c"setHidden:".as_ptr()), 1);
        }
    }

    unsafe fn update_gutter_scrims(
        bg_tint_view: *mut c_void,
        gutter_scrims: [usize; 4],
        layout: Option<GlassPanelLayout>,
        bg_hex: u32,
        is_fullscreen: bool,
    ) {
        unsafe {
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_point: unsafe extern "C" fn(*mut c_void, *mut c_void, CGPoint) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_is_flipped: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());
            let send_array: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *const *mut c_void,
                usize,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let send_num: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());

            let set_hidden_sel = sel_registerName(c"setHidden:".as_ptr());
            if is_fullscreen || bg_tint_view.is_null() {
                for ptr in gutter_scrims {
                    if ptr != 0 {
                        send_set_bool(ptr as *mut c_void, set_hidden_sel, 1);
                    }
                }
                return;
            }
            let Some(layout) = layout else {
                for ptr in gutter_scrims {
                    if ptr != 0 {
                        send_set_bool(ptr as *mut c_void, set_hidden_sel, 1);
                    }
                }
                return;
            };

            let ns_array_cls = objc_getClass(c"NSArray".as_ptr());
            let ns_num_cls = objc_getClass(c"NSNumber".as_ptr());
            if ns_array_cls.is_null() || ns_num_cls.is_null() {
                return;
            }

            let flipped = send_is_flipped(bg_tint_view, sel_registerName(c"isFlipped".as_ptr())) != 0;
            let start_pt = if flipped {
                CGPoint { x: 0.5, y: 0.0 }
            } else {
                CGPoint { x: 0.5, y: 1.0 }
            };
            let end_pt = if flipped {
                CGPoint { x: 0.5, y: 1.0 }
            } else {
                CGPoint { x: 0.5, y: 0.0 }
            };

            let r = f64::from((bg_hex >> 16) & 0xff) / 255.0;
            let g = f64::from((bg_hex >> 8) & 0xff) / 255.0;
            let b = f64::from(bg_hex & 0xff) / 255.0;

            let arr_sel = sel_registerName(c"arrayWithObjects:count:".as_ptr());
            let num_sel = sel_registerName(c"numberWithDouble:".as_ptr());
            let set_frame_sel = sel_registerName(c"setFrame:".as_ptr());
            let set_colors_sel = sel_registerName(c"setColors:".as_ptr());
            let set_locs_sel = sel_registerName(c"setLocations:".as_ptr());
            let set_start_sel = sel_registerName(c"setStartPoint:".as_ptr());
            let set_end_sel = sel_registerName(c"setEndPoint:".as_ptr());

            let top_h = layout.top_scrim_h.max(0.0);
            let bot_h = layout.bottom_scrim_h.max(0.0);
            let bot_a = layout.bottom_scrim_alpha.clamp(0.0, 1.0);
            let vp_w = layout.viewport_w.max(1.0);
            let vp_h = layout.viewport_h.max(1.0);

            // Top dark frosted gradient stops: matches render_root.rs 3-band piecewise fade exactly.
            let top_compact = top_h <= 46.0;
            let top_alphas = if top_compact {
                [0.92, 0.80, 0.36, 0.0]
            } else {
                [0.92, 0.78, 0.28, 0.0]
            };
            let top_loc_vals = if top_compact {
                [0.0, 0.55, 0.80, 1.0]
            } else {
                [0.0, 0.50, 0.75, 1.0]
            };
            let top_cg = [
                CGColorCreateSRGB(r, g, b, top_alphas[0]),
                CGColorCreateSRGB(r, g, b, top_alphas[1]),
                CGColorCreateSRGB(r, g, b, top_alphas[2]),
                CGColorCreateSRGB(r, g, b, top_alphas[3]),
            ];
            let top_colors_arr = send_array(ns_array_cls, arr_sel, top_cg.as_ptr(), 4);
            let top_nums = [
                send_num(ns_num_cls, num_sel, top_loc_vals[0]),
                send_num(ns_num_cls, num_sel, top_loc_vals[1]),
                send_num(ns_num_cls, num_sel, top_loc_vals[2]),
                send_num(ns_num_cls, num_sel, top_loc_vals[3]),
            ];
            let top_locs_arr = send_array(ns_array_cls, arr_sel, top_nums.as_ptr(), 4);

            // Bottom composer fade stops: matches main_chat.rs `bottom_fade` exactly.
            let bot_cg = [
                CGColorCreateSRGB(r, g, b, 0.0),
                CGColorCreateSRGB(r, g, b, bot_a),
            ];
            let bot_colors_arr = send_array(ns_array_cls, arr_sel, bot_cg.as_ptr(), 2);
            let bot_nums = [
                send_num(ns_num_cls, num_sel, 0.0),
                send_num(ns_num_cls, num_sel, 1.0),
            ];
            let bot_locs_arr = send_array(ns_array_cls, arr_sel, bot_nums.as_ptr(), 2);

            let top_y = if flipped { 0.0 } else { (vp_h - top_h).max(0.0) };
            let bot_y = if flipped { (vp_h - bot_h).max(0.0) } else { 0.0 };

            let left_w = layout.left_gutter_w.clamp(0.0, vp_w);
            let right_w = layout.right_gutter_w.clamp(0.0, vp_w);

            let apply_one = |ptr: usize,
                             show: bool,
                             rect: NSRect,
                             colors: *mut c_void,
                             locs: *mut c_void| {
                if ptr == 0 {
                    return;
                }
                let layer = ptr as *mut c_void;
                if show && rect.w >= 1.0 && rect.h >= 1.0 {
                    send_set_frame(layer, set_frame_sel, rect);
                    send_set_point(layer, set_start_sel, start_pt);
                    send_set_point(layer, set_end_sel, end_pt);
                    send_set_ptr(layer, set_colors_sel, colors);
                    send_set_ptr(layer, set_locs_sel, locs);
                    send_set_bool(layer, set_hidden_sel, 0);
                } else {
                    send_set_bool(layer, set_hidden_sel, 1);
                }
            };

            apply_one(
                gutter_scrims[0],
                left_w >= 1.0 && top_h >= 1.0,
                NSRect { x: 0.0, y: top_y, w: left_w, h: top_h },
                top_colors_arr,
                top_locs_arr,
            );
            apply_one(
                gutter_scrims[1],
                left_w >= 1.0 && bot_h >= 1.0 && bot_a > 0.001,
                NSRect { x: 0.0, y: bot_y, w: left_w, h: bot_h },
                bot_colors_arr,
                bot_locs_arr,
            );
            apply_one(
                gutter_scrims[2],
                right_w >= 1.0 && top_h >= 1.0,
                NSRect { x: (vp_w - right_w).max(0.0), y: top_y, w: right_w, h: top_h },
                top_colors_arr,
                top_locs_arr,
            );
            apply_one(
                gutter_scrims[3],
                right_w >= 1.0 && bot_h >= 1.0 && bot_a > 0.001,
                NSRect { x: (vp_w - right_w).max(0.0), y: bot_y, w: right_w, h: bot_h },
                bot_colors_arr,
                bot_locs_arr,
            );

            for cg in top_cg {
                if !cg.is_null() {
                    CGColorRelease(cg);
                }
            }
            for cg in bot_cg {
                if !cg.is_null() {
                    CGColorRelease(cg);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn apply_glass_appearance_params(
        bg_view: *mut c_void,
        bg_blur_view: *mut c_void,
        bg_tint_view: *mut c_void,
        bg_mask_layer: *mut c_void,
        gutter_scrims: [usize; 4],
        container_host: *mut c_void,
        sidebar_glass: *mut c_void,
        right_glass: *mut c_void,
        color_cls: *mut c_void,
        glass_opacity_pct: u8,
        bg_hex: u32,
        is_fullscreen: bool,
        is_active: bool,
        last_layout: Option<GlassPanelLayout>,
    ) {
        unsafe {
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_is_flipped: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let t = f64::from(crate::theme::glass_opacity_t(glass_opacity_pct));
            let r = f64::from((bg_hex >> 16) & 0xff) / 255.0;
            let g = f64::from((bg_hex >> 8) & 0xff) / 255.0;
            let b = f64::from(bg_hex & 0xff) / 255.0;
            let is_light = (0.2126 * r + 0.7152 * g + 0.0722 * b) > 0.5;
            let solid_mode = is_fullscreen || !is_active;

            if solid_mode {
                // Fullscreen Spaces or unfocused windows:
                // collapse behind-window blur & native NSGlassEffectView panels to 0x0 + hidden
                // (freeing ~50-80 MB GPU IOSurfaces) and paint an unbroken solid theme canvas
                // while preserving outer corner radius (26pt windowed, 0pt fullscreen).
                collapse_and_hide_view(bg_blur_view);
                collapse_and_hide_view(sidebar_glass);
                collapse_and_hide_view(right_glass);
                set_bg_mask_attached(bg_view, bg_mask_layer, false);
                set_bg_view_color(bg_tint_view, bg_hex, 1.0);
                update_gutter_scrims(bg_tint_view, gutter_scrims, last_layout, bg_hex, true);
            } else {
                // Active windowed Frosted Glass: main chat canvas uses behind-window frosted blur
                // with readable theme tint tracking Soft (55%) -> Frosted (95%), while floating
                // sidebars use regular frosted NSGlassEffectView with continuous theme tinting.
                set_bg_mask_attached(bg_view, bg_mask_layer, true);
                if !bg_blur_view.is_null() {
                    if let Some(layout) = last_layout {
                        let full = NSRect {
                            x: 0.0,
                            y: 0.0,
                            w: layout.viewport_w.max(1.0),
                            h: layout.viewport_h.max(1.0),
                        };
                        send_set_frame(bg_blur_view, sel_registerName(c"setFrame:".as_ptr()), full);
                    }
                    send_set_bool(bg_blur_view, sel_registerName(c"setHidden:".as_ptr()), 0);
                }
                let chat_alpha = if is_light {
                    (0.80 + 0.16 * t).clamp(0.80, 0.96)
                } else {
                    (0.76 + 0.19 * t).clamp(0.76, 0.95)
                };
                set_bg_view_color(bg_tint_view, bg_hex, chat_alpha);

                // Always use regular frosted glass (`style = 0`), never ultra-clear (`1`),
                // and apply smooth theme tinting across the full slider range for crisp legibility.
                let sb_tint_a = if is_light {
                    (0.28 + 0.34 * t).clamp(0.28, 0.62)
                } else {
                    (0.24 + 0.34 * t).clamp(0.24, 0.58)
                };
                configure_glass_panel(
                    sidebar_glass,
                    color_cls,
                    0,
                    PANEL_CORNER_RADIUS,
                    r,
                    g,
                    b,
                    sb_tint_a,
                );

                let rp_tint_a = if is_light {
                    (0.32 + 0.34 * t).clamp(0.32, 0.66)
                } else {
                    (0.28 + 0.34 * t).clamp(0.28, 0.62)
                };
                configure_glass_panel(
                    right_glass,
                    color_cls,
                    0,
                    PANEL_CORNER_RADIUS,
                    r,
                    g,
                    b,
                    rp_tint_a,
                );

                if let Some(layout) = last_layout {
                    let bg_flipped =
                        send_is_flipped(bg_view, sel_registerName(c"isFlipped".as_ptr())) != 0;
                    update_bg_cutout_mask(bg_mask_layer, layout, bg_flipped);
                    let host_flipped =
                        send_is_flipped(container_host, sel_registerName(c"isFlipped".as_ptr())) != 0;
                    set_panel_rect(sidebar_glass, layout.sidebar, layout.viewport_h, host_flipped);
                    set_panel_rect(right_glass, layout.right_panel, layout.viewport_h, host_flipped);
                }
                update_gutter_scrims(bg_tint_view, gutter_scrims, last_layout, bg_hex, false);
            }
        }
    }

    unsafe fn update_bg_cutout_mask(
        mask_layer: *mut c_void,
        layout: GlassPanelLayout,
        is_flipped: bool,
    ) {
        unsafe {
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            let full = NSRect {
                x: 0.0,
                y: 0.0,
                w: layout.viewport_w.max(1.0),
                h: layout.viewport_h.max(1.0),
            };
            send_set_frame(mask_layer, sel_registerName(c"setFrame:".as_ptr()), full);

            let path = CGPathCreateMutable();
            if path.is_null() {
                return;
            }
            CGPathAddRect(path, std::ptr::null(), full);

            for rect_opt in [layout.sidebar, layout.right_panel] {
                if let Some(r) = rect_opt
                    && r.w >= 2.0
                    && r.h >= 2.0
                {
                    let y = if is_flipped {
                        r.y_top
                    } else {
                        (layout.viewport_h - r.y_top - r.h).max(0.0)
                    };
                    let cr = PANEL_CORNER_RADIUS.min(r.w * 0.5).min(r.h * 0.5);
                    CGPathAddRoundedRect(
                        path,
                        std::ptr::null(),
                        NSRect {
                            x: r.x,
                            y,
                            w: r.w,
                            h: r.h,
                        },
                        cr,
                        cr,
                    );
                }
            }

            send_set_ptr(mask_layer, sel_registerName(c"setPath:".as_ptr()), path);
            CGPathRelease(path);
        }
    }

    unsafe fn configure_glass_panel(
        glass_view: *mut c_void,
        color_cls: *mut c_void,
        style_val: isize,
        corner_radius: f64,
        r: f64,
        g: f64,
        b: f64,
        tint_alpha: f64,
    ) {
        unsafe {
            let send_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_srgb: unsafe extern "C" fn(*mut c_void, *mut c_void, f64, f64, f64, f64) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let responds_sel = sel_registerName(c"respondsToSelector:".as_ptr());
            let set_style = sel_registerName(c"setStyle:".as_ptr());
            if send_responds(glass_view, responds_sel, set_style) != 0 {
                send_set_isize(glass_view, set_style, style_val);
            }

            let set_radius = sel_registerName(c"setCornerRadius:".as_ptr());
            if send_responds(glass_view, responds_sel, set_radius) != 0 {
                send_set_f64(glass_view, set_radius, corner_radius);
            }

            let set_tint = sel_registerName(c"setTintColor:".as_ptr());
            if send_responds(glass_view, responds_sel, set_tint) != 0 {
                let tint_color = if tint_alpha <= 0.001 {
                    std::ptr::null_mut()
                } else {
                    send_srgb(
                        color_cls,
                        sel_registerName(c"colorWithSRGBRed:green:blue:alpha:".as_ptr()),
                        r,
                        g,
                        b,
                        tint_alpha,
                    )
                };
                send_set_ptr(glass_view, set_tint, tint_color);
            }
        }
    }

    unsafe fn set_panel_rect(
        view: *mut c_void,
        rect: Option<GlassPanelRect>,
        viewport_h: f64,
        is_flipped: bool,
    ) {
        unsafe {
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());

            match rect {
                Some(r) if r.w >= 1.0 && r.h >= 1.0 => {
                    let y = if is_flipped {
                        r.y_top
                    } else {
                        (viewport_h - r.y_top - r.h).max(0.0)
                    };
                    send_set_frame(
                        view,
                        sel_registerName(c"setFrame:".as_ptr()),
                        NSRect {
                            x: r.x,
                            y,
                            w: r.w,
                            h: r.h,
                        },
                    );
                    send_set_bool(view, sel_registerName(c"setHidden:".as_ptr()), 0);
                }
                _ => {
                    // Collapse hidden panel frame to 0x0 so CoreAnimation/Metal releases its
                    // Retina backing IOSurface (~20-30 MB) immediately when the panel is closed.
                    send_set_frame(
                        view,
                        sel_registerName(c"setFrame:".as_ptr()),
                        NSRect {
                            x: 0.0,
                            y: 0.0,
                            w: 0.0,
                            h: 0.0,
                        },
                    );
                    send_set_bool(view, sel_registerName(c"setHidden:".as_ptr()), 1);
                }
            }
        }
    }

    pub(super) fn sync_macos_window_appearance(window: &gpui::Window, is_dark: bool) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        unsafe {
            let ns_string_cls = objc_getClass(c"NSString".as_ptr());
            let ns_appearance_cls = objc_getClass(c"NSAppearance".as_ptr());
            if ns_string_cls.is_null() || ns_appearance_cls.is_null() {
                return;
            }
            let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_ptr_ret: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());

            let name_c = if is_dark {
                c"NSAppearanceNameDarkAqua".as_ptr()
            } else {
                c"NSAppearanceNameAqua".as_ptr()
            };
            let ns_name = send_cstr(
                ns_string_cls,
                sel_registerName(c"stringWithUTF8String:".as_ptr()),
                name_c,
            );
            let appearance = send_ptr_ret(
                ns_appearance_cls,
                sel_registerName(c"appearanceNamed:".as_ptr()),
                ns_name,
            );
            if !appearance.is_null() {
                send_set_ptr(
                    ns_window,
                    sel_registerName(c"setAppearance:".as_ptr()),
                    appearance,
                );
            }
        }
    }

    pub(super) fn upsert_macos_glass_view(
        window: &gpui::Window,
        glass_opacity_pct: u8,
        bg_hex: u32,
    ) {
        let Some((ns_view, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        unsafe {
            let container_cls = objc_getClass(c"NSGlassEffectContainerView".as_ptr());
            let ns_view_cls = objc_getClass(c"NSView".as_ptr());
            let glass_cls = objc_getClass(c"NSGlassEffectView".as_ptr());
            let color_cls = objc_getClass(c"NSColor".as_ptr());
            let shape_layer_cls = objc_getClass(c"CAShapeLayer".as_ptr());
            let ns_string_cls = objc_getClass(c"NSString".as_ptr());
            if container_cls.is_null()
                || ns_view_cls.is_null()
                || glass_cls.is_null()
                || color_cls.is_null()
                || shape_layer_cls.is_null()
                || ns_string_cls.is_null()
            {
                return;
            }

            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_init_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_add_subview: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_add_subview_simple: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let win_key = ns_window as usize;
            let (
                bg_view,
                bg_blur_view,
                bg_tint_view,
                bg_mask_layer,
                gutter_scrims,
                container_host,
                sidebar_glass,
                right_glass,
                last_is_active,
                last_layout,
            ) = {
                let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(existing) = map.get_mut(&win_key) {
                    existing.last_opacity_pct = glass_opacity_pct;
                    existing.last_bg_hex = bg_hex;
                    (
                        existing.bg_view as *mut c_void,
                        existing.bg_blur_view as *mut c_void,
                        existing.bg_tint_view as *mut c_void,
                        existing.bg_mask_layer as *mut c_void,
                        existing.gutter_scrims,
                        existing.container_host as *mut c_void,
                        existing.sidebar_glass as *mut c_void,
                        existing.right_glass as *mut c_void,
                        existing.last_is_active,
                        existing.last_layout,
                    )
                } else {
                    let content_view = send_0(ns_window, sel_registerName(c"contentView".as_ptr()));
                    if content_view.is_null() {
                        return;
                    }
                    let vp = window.viewport_size();
                    let full_frame = NSRect {
                        x: 0.0,
                        y: 0.0,
                        w: f64::from(vp.width.as_f32()).max(1.0),
                        h: f64::from(vp.height.as_f32()).max(1.0),
                    };
                    let zero_frame = NSRect {
                        x: 0.0,
                        y: 0.0,
                        w: 0.0,
                        h: 0.0,
                    };

                    // 1. Unified translucent theme background container with even-odd `CAShapeLayer`
                    //    mask punching transparent holes ONLY behind floating panels.
                    let bg_alloc = send_0(ns_view_cls, sel_registerName(c"alloc".as_ptr()));
                    let bg_v = send_init_frame(
                        bg_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    if bg_v.is_null() {
                        return;
                    }
                    send_set_usize(bg_v, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                    send_set_bool(bg_v, sel_registerName(c"setWantsLayer:".as_ptr()), 1);

                    // 1a. Native behind-window blur (`NSVisualEffectView`) so the main chat canvas
                    //     gets genuine frosted glass translucency over the desktop wallpaper.
                    let send_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                        std::mem::transmute(objc_msgSend as *const ());
                    let vev_cls = objc_getClass(c"NSVisualEffectView".as_ptr());
                    let bg_blur = if !vev_cls.is_null() {
                        let b_alloc = send_0(vev_cls, sel_registerName(c"alloc".as_ptr()));
                        let b_v = send_init_frame(
                            b_alloc,
                            sel_registerName(c"initWithFrame:".as_ptr()),
                            full_frame,
                        );
                        if !b_v.is_null() {
                            send_set_usize(b_v, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                            // UnderWindowBackground (21), BehindWindow (0), FollowsWindowActiveState (0).
                            send_set_isize(b_v, sel_registerName(c"setMaterial:".as_ptr()), 21);
                            send_set_isize(b_v, sel_registerName(c"setBlendingMode:".as_ptr()), 0);
                            send_set_isize(b_v, sel_registerName(c"setState:".as_ptr()), 0);
                            send_add_subview_simple(
                                bg_v,
                                sel_registerName(c"addSubview:".as_ptr()),
                                b_v,
                            );
                        }
                        b_v
                    } else {
                        std::ptr::null_mut()
                    };

                    // 1b. Translucent theme tint view layered over `bg_blur` inside `bg_v`.
                    let tint_alloc = send_0(ns_view_cls, sel_registerName(c"alloc".as_ptr()));
                    let bg_tint = send_init_frame(
                        tint_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    if bg_tint.is_null() {
                        return;
                    }
                    send_set_usize(bg_tint, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                    send_set_bool(bg_tint, sel_registerName(c"setWantsLayer:".as_ptr()), 1);
                    send_add_subview_simple(
                        bg_v,
                        sel_registerName(c"addSubview:".as_ptr()),
                        bg_tint,
                    );

                    // 1c. Four lightweight `CAGradientLayer` sublayers inside `bg_tint.layer`
                    //     extending the top/bottom chat scrims seamlessly across the left/right
                    //     panel gutters (automatically masked out of the glass cards by `mask_layer`).
                    let mut gutter_scrims = [0usize; 4];
                    let grad_cls = objc_getClass(c"CAGradientLayer".as_ptr());
                    let tint_layer = send_0(bg_tint, sel_registerName(c"layer".as_ptr()));
                    if !grad_cls.is_null() && !tint_layer.is_null() {
                        let add_sublayer_sel = sel_registerName(c"addSublayer:".as_ptr());
                        let hidden_sel = sel_registerName(c"setHidden:".as_ptr());
                        for slot in &mut gutter_scrims {
                            let ga = send_0(grad_cls, sel_registerName(c"alloc".as_ptr()));
                            let gl = send_0(ga, sel_registerName(c"init".as_ptr()));
                            if !gl.is_null() {
                                send_set_bool(gl, hidden_sel, 1);
                                send_add_subview_simple(tint_layer, add_sublayer_sel, gl);
                                *slot = gl as usize;
                            }
                        }
                    }

                    let mask_alloc = send_0(shape_layer_cls, sel_registerName(c"alloc".as_ptr()));
                    let mask_layer = send_0(mask_alloc, sel_registerName(c"init".as_ptr()));
                    if mask_layer.is_null() {
                        return;
                    }
                    let even_odd = send_cstr(
                        ns_string_cls,
                        sel_registerName(c"stringWithUTF8String:".as_ptr()),
                        c"even-odd".as_ptr(),
                    );
                    if !even_odd.is_null() {
                        send_set_ptr(
                            mask_layer,
                            sel_registerName(c"setFillRule:".as_ptr()),
                            even_odd,
                        );
                    }
                    let bg_layer = send_0(bg_v, sel_registerName(c"layer".as_ptr()));
                    if !bg_layer.is_null() {
                        send_set_ptr(bg_layer, sel_registerName(c"setMask:".as_ptr()), mask_layer);
                    }

                    // 2. `NSGlassEffectContainerView` holding ONLY the floating sidebar & right panel.
                    let cont_alloc = send_0(container_cls, sel_registerName(c"alloc".as_ptr()));
                    let container = send_init_frame(
                        cont_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    if container.is_null() {
                        return;
                    }
                    send_set_usize(
                        container,
                        sel_registerName(c"setAutoresizingMask:".as_ptr()),
                        18,
                    );
                    let set_spacing = sel_registerName(c"setSpacing:".as_ptr());
                    if send_responds(
                        container,
                        sel_registerName(c"respondsToSelector:".as_ptr()),
                        set_spacing,
                    ) != 0
                    {
                        send_set_f64(container, set_spacing, 8.0);
                    }

                    let host_alloc = send_0(ns_view_cls, sel_registerName(c"alloc".as_ptr()));
                    let host = send_init_frame(
                        host_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    send_set_usize(host, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);

                    let alloc_panel = || -> *mut c_void {
                        let a = send_0(glass_cls, sel_registerName(c"alloc".as_ptr()));
                        let v = send_init_frame(
                            a,
                            sel_registerName(c"initWithFrame:".as_ptr()),
                            zero_frame,
                        );
                        if !v.is_null() {
                            send_set_bool(v, sel_registerName(c"setHidden:".as_ptr()), 1);
                            send_add_subview_simple(
                                host,
                                sel_registerName(c"addSubview:".as_ptr()),
                                v,
                            );
                        }
                        v
                    };
                    let sb = alloc_panel();
                    let rp = alloc_panel();
                    if sb.is_null() || rp.is_null() {
                        return;
                    }

                    send_set_ptr(
                        container,
                        sel_registerName(c"setContentView:".as_ptr()),
                        host,
                    );

                    // Stack order behind GPUI's transparent Metal view (`ns_view`):
                    //   bg_view (unified solid theme bg w/ panel cutouts) -> container (sidebar/right glass) -> ns_view (GPUI)
                    send_add_subview(
                        content_view,
                        sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
                        bg_v,
                        -1,
                        ns_view,
                    );
                    send_add_subview(
                        content_view,
                        sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
                        container,
                        -1,
                        ns_view,
                    );

                    map.insert(
                        win_key,
                        WindowGlassStack {
                            bg_view: bg_v as usize,
                            bg_blur_view: bg_blur as usize,
                            bg_tint_view: bg_tint as usize,
                            bg_mask_layer: mask_layer as usize,
                            gutter_scrims,
                            container_view: container as usize,
                            container_host: host as usize,
                            sidebar_glass: sb as usize,
                            right_glass: rp as usize,
                            last_opacity_pct: glass_opacity_pct,
                            last_bg_hex: bg_hex,
                            last_window_radius: None,
                            last_is_active: true,
                            last_layout: None,
                        },
                    );
                    (bg_v, bg_blur, bg_tint, mask_layer, gutter_scrims, host, sb, rp, true, None)
                }
            };

            let is_fullscreen = window.is_fullscreen();
            let radius: f64 = if is_fullscreen { 0.0 } else { crate::theme::radius::WINDOW as f64 };
            let content = send_0(ns_window, sel_registerName(c"contentView".as_ptr()));
            if !content.is_null() {
                apply_layer_corner_radius(content, radius);
            }
            if let Ok(mut map) = GLASS_VIEWS.lock()
                && let Some(st) = map.get_mut(&win_key)
            {
                st.last_window_radius = Some(radius);
            }

            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let ca_tx_cls = objc_getClass(c"CATransaction".as_ptr());
            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"begin".as_ptr()));
                send_set_bool(ca_tx_cls, sel_registerName(c"setDisableActions:".as_ptr()), 1);
            }

            apply_glass_appearance_params(
                bg_view,
                bg_blur_view,
                bg_tint_view,
                bg_mask_layer,
                gutter_scrims,
                container_host,
                sidebar_glass,
                right_glass,
                color_cls,
                glass_opacity_pct,
                bg_hex,
                is_fullscreen,
                last_is_active,
                last_layout,
            );

            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"commit".as_ptr()));
            }
        }
    }

    pub(super) fn update_macos_glass_panels(window: &gpui::Window, layout: GlassPanelLayout) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        let win_key = ns_window as usize;
        let targets = {
            let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&win_key) else {
                return;
            };
            if st.last_layout == Some(layout) {
                return;
            }
            st.last_layout = Some(layout);
            (
                st.bg_view as *mut c_void,
                st.bg_blur_view as *mut c_void,
                st.bg_tint_view as *mut c_void,
                st.bg_mask_layer as *mut c_void,
                st.gutter_scrims,
                st.container_view as *mut c_void,
                st.container_host as *mut c_void,
                st.sidebar_glass as *mut c_void,
                st.right_glass as *mut c_void,
                st.last_bg_hex,
                st.last_window_radius.is_some_and(|r| r <= 0.1),
                st.last_is_active,
            )
        };

        unsafe {
            let (
                bg_view,
                bg_blur_view,
                bg_tint_view,
                bg_mask_layer,
                gutter_scrims,
                container_view,
                container_host,
                sidebar_glass,
                right_glass,
                bg_hex,
                is_fullscreen,
                is_active,
            ) = targets;
            let send_is_flipped: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());

            let ca_tx_cls = objc_getClass(c"CATransaction".as_ptr());
            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"begin".as_ptr()));
                send_set_bool(ca_tx_cls, sel_registerName(c"setDisableActions:".as_ptr()), 1);
            }

            let full = NSRect {
                x: 0.0,
                y: 0.0,
                w: layout.viewport_w.max(1.0),
                h: layout.viewport_h.max(1.0),
            };
            let set_frame_sel = sel_registerName(c"setFrame:".as_ptr());
            send_set_frame(bg_view, set_frame_sel, full);
            if !bg_tint_view.is_null() {
                send_set_frame(bg_tint_view, set_frame_sel, full);
            }
            send_set_frame(container_view, set_frame_sel, full);
            send_set_frame(container_host, set_frame_sel, full);

            let solid_mode = is_fullscreen || !is_active;
            if solid_mode {
                collapse_and_hide_view(bg_blur_view);
                collapse_and_hide_view(sidebar_glass);
                collapse_and_hide_view(right_glass);
                set_bg_mask_attached(bg_view, bg_mask_layer, false);
                set_bg_view_color(bg_tint_view, bg_hex, 1.0);
                update_gutter_scrims(bg_tint_view, gutter_scrims, Some(layout), bg_hex, true);
            } else {
                if !bg_blur_view.is_null() {
                    send_set_frame(bg_blur_view, set_frame_sel, full);
                    send_set_bool(bg_blur_view, sel_registerName(c"setHidden:".as_ptr()), 0);
                }
                set_bg_mask_attached(bg_view, bg_mask_layer, true);
                let bg_flipped =
                    send_is_flipped(bg_view, sel_registerName(c"isFlipped".as_ptr())) != 0;
                update_bg_cutout_mask(bg_mask_layer, layout, bg_flipped);

                let host_flipped =
                    send_is_flipped(container_host, sel_registerName(c"isFlipped".as_ptr())) != 0;
                set_panel_rect(sidebar_glass, layout.sidebar, layout.viewport_h, host_flipped);
                set_panel_rect(right_glass, layout.right_panel, layout.viewport_h, host_flipped);
                update_gutter_scrims(bg_tint_view, gutter_scrims, Some(layout), bg_hex, false);
            }

            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"commit".as_ptr()));
            }
        }
    }

    pub(super) fn update_macos_glass_corner_radius(window: &gpui::Window, radius: f64) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        // One clip for the GPUI surface, native glass panels and the behind-window blur.
        unsafe {
            let get: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let content = get(ns_window, sel_registerName(c"contentView".as_ptr()));
            if !content.is_null() {
                apply_layer_corner_radius(content, radius);
            }
        }
        let win_key = ns_window as usize;
        let targets = {
            let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&win_key) else {
                return;
            };
            if st.last_window_radius == Some(radius) {
                return;
            }
            st.last_window_radius = Some(radius);
            (
                st.bg_view as *mut c_void,
                st.bg_blur_view as *mut c_void,
                st.bg_tint_view as *mut c_void,
                st.bg_mask_layer as *mut c_void,
                st.gutter_scrims,
                st.container_host as *mut c_void,
                st.sidebar_glass as *mut c_void,
                st.right_glass as *mut c_void,
                st.last_opacity_pct,
                st.last_bg_hex,
                st.last_is_active,
                st.last_layout,
            )
        };
        unsafe {
            let (
                bg_view,
                bg_blur,
                bg_tint,
                bg_mask,
                gutter_scrims,
                container_host,
                sb,
                rp,
                opacity_pct,
                bg_hex,
                is_active,
                last_layout,
            ) = targets;
            let color_cls = objc_getClass(c"NSColor".as_ptr());
            if !color_cls.is_null() {
                let is_fullscreen = radius <= 0.1;
                apply_glass_appearance_params(
                    bg_view,
                    bg_blur,
                    bg_tint,
                    bg_mask,
                    gutter_scrims,
                    container_host,
                    sb,
                    rp,
                    color_cls,
                    opacity_pct,
                    bg_hex,
                    is_fullscreen,
                    is_active,
                    last_layout,
                );
            }
        }
    }

    pub(super) fn update_macos_glass_active(window: &gpui::Window, is_active: bool) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        let win_key = ns_window as usize;
        let targets = {
            let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&win_key) else {
                return;
            };
            if st.last_is_active == is_active {
                return;
            }
            st.last_is_active = is_active;
            (
                st.bg_view as *mut c_void,
                st.bg_blur_view as *mut c_void,
                st.bg_tint_view as *mut c_void,
                st.bg_mask_layer as *mut c_void,
                st.gutter_scrims,
                st.container_host as *mut c_void,
                st.sidebar_glass as *mut c_void,
                st.right_glass as *mut c_void,
                st.last_opacity_pct,
                st.last_bg_hex,
                st.last_window_radius.is_some_and(|r| r <= 0.1),
                st.last_layout,
            )
        };
        unsafe {
            let (
                bg_view,
                bg_blur,
                bg_tint,
                bg_mask,
                gutter_scrims,
                container_host,
                sb,
                rp,
                opacity_pct,
                bg_hex,
                is_fullscreen,
                last_layout,
            ) = targets;
            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());

            let ca_tx_cls = objc_getClass(c"CATransaction".as_ptr());
            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"begin".as_ptr()));
                send_set_bool(ca_tx_cls, sel_registerName(c"setDisableActions:".as_ptr()), 1);
            }

            let color_cls = objc_getClass(c"NSColor".as_ptr());
            if !color_cls.is_null() {
                apply_glass_appearance_params(
                    bg_view,
                    bg_blur,
                    bg_tint,
                    bg_mask,
                    gutter_scrims,
                    container_host,
                    sb,
                    rp,
                    color_cls,
                    opacity_pct,
                    bg_hex,
                    is_fullscreen,
                    is_active,
                    last_layout,
                );
            }

            if !ca_tx_cls.is_null() {
                send_void(ca_tx_cls, sel_registerName(c"commit".as_ptr()));
            }
        }
    }

    pub(super) fn remove_macos_glass_view(window: &gpui::Window) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        let existing = {
            let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            map.remove(&(ns_window as usize))
        };
        let Some(st) = existing else {
            return;
        };
        unsafe {
            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let remove_sel = sel_registerName(c"removeFromSuperview".as_ptr());
            let remove_layer_sel = sel_registerName(c"removeFromSuperlayer".as_ptr());
            let release_sel = sel_registerName(c"release".as_ptr());

            let container = st.container_view as *mut c_void;
            let host = st.container_host as *mut c_void;
            let sb = st.sidebar_glass as *mut c_void;
            let rp = st.right_glass as *mut c_void;
            let bg = st.bg_view as *mut c_void;
            let bg_blur = st.bg_blur_view as *mut c_void;
            let bg_tint = st.bg_tint_view as *mut c_void;
            let mask = st.bg_mask_layer as *mut c_void;

            for ptr in st.gutter_scrims {
                if ptr != 0 {
                    let gl = ptr as *mut c_void;
                    send_void(gl, remove_layer_sel);
                    send_void(gl, release_sel);
                }
            }

            send_void(container, remove_sel);
            send_void(bg, remove_sel);

            send_void(sb, release_sel);
            send_void(rp, release_sel);
            send_void(host, release_sel);
            send_void(container, release_sel);
            send_void(mask, release_sel);
            if !bg_tint.is_null() {
                send_void(bg_tint, release_sel);
            }
            if !bg_blur.is_null() {
                send_void(bg_blur, release_sel);
            }
            send_void(bg, release_sel);
        }
    }
}

#[cfg(target_os = "macos")]
use imp::{
    remove_macos_glass_view, sync_macos_window_appearance, update_macos_glass_active,
    update_macos_glass_corner_radius, update_macos_glass_panels, upsert_macos_glass_view,
};
