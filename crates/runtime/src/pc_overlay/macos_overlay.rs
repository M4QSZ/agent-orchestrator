//! Native macOS click-through AppKit overlay for Cockpit Dive In Mode.
//!
//! Renders directly on Cockpit's AppKit main thread using borderless, non-activating `NSPanel`s:
//! 1. **Glowing Custom Cursor Panel** (`96×96pt`, Retina 2×): sleek rounded triangular pointer (`@shot-2.png`)
//!    tinted to the user's selected Cockpit theme with pulsing radiant under-glow, smooth flight
//!    interpolation, and expanding click ripples.
//! 2. **Target Element Highlight Panel**: subtle glowing frame around the active Accessibility target.
//! 3. **Top Status HUD Pill**: theme-accented status capsule (`Cockpit · <action> · Esc`) floating
//!    below the menu bar/notch.
//!
//! All panels set `sharingType = NSWindowSharingNone` (excluded from screenshots/ScreenCaptureKit),
//! `ignoresMouseEvents = YES` (100% click-through), and `canJoinAllSpaces | fullScreenAuxiliary`.
//! Pressing `Escape` while active triggers the instant global kill switch (`abort_pc_control`).

#![cfg(target_os = "macos")]

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null_mut;
use std::time::{Instant, SystemTime};

use super::cursor_render::{
    CURSOR_CANVAS_LOGICAL, CURSOR_HOTSPOT_LOGICAL, CursorFlight, CursorRenderParams, PixelFormat,
    cg_to_appkit_rect, hex_to_rgb_f32, render_cursor_bitmap, render_target_highlight_bitmap,
};
use super::state::{
    PcControlState, abort_pc_control, format_overlay_subtitle, load_state_cached, now_ms,
};

type Id = *mut c_void;
type Sel = *mut c_void;

#[cfg(target_arch = "aarch64")]
type ObjcBool = bool;
#[cfg(target_arch = "aarch64")]
const YES: ObjcBool = true;
#[cfg(target_arch = "aarch64")]
const NO: ObjcBool = false;

#[cfg(not(target_arch = "aarch64"))]
type ObjcBool = i8;
#[cfg(not(target_arch = "aarch64"))]
const YES: ObjcBool = 1;
#[cfg(not(target_arch = "aarch64"))]
const NO: ObjcBool = 0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

impl CGRect {
    fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        }
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSDeviceRGBColorSpace: Id;
}

unsafe extern "C" {
    fn pthread_main_np() -> i32;
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
}

#[inline]
unsafe fn cls(name: &CStr) -> Id {
    unsafe { objc_getClass(name.as_ptr()) }
}

#[inline]
unsafe fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}

#[inline]
unsafe fn msg0_id(obj: Id, s: &CStr) -> Id {
    let f: unsafe extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s)) }
}

#[inline]
unsafe fn msg0_void(obj: Id, s: &CStr) {
    let f: unsafe extern "C" fn(Id, Sel) = unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s)) }
}

#[inline]
unsafe fn msg0_f64(obj: Id, s: &CStr) -> f64 {
    let f: unsafe extern "C" fn(Id, Sel) -> f64 = unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s)) }
}

#[inline]
unsafe fn msg1_bool(obj: Id, s: &CStr, v: ObjcBool) {
    let f: unsafe extern "C" fn(Id, Sel, ObjcBool) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s), v) }
}

#[inline]
unsafe fn msg1_isize(obj: Id, s: &CStr, v: isize) {
    let f: unsafe extern "C" fn(Id, Sel, isize) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s), v) }
}

#[inline]
unsafe fn msg1_usize(obj: Id, s: &CStr, v: usize) {
    let f: unsafe extern "C" fn(Id, Sel, usize) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s), v) }
}

#[inline]
unsafe fn msg1_f64(obj: Id, s: &CStr, v: f64) {
    let f: unsafe extern "C" fn(Id, Sel, f64) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s), v) }
}

#[inline]
unsafe fn msg1_id(obj: Id, s: &CStr, v: Id) {
    let f: unsafe extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, sel(s), v) }
}

#[inline]
unsafe fn ns_string(text: &str) -> Id {
    let clean = text.replace('\0', "");
    let cstr = CString::new(clean).unwrap_or_else(|_| CString::new("").unwrap());
    let f: unsafe extern "C" fn(Id, Sel, *const c_char) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(cls(c"NSString"), sel(c"stringWithUTF8String:"), cstr.as_ptr()) }
}

#[inline]
unsafe fn ns_color_rgba(r: f64, g: f64, b: f64, a: f64) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, f64, f64, f64, f64) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(cls(c"NSColor"), sel(c"colorWithSRGBRed:green:blue:alpha:"), r, g, b, a) }
}

unsafe fn create_clickthrough_panel(frame: CGRect, level: isize) -> Option<Id> {
    unsafe {
        let alloc = msg0_id(cls(c"NSPanel"), sel_cstr_alloc());
        if alloc.is_null() {
            return None;
        }
        let init_fn: unsafe extern "C" fn(Id, Sel, CGRect, usize, usize, ObjcBool) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        // styleMask: NSWindowStyleMaskBorderless (0) | NSWindowStyleMaskNonactivatingPanel (1 << 7)
        let panel = init_fn(
            alloc,
            sel(c"initWithContentRect:styleMask:backing:defer:"),
            frame,
            1 << 7,
            2, // NSBackingStoreBuffered
            NO,
        );
        if panel.is_null() {
            return None;
        }
        msg1_bool(panel, c"setReleasedWhenClosed:", NO);
        msg1_bool(panel, c"setOpaque:", NO);
        let clear = msg0_id(cls(c"NSColor"), c"clearColor");
        msg1_id(panel, c"setBackgroundColor:", clear);
        msg1_bool(panel, c"setHasShadow:", NO);
        msg1_bool(panel, c"setHidesOnDeactivate:", NO);
        msg1_isize(panel, c"setLevel:", level);
        // canJoinAllSpaces (1) | stationary (1<<4) | fullScreenAuxiliary (1<<8) | ignoresCycle (1<<6)
        msg1_usize(panel, c"setCollectionBehavior:", 1 | (1 << 4) | (1 << 6) | (1 << 8));
        msg1_bool(panel, c"setIgnoresMouseEvents:", YES);
        // NSWindowSharingNone (0) — completely excluded from ScreenCaptureKit / screenshots.
        msg1_usize(panel, c"setSharingType:", 0);
        Some(panel)
    }
}

#[inline]
fn sel_cstr_alloc() -> &'static CStr {
    c"alloc"
}

unsafe fn set_panel_frame(panel: Id, frame: CGRect) {
    let f: unsafe extern "C" fn(Id, Sel, CGRect, ObjcBool) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(panel, sel(c"setFrame:display:"), frame, NO) }
}

unsafe fn make_image_view_from_rgba(
    rgba_premul: &[u8],
    px_w: u32,
    px_h: u32,
    logical_w: f64,
    logical_h: f64,
) -> Option<Id> {
    if px_w == 0 || px_h == 0 || rgba_premul.len() < (px_w as usize * px_h as usize * 4) {
        return None;
    }
    unsafe {
        let rep_alloc = msg0_id(cls(c"NSBitmapImageRep"), c"alloc");
        if rep_alloc.is_null() {
            return None;
        }
        let init_rep: unsafe extern "C" fn(
            Id,
            Sel,
            *mut *mut u8,
            isize,
            isize,
            isize,
            isize,
            ObjcBool,
            ObjcBool,
            Id,
            isize,
            isize,
        ) -> Id = std::mem::transmute(objc_msgSend as *const ());
        let row_bytes = (px_w as usize * 4) as isize;
        let rep = init_rep(
            rep_alloc,
            sel(c"initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:"),
            null_mut(),
            px_w as isize,
            px_h as isize,
            8,
            4,
            YES,
            NO,
            NSDeviceRGBColorSpace,
            row_bytes,
            32,
        );
        if rep.is_null() {
            return None;
        }
        let dst_fn: unsafe extern "C" fn(Id, Sel) -> *mut u8 =
            std::mem::transmute(objc_msgSend as *const ());
        let dst = dst_fn(rep, sel(c"bitmapData"));
        if dst.is_null() {
            msg0_void(rep, c"release");
            return None;
        }
        std::ptr::copy_nonoverlapping(
            rgba_premul.as_ptr(),
            dst,
            (px_w as usize) * (px_h as usize) * 4,
        );

        let img_alloc = msg0_id(cls(c"NSImage"), c"alloc");
        let init_img: unsafe extern "C" fn(Id, Sel, CGSize) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let image = init_img(
            img_alloc,
            sel(c"initWithSize:"),
            CGSize {
                width: logical_w,
                height: logical_h,
            },
        );
        if image.is_null() {
            msg0_void(rep, c"release");
            return None;
        }
        msg1_id(image, c"addRepresentation:", rep);
        msg0_void(rep, c"release");

        let view_alloc = msg0_id(cls(c"NSImageView"), c"alloc");
        let init_view: unsafe extern "C" fn(Id, Sel, CGRect) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let view = init_view(
            view_alloc,
            sel(c"initWithFrame:"),
            CGRect::new(0.0, 0.0, logical_w, logical_h),
        );
        if view.is_null() {
            msg0_void(image, c"release");
            return None;
        }
        // NSImageScaleAxesIndependently = 1
        msg1_usize(view, c"setImageScaling:", 1);
        msg1_id(view, c"setImage:", image);
        msg0_void(image, c"release");
        Some(view)
    }
}

unsafe fn create_hud_pill_view(
    w: f64,
    h: f64,
    label: &str,
    accent_hex: u32,
    is_dark: bool,
) -> Option<Id> {
    unsafe {
        let root_alloc = msg0_id(cls(c"NSView"), c"alloc");
        let init_view: unsafe extern "C" fn(Id, Sel, CGRect) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let root = init_view(root_alloc, sel(c"initWithFrame:"), CGRect::new(0.0, 0.0, w, h));
        if root.is_null() {
            return None;
        }
        msg1_bool(root, c"setWantsLayer:", YES);
        let layer = msg0_id(root, c"layer");
        let (ar, ag, ab) = hex_to_rgb_f32(accent_hex);
        if !layer.is_null() {
            msg1_f64(layer, c"setCornerRadius:", h * 0.5);
            msg1_bool(layer, c"setMasksToBounds:", YES);
            msg1_f64(layer, c"setBorderWidth:", 1.0);
            let bg_ns = if is_dark {
                ns_color_rgba(0.08, 0.09, 0.12, 0.90)
            } else {
                ns_color_rgba(0.97, 0.98, 1.0, 0.94)
            };
            let bg_cg = msg0_id(bg_ns, c"CGColor");
            msg1_id(layer, c"setBackgroundColor:", bg_cg);

            let border_ns = ns_color_rgba(ar as f64, ag as f64, ab as f64, 0.55);
            let border_cg = msg0_id(border_ns, c"CGColor");
            msg1_id(layer, c"setBorderColor:", border_cg);
        }

        // Theme-colored indicator dot on the left.
        let dot_alloc = msg0_id(cls(c"NSView"), c"alloc");
        let dot = init_view(
            dot_alloc,
            sel(c"initWithFrame:"),
            CGRect::new(14.0, (h - 9.0) * 0.5, 9.0, 9.0),
        );
        if !dot.is_null() {
            msg1_bool(dot, c"setWantsLayer:", YES);
            let dl = msg0_id(dot, c"layer");
            if !dl.is_null() {
                msg1_f64(dl, c"setCornerRadius:", 4.5);
                let dot_ns = ns_color_rgba(ar as f64, ag as f64, ab as f64, 1.0);
                msg1_id(dl, c"setBackgroundColor:", msg0_id(dot_ns, c"CGColor"));
            }
            msg1_id(root, c"addSubview:", dot);
            msg0_void(dot, c"release");
        }

        // Crisp system text field showing Cockpit · <action> · Esc.
        let tf_alloc = msg0_id(cls(c"NSTextField"), c"alloc");
        let tf = init_view(
            tf_alloc,
            sel(c"initWithFrame:"),
            CGRect::new(30.0, (h - 19.0) * 0.5, (w - 42.0).max(60.0), 19.0),
        );
        if !tf.is_null() {
            msg1_bool(tf, c"setBezeled:", NO);
            msg1_bool(tf, c"setDrawsBackground:", NO);
            msg1_bool(tf, c"setEditable:", NO);
            msg1_bool(tf, c"setSelectable:", NO);
            let font_fn: unsafe extern "C" fn(Id, Sel, f64, f64) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            // NSFontWeightMedium ≈ 0.23
            let font = font_fn(cls(c"NSFont"), sel(c"systemFontOfSize:weight:"), 12.0, 0.23);
            if !font.is_null() {
                msg1_id(tf, c"setFont:", font);
            }
            let text_color = if is_dark {
                ns_color_rgba(0.95, 0.96, 0.99, 0.96)
            } else {
                ns_color_rgba(0.10, 0.12, 0.16, 0.96)
            };
            msg1_id(tf, c"setTextColor:", text_color);
            let txt = format!("Control PC · {} · Esc", format_overlay_subtitle(label));
            msg1_id(tf, c"setStringValue:", ns_string(&txt));
            msg1_id(root, c"addSubview:", tf);
            msg0_void(tf, c"release");
        }

        Some(root)
    }
}

struct MacOverlayState {
    cursor_panel: Option<Id>,
    target_panel: Option<Id>,
    pill_panel: Option<Id>,
    flight: CursorFlight,
    flight_init: bool,
    phase: f32,
    last_tick: Instant,
    cursor_buf: Vec<u8>,
    target_buf: Vec<u8>,
    last_pill_key: (String, u32, bool),
    last_target_rect: Option<[i32; 4]>,
    esc_was_down: bool,
    visible: bool,
    cached_state: Option<(Option<(Option<SystemTime>, u64, u64)>, PcControlState)>,
}

impl Default for MacOverlayState {
    fn default() -> Self {
        Self {
            cursor_panel: None,
            target_panel: None,
            pill_panel: None,
            flight: CursorFlight::default(),
            flight_init: false,
            phase: 0.0,
            last_tick: Instant::now(),
            cursor_buf: Vec::new(),
            target_buf: Vec::new(),
            last_pill_key: (String::new(), 0, true),
            last_target_rect: None,
            esc_was_down: false,
            visible: false,
            cached_state: None,
        }
    }
}

impl MacOverlayState {
    fn hide_all(&mut self) {
        if !self.visible {
            return;
        }
        unsafe {
            for p in [self.cursor_panel, self.target_panel, self.pill_panel]
                .into_iter()
                .flatten()
            {
                msg1_id(p, c"orderOut:", null_mut());
            }
        }
        self.visible = false;
        self.flight_init = false;
        self.last_target_rect = None;
    }
}

thread_local! {
    static MAC_OVERLAY: RefCell<MacOverlayState> = RefCell::new(MacOverlayState::default());
}

fn backing_scale_factor() -> f32 {
    unsafe {
        let screen = msg0_id(cls(c"NSScreen"), c"mainScreen");
        if screen.is_null() {
            return 2.0;
        }
        let sf = msg0_f64(screen, c"backingScaleFactor");
        if sf >= 1.0 && sf <= 4.0 {
            sf as f32
        } else {
            2.0
        }
    }
}

/// Synchronizes Cockpit's native macOS click-through overlay panels on the AppKit main thread.
///
/// Returns `true` while visibly active (~30fps during Dive In Mode) and `false` once hidden so
/// the background poller can sleep off-thread without waking AppKit.
pub fn sync_macos_overlay_on_main_thread() -> bool {
    if unsafe { pthread_main_np() } == 0 {
        return false;
    }

    let now = now_ms();

    MAC_OVERLAY.with(|cell| {
        let mut ov = cell.borrow_mut();
        let st = load_state_cached(&mut ov.cached_state);
        let is_live = st.is_live_at(now);

        if !is_live {
            ov.esc_was_down = false;
            ov.hide_all();
            return false;
        }

        // Global Escape kill switch (kVK_Escape = 53, kCGEventSourceStateCombinedSessionState = 0).
        let esc_down = unsafe { CGEventSourceKeyState(0, 53) };
        if esc_down && !ov.esc_was_down {
            ov.esc_was_down = true;
            ov.hide_all();
            abort_pc_control("Usuario presionó Escape");
            return false;
        }
        ov.esc_was_down = esc_down;

        let dt = ov.last_tick.elapsed().as_secs_f32().clamp(0.004, 0.1);
        ov.last_tick = Instant::now();
        ov.phase = (ov.phase + dt * 3.4) % std::f32::consts::TAU;

        let main_bounds = unsafe { CGDisplayBounds(CGMainDisplayID()) };
        let main_w = main_bounds.size.width.max(640.0);
        let main_h = main_bounds.size.height.max(480.0);
        let scale = backing_scale_factor().min(2.0);

        // 1. Update & render custom glowing Cockpit cursor panel.
        let phase = ov.phase;
        if st.custom_cursor_enabled && st.cursor_visible {
            let tx = st.cursor_x as f32;
            let ty = st.cursor_y as f32;
            let was_init = ov.flight_init;
            ov.flight
                .set_target_with_speed(tx, ty, st.click_seq, was_init, st.speed_preset);
            ov.flight_init = true;
            ov.flight.step(dt);

            let logical = CURSOR_CANVAS_LOGICAL as f64;
            let px_dim = (CURSOR_CANVAS_LOGICAL as f32 * scale).round() as u32;
            let needed = (px_dim as usize) * (px_dim as usize) * 4;
            if ov.cursor_buf.len() != needed {
                ov.cursor_buf.resize(needed, 0);
            }

            let params = CursorRenderParams {
                accent_hex: st.theme_accent_hex,
                glow_hex: st.theme_glow_hex,
                phase,
                scale: ov.flight.click_scale(),
                tilt_rad: ov.flight.tilt_rad,
                glow_enabled: st.cursor_glow_enabled,
                ripple_t: ov.flight.ripple_progress(),
                voice_pulse: if st.voice_active {
                    0.5 + 0.5 * (phase * 2.2).sin()
                } else {
                    0.0
                },
            };
            render_cursor_bitmap(
                &mut ov.cursor_buf,
                px_dim,
                px_dim,
                scale,
                params,
                PixelFormat::RgbaPremul,
            );

            let cg_x = (ov.flight.cur_x - CURSOR_HOTSPOT_LOGICAL) as f64;
            let cg_y = (ov.flight.cur_y - CURSOR_HOTSPOT_LOGICAL) as f64;
            let (ax, ay, aw, ah) = cg_to_appkit_rect(cg_x, cg_y, logical, logical, main_h);
            let frame = CGRect::new(ax, ay, aw, ah);

            unsafe {
                if ov.cursor_panel.is_none() {
                    // NSScreenSaverWindowLevel (1000) so cursor floats cleanly above all apps.
                    ov.cursor_panel = create_clickthrough_panel(frame, 1000);
                }
                if let Some(panel) = ov.cursor_panel {
                    set_panel_frame(panel, frame);
                    if let Some(view) =
                        make_image_view_from_rgba(&ov.cursor_buf, px_dim, px_dim, logical, logical)
                    {
                        msg1_id(panel, c"setContentView:", view);
                        msg0_void(view, c"release");
                    }
                    msg0_void(panel, c"orderFrontRegardless");
                }
            }
        } else if let Some(panel) = ov.cursor_panel {
            unsafe { msg1_id(panel, c"orderOut:", null_mut()) };
        }

        // 2. Update target element bounding-box highlight or `pc_annotate` callout box.
        if let Some(rect @ [rx, ry, rw, rh]) = st.active_highlight_rect(now) {
            if rw >= 8 && rh >= 8 && rw <= 2400 && rh <= 1600 {
                let pad = 8.0f64;
                let logical_w = (rw as f64) + pad * 2.0;
                let logical_h = (rh as f64) + pad * 2.0;
                let px_w = ((logical_w as f32) * scale).round().clamp(16.0, 2048.0) as u32;
                let px_h = ((logical_h as f32) * scale).round().clamp(16.0, 1440.0) as u32;
                let needed = (px_w as usize) * (px_h as usize) * 4;
                if ov.target_buf.len() != needed {
                    ov.target_buf.resize(needed, 0);
                }
                render_target_highlight_bitmap(
                    &mut ov.target_buf,
                    px_w,
                    px_h,
                    scale,
                    st.theme_accent_hex,
                    st.theme_glow_hex,
                    phase,
                    PixelFormat::RgbaPremul,
                );
                let (ax, ay, aw, ah) = cg_to_appkit_rect(
                    rx as f64 - pad,
                    ry as f64 - pad,
                    logical_w,
                    logical_h,
                    main_h,
                );
                let frame = CGRect::new(ax, ay, aw, ah);
                unsafe {
                    if ov.target_panel.is_none() {
                        ov.target_panel = create_clickthrough_panel(frame, 999);
                    }
                    if let Some(panel) = ov.target_panel {
                        set_panel_frame(panel, frame);
                        if let Some(view) = make_image_view_from_rgba(
                            &ov.target_buf,
                            px_w,
                            px_h,
                            logical_w,
                            logical_h,
                        ) {
                            msg1_id(panel, c"setContentView:", view);
                            msg0_void(view, c"release");
                        }
                        msg0_void(panel, c"orderFrontRegardless");
                    }
                }
                ov.last_target_rect = Some(rect);
            }
        } else if ov.last_target_rect.take().is_some()
            && let Some(panel) = ov.target_panel
        {
            unsafe { msg1_id(panel, c"orderOut:", null_mut()) };
        }

        // 3. Top-center sleek floating status pill (suppressed in Dive In when Pet HUD is active).
        if st.dive_in_pet_hud {
            if let Some(panel) = ov.pill_panel {
                unsafe { msg1_id(panel, c"orderOut:", null_mut()) };
            }
        } else {
            let pill_w = 320.0f64;
            let pill_h = 34.0f64;
            let pill_key = (st.action_label.clone(), st.theme_accent_hex, st.theme_is_dark);
            let pill_cg_x = (main_w - pill_w) * 0.5;
            let pill_cg_y = 44.0; // Sits gracefully below the macOS menu bar & notch.
            let (px, py, pw, ph) = cg_to_appkit_rect(pill_cg_x, pill_cg_y, pill_w, pill_h, main_h);
            let pill_frame = CGRect::new(px, py, pw, ph);

            unsafe {
                let need_rebuild = ov.pill_panel.is_none() || ov.last_pill_key != pill_key;
                if ov.pill_panel.is_none() {
                    ov.pill_panel = create_clickthrough_panel(pill_frame, 1001);
                }
                if let Some(panel) = ov.pill_panel {
                    if need_rebuild {
                        set_panel_frame(panel, pill_frame);
                        if let Some(view) = create_hud_pill_view(
                            pill_w,
                            pill_h,
                            &st.action_label,
                            st.theme_accent_hex,
                            st.theme_is_dark,
                        ) {
                            msg1_id(panel, c"setContentView:", view);
                            msg0_void(view, c"release");
                        }
                        ov.last_pill_key = pill_key;
                    }
                    msg0_void(panel, c"orderFrontRegardless");
                }
            }
        }

        ov.visible = true;
        true
    })
}

/// Immediately hides all native macOS overlay panels (called on shutdown).
pub fn hide_macos_overlay_on_main_thread() {
    if unsafe { pthread_main_np() } == 0 {
        return;
    }
    MAC_OVERLAY.with(|cell| cell.borrow_mut().hide_all());
}
