//! Eliminates the invisible 7–8px Win32 `WS_THICKFRAME` non-client border halo on both
//! Windows 10 and Windows 11 while preserving native resize hit-tests, Aero Snap,
//! and continuous Acrylic blur across maximize, minimize, restore, and focus transitions.

use std::cell::Cell;

const WM_PAINT: u32 = 0x000f;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_GETMINMAXINFO: u32 = 0x0024;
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
const HTCLIENT: isize = 1;
const SUBCLASS_ID: usize = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

#[repr(C)]
struct MinMaxInfo {
    pt_reserved: Point,
    pt_max_size: Point,
    pt_max_position: Point,
    pt_min_track_size: Point,
    pt_max_track_size: Point,
}

fn maximized_work_rect(rc_work: Rect, rc_monitor: Rect, _gpu_blur_on: bool) -> Rect {
    let mut rect = rc_work;
    // Windows ignores `ptMaxSize` once it covers the whole monitor and re-inflates the
    // maximized WindowRect by the WS_THICKFRAME overhang (-8,-8,1928,1088). The
    // DirectComposition swapchain is anchored to that WindowRect, so the UI shifted
    // up-left with an 8px gap at the right and bottom (seen with an auto-hidden
    // taskbar). A 1px bottom inset keeps the requested rect exact, lets the hidden
    // taskbar reveal and avoids fullscreen MPO promotion. Applies with and without blur.
    if rect == rc_monitor && rect.bottom > rect.top + 1 {
        rect.bottom -= 1;
    }
    rect
}

struct FrameState {
    fullscreen: Cell<bool>,
    last_zoomed: Cell<bool>,
    was_minimized: Cell<bool>,
    reapply_pending: Cell<bool>,
    first_paint: Cell<bool>,
    legacy_clip: Cell<Option<(i32, i32, i32)>>,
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
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn ScreenToClient(hwnd: isize, point: *mut Point) -> i32;
    fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
    fn SetWindowLongW(hwnd: isize, index: i32, new_long: i32) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    pub(super) fn IsZoomed(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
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

// Only used on Windows 10 when DWM has no native corner preference.
// Cache physical dimensions before SetWindowRgn because it synchronously sends
// window-position messages.
pub(super) fn clip_legacy_window(hwnd: isize, disable_rounding: bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> isize;
        fn DeleteObject(obj: isize) -> i32;
    }
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, &mut data) == 0 || data == 0 {
            return;
        }
        let cache = &(*(data as *const FrameState)).legacy_clip;
        if IsIconic(hwnd) != 0 {
            return;
        }
        if disable_rounding || IsZoomed(hwnd) != 0 {
            if let Some(previous) = cache.take()
                && SetWindowRgn(hwnd, 0, 1) == 0
            {
                cache.set(Some(previous));
            }
            return;
        }
        let mut rect = Rect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return;
        }
        // Window coordinates are physical pixels. GDI takes ellipse diameters in pixels.
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let diameter = ((crate::theme::radius::WINDOW * 2.0 * scale).round() as i32)
            .clamp(1, w.min(h));
        if cache.get() == Some((w, h, diameter)) {
            return;
        }
        let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, diameter, diameter);
        if region != 0 {
            let previous = cache.replace(Some((w, h, diameter)));
            if SetWindowRgn(hwnd, region, 1) == 0 {
                cache.set(previous);
                DeleteObject(region);
            }
        }
    }
}

// A custom title bar may be created on a different UI thread. Use the
// registered main HWND, never an enumerated call or assistant window.
const WM_GETICON: u32 = 0x007f;
const WM_SETICON: u32 = 0x0080;
fn app_icon(hwnd: isize, kind: usize) -> isize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        fn LoadImageW(module: isize, id: usize, kind: u32, w: i32, h: i32, flags: u32) -> isize;
    }
    // ICON_BIG uses SM_CXICON / SM_CYICON. Both small variants use
    // SM_CXSMICON / SM_CYSMICON. LR_SHARED keeps ownership with the module.
    let (x, y) = if kind == 1 { (11, 12) } else { (49, 50) };
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            1, // MAKEINTRESOURCEW(1)
            1,
            GetSystemMetricsForDpi(x, dpi),
            GetSystemMetricsForDpi(y, dpi),
            0x8000,
        )
    }
}

fn set_app_icons(hwnd: isize) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    }
    for kind in [0, 1] {
        let image = app_icon(hwnd, kind);
        if image != 0 {
            unsafe { SendMessageW(hwnd, WM_SETICON, kind, image) };
        }
    }
}

pub(super) fn install_and_sync(hwnd: isize, is_fullscreen: bool) {
    // The subclass and its state are owned by the GPUI window's UI thread.
    unsafe {
        let mut data = 0;
        let mut freshly_installed = false;
        if GetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, &mut data) == 0 {
            let state = Box::into_raw(Box::new(FrameState {
                fullscreen: Cell::new(is_fullscreen),
                last_zoomed: Cell::new(IsZoomed(hwnd) != 0),
                was_minimized: Cell::new(IsIconic(hwnd) != 0),
                reapply_pending: Cell::new(false),
                first_paint: Cell::new(true),
                legacy_clip: Cell::new(None),
            }));
            data = state as usize;
            if SetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, data) == 0 {
                drop(Box::from_raw(state));
                tracing::warn!("Could not install Windows window frame");
                return;
            }
            freshly_installed = true;
        }
        let state = &*(data as *const FrameState);
        state.fullscreen.set(is_fullscreen);
        sync_frame_style(hwnd, is_fullscreen, freshly_installed);
        if freshly_installed {
            set_app_icons(hwnd);
        }
    }
}

// Recalculate the Acrylic inset when toggling GPU blur while already maximized.
pub(super) fn refresh_maximized_client(hwnd: isize) {
    unsafe {
        if IsZoomed(hwnd) != 0 && IsIconic(hwnd) == 0 {
            SetWindowPos(
                hwnd, 0, 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn sync_frame_style(hwnd: isize, fullscreen: bool, freshly_installed: bool) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        // WM_NCCALCSIZE already hides the system caption. Keep the system
        // menu so the shell can display our icons and minimize the window.
        let desired_style = style | WS_CAPTION | WS_SYSMENU;
        let style_changed = !fullscreen && (style & WS_THICKFRAME) != 0 && desired_style != style;
        if style_changed {
            SetWindowLongW(hwnd, GWL_STYLE, desired_style);
        }
        if freshly_installed || style_changed {
            super::sync_frame_corners(hwnd, fullscreen);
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
            super::cockpit_blur_sync(hwnd, 0);
            RemoveWindowSubclass(hwnd, frame_proc, id);
            drop(Box::from_raw(state));
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }

        // GPUI may configure its transparent swapchain after our startup theme pass.
        // Reassert the material once after first paint, also on tray restore.
        if (msg == WM_SHOWWINDOW && wparam != 0)
            || (msg == WM_PAINT && (*state).first_paint.replace(false))
        {
            super::WCA_CLEARED_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
            schedule_reapply_backdrop(hwnd);
        }

        if msg == WM_APP_REAPPLY_BACKDROP {
            (*state).reapply_pending.set(false);
            if IsIconic(hwnd) == 0 {
                super::reapply_windows_backdrop_for_hwnd(hwnd);
            }
            return 0;
        }

        // Pin maximized WindowRect to rcWork so WS_THICKFRAME never overhangs by
        // ~8px on each side (which shifts DirectComposition swapchains up-left and
        // clips/misaligns the right and bottom edges).
        if msg == WM_GETMINMAXINFO && lparam != 0 && !(*state).fullscreen.get() {
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if hmon != 0 {
                let mut mi = MonitorInfo {
                    cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                    rc_monitor: Rect::default(),
                    rc_work: Rect::default(),
                    dw_flags: 0,
                };
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let rect = maximized_work_rect(
                        mi.rc_work,
                        mi.rc_monitor,
                        super::gpu_blur_enabled(),
                    );
                    let mmi = &mut *(lparam as *mut MinMaxInfo);
                    mmi.pt_max_position.x = rect.left - mi.rc_monitor.left;
                    mmi.pt_max_position.y = rect.top - mi.rc_monitor.top;
                    mmi.pt_max_size.x = (rect.right - rect.left).max(1);
                    mmi.pt_max_size.y = (rect.bottom - rect.top).max(1);
                }
            }
            return res;
        }

        // Custom borderless client area calculation:
        // - Maximized: snap cleanly to `rcWork` (with 1px bottom inset when taskbar auto-hides so
        //   DWM never promotes the window into exclusive fullscreen MPO and strips Acrylic blur).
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
                        let rect = maximized_work_rect(
                            mi.rc_work,
                            mi.rc_monitor,
                            super::gpu_blur_enabled(),
                        );
                        let params = &mut *(lparam as *mut NcCalcSizeParams);
                        params.rgrc[0] = rect;
                        return 0;
                    }
                }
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
        if msg == WM_GETICON && result == 0 && wparam <= 2 {
            return app_icon(hwnd, wparam);
        }
        if msg == WM_DPICHANGED {
            set_app_icons(hwnd);
        }

        if msg == WM_NCHITTEST
            && !(*state).fullscreen.get()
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
                    // Record transitions before SetWindowRgn can re-enter WM_WINDOWPOSCHANGED.
                    let zoomed = IsZoomed(hwnd) != 0;
                    let zoomed_changed = st.last_zoomed.replace(zoomed) != zoomed;
                    let restored_from_min = st.was_minimized.replace(false);
                    let fullscreen = st.fullscreen.get();
                    if !zoomed && !fullscreen && (zoomed_changed || restored_from_min) {
                        st.legacy_clip.set(None);
                    }
                    sync_frame_style(hwnd, fullscreen, false);
                    super::sync_frame_corners(hwnd, fullscreen);
                    let size_state_transition =
                        msg == WM_SIZE && (wparam == SIZE_MAXIMIZED || wparam == SIZE_RESTORED);
                    if zoomed_changed || restored_from_min || size_state_transition || msg == WM_DPICHANGED {
                        if zoomed_changed || restored_from_min {
                            super::reapply_windows_backdrop_for_hwnd(hwnd);
                        }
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

fn resize_hit(hwnd: isize, lparam: isize, dpi: u32, native: isize) -> isize {
    let mut cursor = Point {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let mut client = Rect::default();
    if unsafe { ScreenToClient(hwnd, &mut cursor) == 0 || GetClientRect(hwnd, &mut client) == 0 } {
        return native;
    }
    use gpui::WindowControlArea;
    use crate::theme::controls::caption_at;

    // Let Windows dispatch the non-client click exactly once. Keeping HTMAXBUTTON
    // also keeps Snap Layouts. The native close path still runs the save/tray hooks.
    match caption_at(cursor.x, cursor.y, client.right, dpi) {
        Some(WindowControlArea::Min) => return HTMINBUTTON,
        Some(WindowControlArea::Max) => return HTMAXBUTTON,
        Some(WindowControlArea::Close) => return HTCLOSE,
        _ => {}
    }
    // A stale caption result must never fire on an adjacent gap or toolbar button.
    let native = match native {
        HTMINBUTTON | HTMAXBUTTON | HTCLOSE => HTCLIENT,
        _ => native,
    };
    if unsafe { IsZoomed(hwnd) } != 0 || (10..=17).contains(&native) {
        return native;
    }
    let band = (RESIZE_BAND_DIP * dpi).div_ceil(96) as i32;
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

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn full_monitor_work_area_never_requests_monitor_size() {
        // ptMaxSize == monitor makes Windows inflate the rect by the frame overhang.
        for blur in [true, false] {
            assert_eq!(maximized_work_rect(MON, MON, blur), Rect { bottom: 1079, ..MON });
        }
    }

    #[test]
    fn visible_taskbar_work_area_is_used_as_is() {
        let work = Rect { bottom: 1040, ..MON };
        assert_eq!(maximized_work_rect(work, MON, true), work);
        assert_eq!(maximized_work_rect(work, MON, false), work);
    }
}
