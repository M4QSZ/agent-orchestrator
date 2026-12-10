//! Native macOS 26 Tahoe Liquid Glass (`NSGlassEffectView`) window backdrop bridge.
//!
//! On macOS 26+, attaches a real AppKit `NSGlassEffectView` behind GPUI's transparent
//! Metal view inside `NSWindow.contentView` so the window gets true Apple GPU optical
//! refraction, edge lensing, dynamic specular rim highlights, and live Clear <-> Regular
//! style & theme tinting. Gracefully falls back to GPUI's `WindowBackgroundAppearance::Blurred`
//! on macOS < 26, Windows, and Linux.

use gpui::WindowBackgroundAppearance;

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

/// Applies native Liquid Glass (macOS 26 `NSGlassEffectView`) or platform blur/opaque
/// appearance to the given GPUI window.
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

/// Keeps the `NSGlassEffectView` corner radius aligned with windowed (26pt Tahoe) vs fullscreen (0pt).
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

/// Removes and releases any attached native glass view before window close.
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

    /// Maps `ns_window as usize -> retained NSGlassEffectView as usize`.
    static GLASS_VIEWS: LazyLock<Mutex<HashMap<usize, usize>>> =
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
            let glass_cls = objc_getClass(c"NSGlassEffectView".as_ptr());
            let color_cls = objc_getClass(c"NSColor".as_ptr());
            if glass_cls.is_null() || color_cls.is_null() {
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
            let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_add_subview: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let send_srgb: unsafe extern "C" fn(*mut c_void, *mut c_void, f64, f64, f64, f64) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let win_key = ns_window as usize;
            let glass_view: *mut c_void = {
                let mut map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(&existing) = map.get(&win_key) {
                    existing as *mut c_void
                } else {
                    let content_view = send_0(ns_window, sel_registerName(c"contentView".as_ptr()));
                    if content_view.is_null() {
                        return;
                    }
                    let vp = window.viewport_size();
                    let frame = NSRect {
                        x: 0.0,
                        y: 0.0,
                        w: f64::from(vp.width.as_f32()).max(1.0),
                        h: f64::from(vp.height.as_f32()).max(1.0),
                    };
                    let alloc_v = send_0(glass_cls, sel_registerName(c"alloc".as_ptr()));
                    let v = send_init_frame(
                        alloc_v,
                        sel_registerName(c"initWithFrame:".as_ptr()),
                        frame,
                    );
                    if v.is_null() {
                        return;
                    }
                    // NSViewWidthSizable (2) | NSViewHeightSizable (16) = 18
                    send_set_usize(
                        v,
                        sel_registerName(c"setAutoresizingMask:".as_ptr()),
                        18,
                    );
                    // NSWindowOrderingMode::Below = -1 -> directly behind GPUI's Metal view
                    send_add_subview(
                        content_view,
                        sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
                        v,
                        -1,
                        ns_view,
                    );
                    map.insert(win_key, v as usize);
                    v
                }
            };

            let responds_sel = sel_registerName(c"respondsToSelector:".as_ptr());

            // Clear (0..=0.40) -> NSGlassEffectViewStyleClear (1)
            // Balanced / Tinted (>0.40) -> NSGlassEffectViewStyleRegular (0)
            let t = ((f64::from(glass_opacity_pct) - 20.0) / 70.0).clamp(0.0, 1.0);
            let style_val: isize = if t <= 0.40 { 1 } else { 0 };
            let set_style = sel_registerName(c"setStyle:".as_ptr());
            if send_responds(glass_view, responds_sel, set_style) != 0 {
                send_set_isize(glass_view, set_style, style_val);
            }

            let radius: f64 = if window.is_fullscreen() { 0.0 } else { 26.0 };
            let set_radius = sel_registerName(c"setCornerRadius:".as_ptr());
            if send_responds(glass_view, responds_sel, set_radius) != 0 {
                send_set_f64(glass_view, set_radius, radius);
            }

            let set_tint = sel_registerName(c"setTintColor:".as_ptr());
            if send_responds(glass_view, responds_sel, set_tint) != 0 {
                let r = f64::from((bg_hex >> 16) & 0xff) / 255.0;
                let g = f64::from((bg_hex >> 8) & 0xff) / 255.0;
                let b = f64::from(bg_hex & 0xff) / 255.0;
                let tint_alpha = if t <= 0.40 {
                    0.05 + 0.14 * (t / 0.40)
                } else {
                    0.18 + 0.34 * ((t - 0.40) / 0.60)
                };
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

    pub(super) fn update_macos_glass_corner_radius(window: &gpui::Window, radius: f64) {
        let Some((_, ns_window)) = resolve_ns_view_and_window(window) else {
            return;
        };
        let glass_view = {
            let map = GLASS_VIEWS.lock().unwrap_or_else(|e| e.into_inner());
            map.get(&(ns_window as usize)).copied()
        };
        let Some(ptr) = glass_view else {
            return;
        };
        unsafe {
            let glass_view = ptr as *mut c_void;
            let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());
            let send_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let set_radius = sel_registerName(c"setCornerRadius:".as_ptr());
            if send_responds(glass_view, sel_registerName(c"respondsToSelector:".as_ptr()), set_radius) != 0 {
                send_set_f64(glass_view, set_radius, radius);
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
        let Some(ptr) = existing else {
            return;
        };
        unsafe {
            let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let v = ptr as *mut c_void;
            send_void(v, sel_registerName(c"removeFromSuperview".as_ptr()));
            send_void(v, sel_registerName(c"release".as_ptr()));
        }
    }
}

#[cfg(target_os = "macos")]
use imp::{
    remove_macos_glass_view, sync_macos_window_appearance, update_macos_glass_corner_radius,
    upsert_macos_glass_view,
};
