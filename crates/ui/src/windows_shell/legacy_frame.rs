//! Eliminates the invisible 7–8px Win32 `WS_THICKFRAME` non-client border halo on both
//! Windows 10 and Windows 11 while preserving native resize hit-tests, Aero Snap,
//! hardware-antialiased Win11 rounded corners (`DWMWCP_ROUND`), Win10 rounded clipping,
//! and continuous Acrylic blur across maximize, minimize, restore, and focus transitions.

use std::cell::Cell;

const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_NCLBUTTONDOWN: u32 = 0x00a1;
const WM_DPICHANGED: u32 = 0x02e0;
const WM_DWMCOMPOSITIONCHANGED: u32 = 0x031e;
const WM_APP_REAPPLY_BACKDROP: u32 = 0x8041;
const SIZE_RESTORED: usize = 0;
const SIZE_MINIMIZED: usize = 1;
const SIZE_MAXIMIZED: usize = 2;
const GWL_STYLE: i32 = -16;
const WS_THICKFRAME: i32 = 0x0004_0000;
const WS_SYSMENU: i32 = 0x0008_0000;
const WS_CAPTION: i32 = 0x00C0_0000;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const HTMINBUTTON: isize = 8;
const HTMAXBUTTON: isize = 9;
const HTCLOSE: isize = 20;
const RESIZE_BAND_DIP: u32 = 5;
const BUTTON_EDGE_BAND_DIP: u32 = 2;
const SUBCLASS_ID: usize = 1;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[derive(Default)]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[allow(dead_code)]
#[repr(C)]
struct NcCalcSizeParams {
    rgrc: [Rect; 3],
    lppos: *mut std::ffi::c_void,
}

#[allow(dead_code)]
#[repr(C)]
struct WindowPos {
    hwnd: isize,
    hwnd_insert_after: isize,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    flags: u32,
}

#[allow(dead_code)]
#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: Rect,
    rc_work: Rect,
    dw_flags: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Region {
    rect: Rect,
    dpi: u32,
}

struct FrameState {
    applied: Cell<Option<Region>>,
    fullscreen: Cell<bool>,
    win11_corners: Cell<bool>,
    last_zoomed: Cell<bool>,
    was_minimized: Cell<bool>,
    reapply_pending: Cell<bool>,
}

type SubclassProc = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(hwnd: isize, proc: SubclassProc, id: usize, data: usize) -> i32;
    fn GetWindowSubclass(hwnd: isize, proc: SubclassProc, id: usize, data: *mut usize) -> i32;
    fn RemoveWindowSubclass(hwnd: isize, proc: SubclassProc, id: usize) -> i32;
    fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: isize, point: *mut Point) -> i32;
    fn ScreenToClient(hwnd: isize, point: *mut Point) -> i32;
    fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
    fn SetWindowLongW(hwnd: isize, index: i32, new_long: i32) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    fn SetWindowPos(
        hwnd: isize,
        hwnd_insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uflags: u32,
    ) -> i32;
    fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
    fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(left: i32, top: i32, right: i32, bottom: i32, w: i32, h: i32) -> isize;
    fn DeleteObject(object: isize) -> i32;
}

/// Installs the borderless zero-halo frame subclass on `hwnd` (Windows 10 and Windows 11)
/// and syncs corner clipping (`DWMWCP_ROUND` on Win11, `SetWindowRgn` on Win10).
/// Returns `true` when Win10 GDI rounded clipping is currently active.
pub(super) fn install_and_sync(
    hwnd: isize,
    is_fullscreen: Option<bool>,
    win11_corners: bool,
) -> bool {
    // The subclass and its state are owned by the GPUI window's UI thread.
    unsafe {
        let mut data = 0;
        let mut freshly_installed = false;
        if GetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, &mut data) == 0 {
            let state = Box::into_raw(Box::new(FrameState {
                applied: Cell::new(None),
                fullscreen: Cell::new(is_fullscreen.unwrap_or(false)),
                win11_corners: Cell::new(win11_corners),
                last_zoomed: Cell::new(IsZoomed(hwnd) != 0),
                was_minimized: Cell::new(IsIconic(hwnd) != 0),
                reapply_pending: Cell::new(false),
            }));
            data = state as usize;
            if SetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, data) == 0 {
                drop(Box::from_raw(state));
                tracing::warn!("Could not install Windows window frame");
                return false;
            }
            freshly_installed = true;
        }
        let state = &*(data as *const FrameState);
        let frame_mode_changed = state.win11_corners.replace(win11_corners) != win11_corners;
        if let Some(fs) = is_fullscreen {
            state.fullscreen.set(fs);
        }
        // GPUI creates normal windows with `WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX`
        // WITHOUT `WS_CAPTION`.
        // - Adding `WS_CAPTION` gives authentic factory Windows 11 hardware-antialiased
        //   `DWMWCP_ROUND` corners, 1px border, and native drop shadow.
        // - Clearing `WS_SYSMENU` prevents Windows DWM from compositing native `— ❐ ✕` caption
        //   buttons behind our translucent DirectComposition swapchain (which otherwise appear as
        //   a duplicate ghost row above Cockpit's custom `— □ ×` controls), while keeping GPUI's
        //   `HTMINBUTTON`/`HTMAXBUTTON`/`HTCLOSE` handling and Aero Snap 100% functional.
        let mut style_changed = false;
        if !state.fullscreen.get() {
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let desired_style = (style | WS_CAPTION) & !WS_SYSMENU;
            if (style & WS_THICKFRAME) != 0 && desired_style != style {
                SetWindowLongW(hwnd, GWL_STYLE, desired_style);
                style_changed = true;
            }
        }
        if freshly_installed || style_changed || frame_mode_changed {
            // Trigger an immediate WM_NCCALCSIZE pass so DWM latches the updated WS_CAPTION
            // frame and native Win11 rounded corners from frame 1.
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        if !win11_corners {
            update_win10_region(hwnd, state);
            state.applied.get().is_some()
        } else {
            if state.applied.replace(None).is_some() {
                let _ = SetWindowRgn(hwnd, 0, 1);
            }
            false
        }
    }
}

/// Schedules a coalesced post-layout backdrop & corner refresh on the window's UI thread.
pub(super) fn schedule_reapply_backdrop(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, &mut data) != 0 && data != 0 {
            let st = &*(data as *const FrameState);
            if !st.reapply_pending.replace(true) {
                let _ = PostMessageW(hwnd, WM_APP_REAPPLY_BACKDROP, 0, 0);
            }
        } else {
            let _ = PostMessageW(hwnd, WM_APP_REAPPLY_BACKDROP, 0, 0);
        }
    }
}

unsafe extern "system" fn frame_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    id: usize,
    data: usize,
) -> isize {
    // SAFETY: comctl32 dispatches the installed subclass on the window thread with its live state.
    unsafe {
        let state = data as *mut FrameState;
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, frame_proc, id);
            drop(Box::from_raw(state));
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        if msg == WM_APP_REAPPLY_BACKDROP {
            (*state).reapply_pending.set(false);
            if IsIconic(hwnd) == 0 {
                super::reapply_windows_backdrop_for_hwnd(hwnd);
            }
            return 0;
        }

        // Custom borderless client area calculation:
        // - Maximized: snap cleanly to `rcWork` (with 1px bottom inset when taskbar auto-hides so
        //   DWM never promotes the window into exclusive fullscreen MPO and strips Acrylic blur).
        // - Windowed on Windows 11 22H2+ (`win11_corners = true`, native `DWMWA_SYSTEMBACKDROP_TYPE`):
        //   let `DefWindowProcW` compute the standard invisible left/right/bottom resize border and
        //   restore ONLY `rgrc[0].top = saved_top`. Keeping the standard left/right/bottom frame
        //   metrics is what tells Windows 11 DWM to clip BOTH Acrylic and GPUI's DirectComposition
        //   swapchain to authentic 8px hardware-antialiased rounded corners (`DWMWCP_ROUND`) with
        //   native 1px border & drop shadow (and zero 7px halo because WCA is disabled!).
        // - Windowed on Windows 10 / Win11 21H2 (`win11_corners = false`, WCA Acrylic):
        //   keep `rgrc[0] == WindowRect` (0px non-client margin) and clip via `SetWindowRgn`.
        if msg == WM_NCCALCSIZE && wparam != 0 && lparam != 0 && !(*state).fullscreen.get() {
            if IsZoomed(hwnd) != 0 {
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if hmon != 0 {
                    let mut mi = MonitorInfo {
                        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                        rc_monitor: Rect::default(),
                        rc_work: Rect::default(),
                        dw_flags: 0,
                    };
                    if GetMonitorInfoW(hmon, &mut mi) != 0 {
                        let mut rect = mi.rc_work;
                        if rect == mi.rc_monitor && rect.bottom > rect.top + 1 {
                            rect.bottom -= 1;
                        }
                        let params = &mut *(lparam as *mut NcCalcSizeParams);
                        params.rgrc[0] = rect;
                        return 0;
                    }
                }
            }
            if (*state).win11_corners.get() {
                let params = &mut *(lparam as *mut NcCalcSizeParams);
                let saved_top = params.rgrc[0].top;
                let res = DefWindowProcW(hwnd, msg, wparam, lparam);
                params.rgrc[0].top = saved_top;
                return res;
            }
            return 0;
        }

        let looks_borderless_fs =
            (*state).fullscreen.get() || (GetWindowLongW(hwnd, GWL_STYLE) & WS_THICKFRAME) == 0;
        if msg == WM_WINDOWPOSCHANGING && lparam != 0 && looks_borderless_fs {
            let pos = &mut *(lparam as *mut WindowPos);
            if (pos.flags & SWP_NOSIZE) == 0 && (pos.flags & SWP_NOMOVE) == 0 {
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if hmon != 0 {
                    let mut mi = MonitorInfo {
                        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                        rc_monitor: Rect::default(),
                        rc_work: Rect::default(),
                        dw_flags: 0,
                    };
                    if GetMonitorInfoW(hmon, &mut mi) != 0 {
                        let mon_w = mi.rc_monitor.right - mi.rc_monitor.left;
                        let mon_h = mi.rc_monitor.bottom - mi.rc_monitor.top;
                        // Keep borderless fullscreen 1px shy of full monitor height so Windows 11
                        // DWM never promotes the window into exclusive MPO fullscreen bypass
                        // (which strips Desktop Acrylic blur and turns the glass backdrop opaque).
                        if pos.x == mi.rc_monitor.left
                            && pos.y == mi.rc_monitor.top
                            && pos.cx == mon_w
                            && pos.cy == mon_h
                            && mon_h > 1
                        {
                            pos.cy -= 1;
                        }
                    }
                }
            }
        }

        if msg == WM_NCPAINT && !(*state).fullscreen.get() {
            // Suppress legacy GDI non-client frame painting completely so classic borders
            // or caption glyphs never flash over our custom DirectComposition titlebar.
            return 0;
        }

        if msg == WM_NCACTIVATE && !(*state).fullscreen.get() {
            // Passing lparam = -1 updates DWM active border/shadow state without letting
            // legacy GDI ever paint a classic Win32 caption bar over our custom titlebar.
            return DefSubclassProc(hwnd, msg, wparam, -1);
        }

        if msg == WM_NCLBUTTONDOWN && (10..=17).contains(&wparam) {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }

        let result = DefSubclassProc(hwnd, msg, wparam, lparam);

        if msg == WM_NCHITTEST
            && !(*state).fullscreen.get()
            && IsZoomed(hwnd) == 0
            && (GetWindowLongW(hwnd, GWL_STYLE) & WS_THICKFRAME) != 0
        {
            let dpi = match GetDpiForWindow(hwnd) {
                0 => 96,
                d => d,
            };
            return resize_hit(hwnd, lparam, dpi, result);
        }

        if msg == WM_SIZE || msg == WM_WINDOWPOSCHANGED || msg == WM_DPICHANGED {
            let mut current_data = 0;
            if GetWindowSubclass(hwnd, frame_proc, id, &mut current_data) != 0
                && current_data == data
            {
                let st = &*state;
                let iconic = IsIconic(hwnd) != 0 || (msg == WM_SIZE && wparam == SIZE_MINIMIZED);
                if iconic {
                    st.was_minimized.set(true);
                } else {
                    if !st.fullscreen.get() {
                        // GPUI's `toggle_fullscreen` restores its saved style (which re-adds
                        // `WS_SYSMENU` and drops `WS_CAPTION`). Re-enforce our clean rounded
                        // no-double-button style whenever we return to windowed/maximized mode.
                        let style = GetWindowLongW(hwnd, GWL_STYLE);
                        let desired_style = (style | WS_CAPTION) & !WS_SYSMENU;
                        if (style & WS_THICKFRAME) != 0 && desired_style != style {
                            SetWindowLongW(hwnd, GWL_STYLE, desired_style);
                            let _ = SetWindowPos(
                                hwnd,
                                0,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE
                                    | SWP_NOSIZE
                                    | SWP_NOZORDER
                                    | SWP_NOACTIVATE
                                    | SWP_FRAMECHANGED,
                            );
                        }
                    }
                    let zoomed = IsZoomed(hwnd) != 0;
                    let zoomed_changed = st.last_zoomed.replace(zoomed) != zoomed;
                    let restored_from_min = st.was_minimized.replace(false);
                    if st.win11_corners.get() {
                        let flat = st.fullscreen.get() || zoomed;
                        let _ = super::set_win11_corner_pref(hwnd, flat);
                    } else {
                        update_win10_region(hwnd, st);
                    }
                    let size_state_transition =
                        msg == WM_SIZE && (wparam == SIZE_MAXIMIZED || wparam == SIZE_RESTORED);
                    if zoomed_changed || restored_from_min || size_state_transition {
                        super::reapply_windows_backdrop_for_hwnd(hwnd);
                        // Also schedule a coalesced post-layout reapply so DWM backdrop stays
                        // active AFTER GPUI finishes resizing its DirectComposition swapchain.
                        if !st.reapply_pending.replace(true) {
                            let _ = PostMessageW(hwnd, WM_APP_REAPPLY_BACKDROP, 0, 0);
                        }
                    }
                }
            }
        } else if msg == WM_DWMCOMPOSITIONCHANGED || (msg == WM_ACTIVATE && (wparam & 0xffff) != 0)
        {
            super::reapply_windows_backdrop_for_hwnd(hwnd);
            if !(*state).reapply_pending.replace(true) {
                let _ = PostMessageW(hwnd, WM_APP_REAPPLY_BACKDROP, 0, 0);
            }
        }

        result
    }
}

fn update_win10_region(hwnd: isize, state: &FrameState) {
    let desired = unsafe {
        if IsIconic(hwnd) != 0 {
            return;
        }
        if state.fullscreen.get()
            || IsZoomed(hwnd) != 0
            || GetWindowLongW(hwnd, GWL_STYLE) & WS_THICKFRAME == 0
        {
            None
        } else {
            let mut outer = Rect::default();
            let mut client = Rect::default();
            let mut origin = Point::default();
            if GetWindowRect(hwnd, &mut outer) == 0
                || GetClientRect(hwnd, &mut client) == 0
                || ClientToScreen(hwnd, &mut origin) == 0
                || client.right <= 0
                || client.bottom <= 0
            {
                return;
            }
            let left = origin.x - outer.left;
            let top = origin.y - outer.top;
            Some(Region {
                rect: Rect {
                    left,
                    top,
                    right: left + client.right,
                    bottom: top + client.bottom,
                },
                dpi: match GetDpiForWindow(hwnd) {
                    0 => 96,
                    dpi => dpi,
                },
            })
        }
    };
    let previous = state.applied.get();
    if previous == desired {
        return;
    }
    unsafe {
        let handle = if let Some(Region { rect, dpi }) = desired {
            let diameter =
                ((2.0 * super::WIN10_CORNER_RADIUS) * (dpi as f32 / 96.0)).round() as i32;
            let handle = CreateRoundRectRgn(
                rect.left,
                rect.top,
                // GDI drops the last row and column when building the region.
                rect.right + 1,
                rect.bottom + 1,
                diameter,
                diameter,
            );
            if handle == 0 {
                return;
            }
            handle
        } else {
            0
        };
        // SetWindowRgn sends WM_WINDOWPOSCHANGED synchronously. Cache first to avoid recursion.
        state.applied.set(desired);
        if SetWindowRgn(hwnd, handle, 1) == 0 {
            state.applied.set(previous);
            if handle != 0 {
                DeleteObject(handle);
            }
        }
    }
}

fn resize_hit(hwnd: isize, lparam: isize, dpi: u32, native: isize) -> isize {
    if (10..=17).contains(&native) {
        return native;
    }
    let mut cursor = Point {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let mut client = Rect::default();
    if unsafe { ScreenToClient(hwnd, &mut cursor) == 0 || GetClientRect(hwnd, &mut client) == 0 } {
        return native;
    }
    let over_sys_btn = matches!(native, HTMINBUTTON | HTMAXBUTTON | HTCLOSE);
    let band_dip = if over_sys_btn {
        BUTTON_EDGE_BAND_DIP
    } else {
        RESIZE_BAND_DIP
    };
    let band = (band_dip * dpi).div_ceil(96) as i32;
    let left = cursor.x < band;
    let right = cursor.x >= client.right - band;
    let top = cursor.y < band;
    let bottom = cursor.y >= client.bottom - band;
    match (left, right, top, bottom) {
        (true, _, true, _) => 13, // HTTOPLEFT
        (_, true, true, _) => 14, // HTTOPRIGHT
        (true, _, _, true) => 16, // HTBOTTOMLEFT
        (_, true, _, true) => 17, // HTBOTTOMRIGHT
        (true, _, _, _) => 10,    // HTLEFT
        (_, true, _, _) => 11,    // HTRIGHT
        (_, _, true, _) => 12,    // HTTOP
        (_, _, _, true) => 15,    // HTBOTTOM
        _ => native,
    }
}
