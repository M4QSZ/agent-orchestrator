//! Clips the legacy Acrylic frame to the client area while keeping native resize hit tests.

use std::cell::Cell;

const WM_NCDESTROY: u32 = 0x0082;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCLBUTTONDOWN: u32 = 0x00a1;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_DPICHANGED: u32 = 0x02e0;
const GWL_STYLE: i32 = -16;
const WS_THICKFRAME: i32 = 0x0004_0000;
const RESIZE_BAND_DIP: u32 = 6;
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct Region {
    rect: Rect,
    dpi: u32,
}

struct FrameState {
    applied: Cell<Option<Region>>,
    fullscreen: Cell<bool>,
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
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(left: i32, top: i32, right: i32, bottom: i32, w: i32, h: i32) -> isize;
    fn DeleteObject(object: isize) -> i32;
}

pub(super) fn install_and_sync(hwnd: isize, is_fullscreen: Option<bool>) -> bool {
    // The subclass and its state are owned by the GPUI window's UI thread.
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, &mut data) == 0 {
            let state = Box::into_raw(Box::new(FrameState {
                applied: Cell::new(None),
                fullscreen: Cell::new(is_fullscreen.unwrap_or(false)),
            }));
            data = state as usize;
            if SetWindowSubclass(hwnd, frame_proc, SUBCLASS_ID, data) == 0 {
                drop(Box::from_raw(state));
                tracing::warn!("Could not install Windows window frame");
                return false;
            }
        }
        let state = &*(data as *const FrameState);
        if let Some(fs) = is_fullscreen {
            state.fullscreen.set(fs);
        }
        update_region(hwnd, state);
        state.applied.get().is_some()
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
        let region = (*state).applied.get();
        if msg == WM_NCLBUTTONDOWN && region.is_some() && (10..=17).contains(&wparam) {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        if msg == WM_WINDOWPOSCHANGED || msg == WM_DPICHANGED {
            let mut current_data = 0;
            if GetWindowSubclass(hwnd, frame_proc, id, &mut current_data) != 0
                && current_data == data
            {
                update_region(hwnd, &*state);
            }
        } else if msg == WM_NCHITTEST
            && let Some(region) = region
        {
            return resize_hit(hwnd, lparam, region.dpi, result);
        }
        result
    }
}

fn update_region(hwnd: isize, state: &FrameState) {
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
                ((2.0 * crate::theme::radius::WINDOW) * (dpi as f32 / 96.0)).round() as i32;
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
    let mut cursor = Point {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let mut client = Rect::default();
    if unsafe { ScreenToClient(hwnd, &mut cursor) == 0 || GetClientRect(hwnd, &mut client) == 0 } {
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
