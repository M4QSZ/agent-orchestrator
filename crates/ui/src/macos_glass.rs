//! Native macOS 26 Tahoe Liquid Glass (`NSVisualEffectView` + `NSGlassEffectView`) window backdrop bridge.
//!
//! On macOS 26+, attaches a vibrant behind-window `NSVisualEffectView` (`.sidebar` material so
//! desktop wallpaper and behind-window screen colors shine vibrantly into the window) plus an
//! `NSGlassEffectContainerView` hosting per-panel `NSGlassEffectView`s for the floating sidebar,
//! chat/hub frame, and right side panel directly behind GPUI's transparent Metal view.
//! Each floating panel gets true Apple GPU optical refraction, edge lensing, and dynamic
//! color-changing specular rim highlights. Gracefully falls back to GPUI's
//! `WindowBackgroundAppearance::Blurred` on macOS < 26, Windows, and Linux.

use gpui::WindowBackgroundAppearance;

/// Top-left-origin panel rectangle in logical viewport points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlassPanelRect {
    pub(crate) x: f64,
    pub(crate) y_top: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// Logical geometry of the floating panels for native macOS 26 Tahoe `NSGlassEffectView` sync.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlassPanelLayout {
    pub(crate) viewport_w: f64,
    pub(crate) viewport_h: f64,
    pub(crate) sidebar: Option<GlassPanelRect>,
    pub(crate) chat: Option<GlassPanelRect>,
    pub(crate) right_panel: Option<GlassPanelRect>,
}

/// Returns `true` when running on macOS 26+ with native `NSGlassEffectView` available.
pub(crate) fn has_native_liquid_glass() -> bool {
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

/// Applies native Liquid Glass (macOS 26 vibrant backdrop + per-panel `NSGlassEffectView`) or
/// platform blur/opaque appearance to the given GPUI window.
pub(crate) fn apply_window_liquid_glass(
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
        if has_native_liquid_glass() {
            window.set_background_appearance(WindowBackgroundAppearance::Transparent);
            sync_macos_window_appearance(window, is_dark);
            upsert_macos_glass_view(window, glass_opacity_pct, bg_hex);
            return;
        }
        sync_macos_window_appearance(window, is_dark);
        window.set_background_appearance(WindowBackgroundAppearance::Blurred);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (glass_opacity_pct, is_dark, bg_hex);
        window.set_background_appearance(if glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        });
    }
}

/// Synchronizes the native per-panel `NSGlassEffectView` frames with GPUI's floating panel layout.
pub(crate) fn sync_window_glass_panels(window: &gpui::Window, layout: GlassPanelLayout) {
    #[cfg(target_os = "macos")]
    {
        if !has_native_liquid_glass() {
            return;
        }
        update_macos_glass_panels(window, layout);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, layout);
    }
}

/// Keeps the backdrop outer corner radius aligned with windowed (26pt Tahoe) vs fullscreen (0pt).
pub(crate) fn sync_window_glass_fullscreen(window: &gpui::Window, is_fullscreen: bool) {
    #[cfg(target_os = "macos")]
    {
        if !has_native_liquid_glass() {
            return;
        }
        update_macos_glass_corner_radius(window, if is_fullscreen { 0.0 } else { 26.0 });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, is_fullscreen);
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

    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    struct WindowGlassStack {
        /// Full-window behind-window vibrancy backdrop (`NSVisualEffectView`, `.sidebar` material).
        backdrop_vev: usize,
        /// `NSGlassEffectContainerView` coordinating sibling Liquid Glass panels (8pt spacing).
        container_view: usize,
        /// Plain `NSView` assigned as `container_view.contentView` hosting the 3 panel views.
        container_host: usize,
        /// Floating left sidebar `NSGlassEffectView` (Clear style, ultra-transparent).
        sidebar_glass: usize,
        /// Floating center chat/hub `NSGlassEffectView` (Regular style, richer frosted backing).
        chat_glass: usize,
        /// Floating right inspector/panel `NSGlassEffectView` (Clear style, vibrant translucent).
        right_glass: usize,
        /// Cached last applied window outer corner radius to skip redundant ObjC calls.
        last_window_radius: Option<f64>,
        /// Cached last applied panel layout to skip redundant ObjC frame updates.
        last_layout: Option<GlassPanelLayout>,
    }

    /// Maps `ns_window as usize -> retained native macOS 26 glass view stack`.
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
                let tint_color = send_srgb(
                    color_cls,
                    sel_registerName(c"colorWithSRGBRed:green:blue:alpha:".as_ptr()),
                    r,
                    g,
                    b,
                    tint_alpha,
                );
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
            let vev_cls = objc_getClass(c"NSVisualEffectView".as_ptr());
            let container_cls = objc_getClass(c"NSGlassEffectContainerView".as_ptr());
            let ns_view_cls = objc_getClass(c"NSView".as_ptr());
            let glass_cls = objc_getClass(c"NSGlassEffectView".as_ptr());
            let color_cls = objc_getClass(c"NSColor".as_ptr());
            if vev_cls.is_null()
                || container_cls.is_null()
                || ns_view_cls.is_null()
                || glass_cls.is_null()
                || color_cls.is_null()
            {
                return;
            }

            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_init_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_add_subview: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_add_subview_simple: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let win_key = ns_window as usize;
            let (backdrop_vev, sidebar_glass, chat_glass, right_glass) = {
                let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(existing) = map.get(&win_key) {
                    (
                        existing.backdrop_vev as *mut c_void,
                        existing.sidebar_glass as *mut c_void,
                        existing.chat_glass as *mut c_void,
                        existing.right_glass as *mut c_void,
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

                    // 1. Vibrant behind-window backdrop (`NSVisualEffectMaterialSidebar` = 7) so the
                    //    outer margin and behind-panel surface strongly reflect live screen colors.
                    let vev_alloc = send_0(vev_cls, sel_registerName(c"alloc".as_ptr()));
                    let vev = send_init_frame(
                        vev_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    if vev.is_null() {
                        return;
                    }
                    send_set_usize(vev, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
                    // NSVisualEffectBlendingModeBehindWindow (0)
                    send_set_isize(vev, sel_registerName(c"setBlendingMode:".as_ptr()), 0);
                    // NSVisualEffectMaterialSidebar (7) — maximum macOS desktop color reflection
                    send_set_isize(vev, sel_registerName(c"setMaterial:".as_ptr()), 7);
                    // NSVisualEffectStateActive (1)
                    send_set_isize(vev, sel_registerName(c"setState:".as_ptr()), 1);

                    // 2. `NSGlassEffectContainerView` holding the 3 floating Tahoe Liquid Glass panels.
                    let cont_alloc = send_0(container_cls, sel_registerName(c"alloc".as_ptr()));
                    let container = send_init_frame(
                        cont_alloc,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        full_frame,
                    );
                    if container.is_null() {
                        let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                            std::mem::transmute(objc_msgSend as *const ());
                        send_void(vev, sel_registerName(c"release".as_ptr()));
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
                    let chat = alloc_panel();
                    let rp = alloc_panel();
                    if sb.is_null() || chat.is_null() || rp.is_null() {
                        return;
                    }

                    send_set_ptr(
                        container,
                        sel_registerName(c"setContentView:".as_ptr()),
                        host,
                    );

                    // Stack order behind GPUI's Metal view (`ns_view`):
                    //   backdrop_vev (bottom) -> container (per-panel NSGlassEffectViews) -> ns_view (GPUI)
                    send_add_subview(
                        content_view,
                        sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
                        vev,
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
                            backdrop_vev: vev as usize,
                            container_view: container as usize,
                            container_host: host as usize,
                            sidebar_glass: sb as usize,
                            chat_glass: chat as usize,
                            right_glass: rp as usize,
                            last_window_radius: None,
                            last_layout: None,
                        },
                    );
                    (vev, sb, chat, rp)
                }
            };

            let radius: f64 = if window.is_fullscreen() { 0.0 } else { 26.0 };
            apply_layer_corner_radius(backdrop_vev, radius);
            if let Ok(mut map) = GLASS_VIEWS.lock()
                && let Some(st) = map.get_mut(&win_key)
            {
                st.last_window_radius = Some(radius);
            }

            let t = ((f64::from(glass_opacity_pct) - 20.0) / 70.0).clamp(0.0, 1.0);
            let r = f64::from((bg_hex >> 16) & 0xff) / 255.0;
            let g = f64::from((bg_hex >> 8) & 0xff) / 255.0;
            let b = f64::from(bg_hex & 0xff) / 255.0;

            // Sidebar: Clear glass across Clear & Balanced (0..=0.72), ultra-light tint so screen
            // colors shine through strongly with Apple's live color-changing optical glass rim.
            let sb_style: isize = if t <= 0.72 { 1 } else { 0 };
            let sb_tint_a = 0.02 + 0.11 * t;
            configure_glass_panel(sidebar_glass, color_cls, sb_style, 18.0, r, g, b, sb_tint_a);

            // Right side panel: Clear glass across Clear & Balanced (0..=0.65), slightly richer tint.
            let rp_style: isize = if t <= 0.65 { 1 } else { 0 };
            let rp_tint_a = 0.04 + 0.13 * t;
            configure_glass_panel(right_glass, color_cls, rp_style, 18.0, r, g, b, rp_tint_a);

            // Chat / Project Hub pane: Regular glass with stronger theme tint (less transparent)
            // while retaining Apple's sharp dynamic color-changing outer frame rim.
            let chat_tint_a = 0.14 + 0.24 * t;
            configure_glass_panel(chat_glass, color_cls, 0, 18.0, r, g, b, chat_tint_a);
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
                st.backdrop_vev as *mut c_void,
                st.container_view as *mut c_void,
                st.container_host as *mut c_void,
                st.sidebar_glass as *mut c_void,
                st.chat_glass as *mut c_void,
                st.right_glass as *mut c_void,
            )
        };

        unsafe {
            let (backdrop_vev, container_view, container_host, sidebar_glass, chat_glass, right_glass) =
                targets;
            let send_is_flipped: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_frame: unsafe extern "C" fn(*mut c_void, *mut c_void, NSRect) =
                std::mem::transmute(objc_msgSend as *const ());

            let full = NSRect {
                x: 0.0,
                y: 0.0,
                w: layout.viewport_w.max(1.0),
                h: layout.viewport_h.max(1.0),
            };
            let set_frame_sel = sel_registerName(c"setFrame:".as_ptr());
            send_set_frame(backdrop_vev, set_frame_sel, full);
            send_set_frame(container_view, set_frame_sel, full);
            send_set_frame(container_host, set_frame_sel, full);

            let is_flipped =
                send_is_flipped(container_host, sel_registerName(c"isFlipped".as_ptr())) != 0;
            set_panel_rect(sidebar_glass, layout.sidebar, layout.viewport_h, is_flipped);
            set_panel_rect(chat_glass, layout.chat, layout.viewport_h, is_flipped);
            set_panel_rect(right_glass, layout.right_panel, layout.viewport_h, is_flipped);
        }
    }

    pub(super) fn update_macos_glass_corner_radius(window: &gpui::Window, radius: f64) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        let win_key = ns_window as usize;
        let backdrop = {
            let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            let Some(st) = map.get_mut(&win_key) else {
                return;
            };
            if st.last_window_radius == Some(radius) {
                return;
            }
            st.last_window_radius = Some(radius);
            st.backdrop_vev as *mut c_void
        };
        unsafe {
            apply_layer_corner_radius(backdrop, radius);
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
            let release_sel = sel_registerName(c"release".as_ptr());

            let container = st.container_view as *mut c_void;
            let host = st.container_host as *mut c_void;
            let sb = st.sidebar_glass as *mut c_void;
            let chat = st.chat_glass as *mut c_void;
            let rp = st.right_glass as *mut c_void;
            let vev = st.backdrop_vev as *mut c_void;

            send_void(container, remove_sel);
            send_void(vev, remove_sel);

            send_void(sb, release_sel);
            send_void(chat, release_sel);
            send_void(rp, release_sel);
            send_void(host, release_sel);
            send_void(container, release_sel);
            send_void(vev, release_sel);
        }
    }
}

#[cfg(target_os = "macos")]
use imp::{
    remove_macos_glass_view, sync_macos_window_appearance, update_macos_glass_corner_radius,
    update_macos_glass_panels, upsert_macos_glass_view,
};
