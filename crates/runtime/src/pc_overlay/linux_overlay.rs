//! Native Linux X11/XWayland click-through overlay for Cockpit Dive In Mode.
//!
//! Uses runtime `dlopen` against `libX11.so.6` and `libXext.so.6` (zero extra shared-library
//! link dependencies and safe no-op fallback on headless or pure Wayland sessions without XWayland):
//! 1. **Glowing Custom Cursor Window** (`96×96`, 32-bit ARGB TrueColor): rounded arrowhead pointer
//!    tinted to the active Cockpit theme with pulsing radiant under-glow, smooth flight interpolation,
//!    and click ripple.
//! 2. **Target Element Highlight Window**: glowing frame around the active AT-SPI2 / UI target.
//! 3. **Global Escape Kill Switch**: polls `XQueryKeymap` for `XK_Escape` while Dive In Mode is live.

#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::{null, null_mut};
use std::time::{Instant, SystemTime};

use super::cursor_render::{
    CURSOR_CANVAS_LOGICAL, CURSOR_HOTSPOT_LOGICAL, CursorFlight, CursorRenderParams, PixelFormat,
    render_cursor_bitmap, render_target_highlight_bitmap,
};
use super::state::{PcControlState, abort_pc_control, load_state_cached, now_ms};

const RTLD_LAZY: c_int = 1;
const TRUE_COLOR: c_int = 4;
const INPUT_OUTPUT: c_uint = 1;
const ALLOC_NONE: c_int = 0;
const Z_PIXMAP: c_int = 2;

const CW_BACK_PIXEL: c_ulong = 1 << 1;
const CW_BORDER_PIXEL: c_ulong = 1 << 3;
const CW_OVERRIDE_REDIRECT: c_ulong = 1 << 9;
const CW_COLORMAP: c_ulong = 1 << 13;

const SHAPE_SET: c_int = 0;
const SHAPE_INPUT: c_int = 2;
const YX_BANDED: c_int = 3;
const XK_ESCAPE: c_ulong = 0xFF1B;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XVisualInfo {
    visual: *mut c_void,
    visualid: c_ulong,
    screen: c_int,
    depth: c_int,
    class: c_int,
    red_mask: c_ulong,
    green_mask: c_ulong,
    blue_mask: c_ulong,
    colormap_size: c_int,
    bits_per_rgb: c_int,
}

impl Default for XVisualInfo {
    fn default() -> Self {
        Self {
            visual: null_mut(),
            visualid: 0,
            screen: 0,
            depth: 0,
            class: 0,
            red_mask: 0,
            green_mask: 0,
            blue_mask: 0,
            colormap_size: 0,
            bits_per_rgb: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XSetWindowAttributes {
    background_pixmap: c_ulong,
    background_pixel: c_ulong,
    border_pixmap: c_ulong,
    border_pixel: c_ulong,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: c_int,
    event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: c_int,
    colormap: c_ulong,
    cursor: c_ulong,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct XRectangle {
    x: i16,
    y: i16,
    width: u16,
    height: u16,
}

type XErrorHandler = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;

unsafe extern "C" fn ignore_x11_error(_dpy: *mut c_void, _ev: *mut c_void) -> c_int {
    0
}

struct X11Api {
    x_open_display: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    x_close_display: unsafe extern "C" fn(*mut c_void) -> c_int,
    x_default_screen: unsafe extern "C" fn(*mut c_void) -> c_int,
    x_root_window: unsafe extern "C" fn(*mut c_void, c_int) -> c_ulong,
    x_match_visual_info:
        unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int, *mut XVisualInfo) -> c_int,
    x_create_colormap:
        unsafe extern "C" fn(*mut c_void, c_ulong, *mut c_void, c_int) -> c_ulong,
    x_free_colormap: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int,
    x_create_window: unsafe extern "C" fn(
        *mut c_void,
        c_ulong,
        c_int,
        c_int,
        c_uint,
        c_uint,
        c_uint,
        c_int,
        c_uint,
        *mut c_void,
        c_ulong,
        *mut XSetWindowAttributes,
    ) -> c_ulong,
    x_destroy_window: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int,
    x_create_gc: unsafe extern "C" fn(*mut c_void, c_ulong, c_ulong, *mut c_void) -> *mut c_void,
    x_free_gc: unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int,
    x_create_image: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        c_uint,
        c_int,
        c_int,
        *mut c_char,
        c_uint,
        c_uint,
        c_int,
        c_int,
    ) -> *mut c_void,
    x_put_image: unsafe extern "C" fn(
        *mut c_void,
        c_ulong,
        *mut c_void,
        *mut c_void,
        c_int,
        c_int,
        c_int,
        c_int,
        c_uint,
        c_uint,
    ) -> c_int,
    x_free: unsafe extern "C" fn(*mut c_void) -> c_int,
    x_map_raised: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int,
    x_unmap_window: unsafe extern "C" fn(*mut c_void, c_ulong) -> c_int,
    x_move_resize_window:
        unsafe extern "C" fn(*mut c_void, c_ulong, c_int, c_int, c_uint, c_uint) -> c_int,
    x_flush: unsafe extern "C" fn(*mut c_void) -> c_int,
    x_keysym_to_keycode: unsafe extern "C" fn(*mut c_void, c_ulong) -> u8,
    x_query_keymap: unsafe extern "C" fn(*mut c_void, *mut u8) -> c_int,
    x_set_error_handler: unsafe extern "C" fn(XErrorHandler) -> *mut c_void,
    x_shape_combine_rectangles: Option<
        unsafe extern "C" fn(
            *mut c_void,
            c_ulong,
            c_int,
            c_int,
            c_int,
            *const XRectangle,
            c_int,
            c_int,
            c_int,
        ),
    >,
}

unsafe fn load_sym<T>(handle: *mut c_void, name: &CStr) -> Option<T> {
    let ptr = unsafe { dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy(&ptr) })
}

impl X11Api {
    fn load() -> Option<Self> {
        unsafe {
            let x11 = dlopen(c"libX11.so.6".as_ptr(), RTLD_LAZY);
            if x11.is_null() {
                return None;
            }
            let xext = dlopen(c"libXext.so.6".as_ptr(), RTLD_LAZY);
            let x_shape_combine_rectangles = if !xext.is_null() {
                load_sym(xext, c"XShapeCombineRectangles")
            } else {
                None
            };
            Some(Self {
                x_open_display: load_sym(x11, c"XOpenDisplay")?,
                x_close_display: load_sym(x11, c"XCloseDisplay")?,
                x_default_screen: load_sym(x11, c"XDefaultScreen")?,
                x_root_window: load_sym(x11, c"XRootWindow")?,
                x_match_visual_info: load_sym(x11, c"XMatchVisualInfo")?,
                x_create_colormap: load_sym(x11, c"XCreateColormap")?,
                x_free_colormap: load_sym(x11, c"XFreeColormap")?,
                x_create_window: load_sym(x11, c"XCreateWindow")?,
                x_destroy_window: load_sym(x11, c"XDestroyWindow")?,
                x_create_gc: load_sym(x11, c"XCreateGC")?,
                x_free_gc: load_sym(x11, c"XFreeGC")?,
                x_create_image: load_sym(x11, c"XCreateImage")?,
                x_put_image: load_sym(x11, c"XPutImage")?,
                x_free: load_sym(x11, c"XFree")?,
                x_map_raised: load_sym(x11, c"XMapRaised")?,
                x_unmap_window: load_sym(x11, c"XUnmapWindow")?,
                x_move_resize_window: load_sym(x11, c"XMoveResizeWindow")?,
                x_flush: load_sym(x11, c"XFlush")?,
                x_keysym_to_keycode: load_sym(x11, c"XKeysymToKeycode")?,
                x_query_keymap: load_sym(x11, c"XQueryKeymap")?,
                x_set_error_handler: load_sym(x11, c"XSetErrorHandler")?,
                x_shape_combine_rectangles,
            })
        }
    }
}

struct X11Context {
    api: X11Api,
    display: *mut c_void,
    root: c_ulong,
    vinfo: XVisualInfo,
    colormap: c_ulong,
    esc_keycode: u8,
    cursor_win: c_ulong,
    cursor_gc: *mut c_void,
    target_win: c_ulong,
    target_gc: *mut c_void,
    cursor_mapped: bool,
    target_mapped: bool,
}

impl X11Context {
    fn connect() -> Option<Self> {
        let api = X11Api::load()?;
        unsafe {
            let _ = (api.x_set_error_handler)(ignore_x11_error);
            let display = (api.x_open_display)(null());
            if display.is_null() {
                return None;
            }
            let screen = (api.x_default_screen)(display);
            let root = (api.x_root_window)(display, screen);
            let mut vinfo = XVisualInfo::default();
            if (api.x_match_visual_info)(display, screen, 32, TRUE_COLOR, &mut vinfo) == 0
                || vinfo.visual.is_null()
            {
                (api.x_close_display)(display);
                return None;
            }
            let colormap = (api.x_create_colormap)(display, root, vinfo.visual, ALLOC_NONE);
            let esc_keycode = (api.x_keysym_to_keycode)(display, XK_ESCAPE);
            Some(Self {
                api,
                display,
                root,
                vinfo,
                colormap,
                esc_keycode,
                cursor_win: 0,
                cursor_gc: null_mut(),
                target_win: 0,
                target_gc: null_mut(),
                cursor_mapped: false,
                target_mapped: false,
            })
        }
    }

    unsafe fn create_clickthrough_window(&self, x: i32, y: i32, w: u32, h: u32) -> (c_ulong, *mut c_void) {
        let mut attrs = XSetWindowAttributes {
            background_pixel: 0,
            border_pixel: 0,
            override_redirect: 1,
            colormap: self.colormap,
            ..Default::default()
        };
        let mask = CW_BACK_PIXEL | CW_BORDER_PIXEL | CW_OVERRIDE_REDIRECT | CW_COLORMAP;
        let win = unsafe {
            (self.api.x_create_window)(
                self.display,
                self.root,
                x,
                y,
                w.max(1),
                h.max(1),
                0,
                self.vinfo.depth,
                INPUT_OUTPUT,
                self.vinfo.visual,
                mask,
                &mut attrs,
            )
        };
        if win == 0 {
            return (0, null_mut());
        }
        if let Some(shape_fn) = self.api.x_shape_combine_rectangles {
            // Empty input region makes the overlay 100% click-through under X11 / XWayland.
            unsafe {
                shape_fn(self.display, win, SHAPE_INPUT, 0, 0, null(), 0, SHAPE_SET, YX_BANDED);
            }
        }
        let gc = unsafe { (self.api.x_create_gc)(self.display, win, 0, null_mut()) };
        (win, gc)
    }

    unsafe fn blit_bgra(&self, win: c_ulong, gc: *mut c_void, buf: &mut [u8], w: u32, h: u32) {
        if win == 0 || gc.is_null() || w == 0 || h == 0 {
            return;
        }
        let ximg = unsafe {
            (self.api.x_create_image)(
                self.display,
                self.vinfo.visual,
                32,
                Z_PIXMAP,
                0,
                buf.as_mut_ptr() as *mut c_char,
                w,
                h,
                32,
                0,
            )
        };
        if ximg.is_null() {
            return;
        }
        unsafe {
            (self.api.x_put_image)(self.display, win, gc, ximg, 0, 0, 0, 0, w, h);
            // XFree frees only the XImage header; `buf` remains owned by Rust.
            (self.api.x_free)(ximg);
        }
    }

    fn is_escape_down(&self) -> bool {
        if self.esc_keycode == 0 {
            return false;
        }
        let mut keys = [0u8; 32];
        unsafe {
            (self.api.x_query_keymap)(self.display, keys.as_mut_ptr());
        }
        let idx = (self.esc_keycode / 8) as usize;
        let bit = 1u8 << (self.esc_keycode % 8);
        idx < keys.len() && (keys[idx] & bit) != 0
    }

    fn hide_all(&mut self) {
        if !self.cursor_mapped && !self.target_mapped {
            return;
        }
        unsafe {
            if self.cursor_mapped && self.cursor_win != 0 {
                (self.api.x_unmap_window)(self.display, self.cursor_win);
                self.cursor_mapped = false;
            }
            if self.target_mapped && self.target_win != 0 {
                (self.api.x_unmap_window)(self.display, self.target_win);
                self.target_mapped = false;
            }
            (self.api.x_flush)(self.display);
        }
    }
}

impl Drop for X11Context {
    fn drop(&mut self) {
        unsafe {
            if !self.cursor_gc.is_null() {
                (self.api.x_free_gc)(self.display, self.cursor_gc);
            }
            if self.cursor_win != 0 {
                (self.api.x_destroy_window)(self.display, self.cursor_win);
            }
            if !self.target_gc.is_null() {
                (self.api.x_free_gc)(self.display, self.target_gc);
            }
            if self.target_win != 0 {
                (self.api.x_destroy_window)(self.display, self.target_win);
            }
            if self.colormap != 0 {
                (self.api.x_free_colormap)(self.display, self.colormap);
            }
            if !self.display.is_null() {
                (self.api.x_close_display)(self.display);
            }
        }
    }
}

struct LinuxOverlayState {
    x11: Option<X11Context>,
    connect_failed: bool,
    flight: CursorFlight,
    flight_init: bool,
    phase: f32,
    last_tick: Instant,
    cursor_buf: Vec<u8>,
    target_buf: Vec<u8>,
    esc_was_down: bool,
    cached_state: Option<(Option<(Option<SystemTime>, u64, u64)>, PcControlState)>,
}

impl Default for LinuxOverlayState {
    fn default() -> Self {
        Self {
            x11: None,
            connect_failed: false,
            flight: CursorFlight::default(),
            flight_init: false,
            phase: 0.0,
            last_tick: Instant::now(),
            cursor_buf: Vec::new(),
            target_buf: Vec::new(),
            esc_was_down: false,
            cached_state: None,
        }
    }
}

impl LinuxOverlayState {
    fn hide_all(&mut self) {
        if let Some(ref mut x11) = self.x11 {
            x11.hide_all();
        }
        self.flight_init = false;
    }
}

thread_local! {
    static LINUX_OVERLAY: RefCell<LinuxOverlayState> = RefCell::new(LinuxOverlayState::default());
}

/// Synchronizes Cockpit's native Linux click-through Dive In Mode overlay on the UI thread.
/// Returns `true` while visibly active (~30fps) and `false` once idle so the background poller
/// stays off the main thread.
pub fn sync_linux_overlay_on_main_thread() -> bool {
    let now = now_ms();

    LINUX_OVERLAY.with(|cell| {
        let mut ov = cell.borrow_mut();
        let st = load_state_cached(&mut ov.cached_state);
        let is_live = st.is_live_at(now);

        if !is_live {
            ov.esc_was_down = false;
            ov.hide_all();
            return false;
        }

        if ov.x11.is_none() && !ov.connect_failed {
            match X11Context::connect() {
                Some(ctx) => ov.x11 = Some(ctx),
                None => {
                    ov.connect_failed = true;
                    return false;
                }
            }
        }
        if ov.x11.is_none() {
            return false;
        }

        let esc_down = ov.x11.as_ref().is_some_and(X11Context::is_escape_down);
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
        let phase = ov.phase;

        // 1. Update & render glowing Cockpit cursor window.
        let dim = CURSOR_CANVAS_LOGICAL;
        let mut cursor_pos: Option<(i32, i32)> = None;
        if st.custom_cursor_enabled && st.cursor_visible {
            let was_init = ov.flight_init;
            ov.flight.set_target_with_speed(
                st.cursor_x as f32,
                st.cursor_y as f32,
                st.click_seq,
                was_init,
                st.speed_preset,
            );
            ov.flight_init = true;
            ov.flight.step(dt);

            let needed = (dim as usize) * (dim as usize) * 4;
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
                dim,
                dim,
                1.0,
                params,
                PixelFormat::BgraPremul,
            );
            let wx = (ov.flight.cur_x - CURSOR_HOTSPOT_LOGICAL).round() as i32;
            let wy = (ov.flight.cur_y - CURSOR_HOTSPOT_LOGICAL).round() as i32;
            cursor_pos = Some((wx, wy));
        }

        // 2. Render target element highlight or `pc_annotate` callout box.
        let mut target_box: Option<(i32, i32, u32, u32)> = None;
        if let Some([rx, ry, rw, rh]) = st.active_highlight_rect(now)
            && rw >= 8
            && rh >= 8
            && rw <= 2400
            && rh <= 1600
        {
            let pad = 8;
            let tw = (rw + pad * 2).clamp(16, 2048) as u32;
            let th = (rh + pad * 2).clamp(16, 1440) as u32;
            let needed = (tw as usize) * (th as usize) * 4;
            if ov.target_buf.len() != needed {
                ov.target_buf.resize(needed, 0);
            }
            render_target_highlight_bitmap(
                &mut ov.target_buf,
                tw,
                th,
                1.0,
                st.theme_accent_hex,
                st.theme_glow_hex,
                phase,
                PixelFormat::BgraPremul,
            );
            target_box = Some((rx - pad, ry - pad, tw, th));
        }

        let LinuxOverlayState {
            x11,
            cursor_buf,
            target_buf,
            ..
        } = &mut *ov;
        let Some(x11) = x11.as_mut() else {
            return false;
        };

        unsafe {
            if let Some((tx, ty, tw, th)) = target_box {
                if x11.target_win == 0 {
                    let (w, gc) = x11.create_clickthrough_window(tx, ty, tw, th);
                    x11.target_win = w;
                    x11.target_gc = gc;
                }
                if x11.target_win != 0 {
                    (x11.api.x_move_resize_window)(x11.display, x11.target_win, tx, ty, tw, th);
                    if !x11.target_mapped {
                        (x11.api.x_map_raised)(x11.display, x11.target_win);
                        x11.target_mapped = true;
                    }
                    x11.blit_bgra(x11.target_win, x11.target_gc, target_buf, tw, th);
                }
            } else if x11.target_mapped && x11.target_win != 0 {
                (x11.api.x_unmap_window)(x11.display, x11.target_win);
                x11.target_mapped = false;
            }

            if let Some((wx, wy)) = cursor_pos {
                if x11.cursor_win == 0 {
                    let (w, gc) = x11.create_clickthrough_window(wx, wy, dim, dim);
                    x11.cursor_win = w;
                    x11.cursor_gc = gc;
                }
                if x11.cursor_win != 0 {
                    (x11.api.x_move_resize_window)(x11.display, x11.cursor_win, wx, wy, dim, dim);
                    (x11.api.x_map_raised)(x11.display, x11.cursor_win);
                    x11.cursor_mapped = true;
                    x11.blit_bgra(x11.cursor_win, x11.cursor_gc, cursor_buf, dim, dim);
                }
            } else if x11.cursor_mapped && x11.cursor_win != 0 {
                (x11.api.x_unmap_window)(x11.display, x11.cursor_win);
                x11.cursor_mapped = false;
            }

            (x11.api.x_flush)(x11.display);
        }

        true
    })
}

/// Immediately hides all native Linux overlay windows (called on shutdown).
pub fn hide_linux_overlay_on_main_thread() {
    LINUX_OVERLAY.with(|cell| cell.borrow_mut().hide_all());
}
