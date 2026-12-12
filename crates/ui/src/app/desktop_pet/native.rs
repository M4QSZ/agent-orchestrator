//! GPUI exposes resizing and interactive drags, but no cross-platform move-to.
//! Touch only this companion's live native handle, on the UI thread.
use gpui::{Bounds, Pixels, Window, WindowBackgroundAppearance};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn setup(window: &mut Window) {
    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
    os::setup(window);
}
// Verify stacking on an existing pet clock, never make the pet key or
// reorder it every frame. X11 delegates stacking to its EWMH window manager.
pub(super) fn maintain(window: &Window) {
    os::maintain(window);
}
pub(super) fn place(window: &mut Window, rect: Bounds<Pixels>, cx: &gpui::App) {
    if !os::place(window, rect, cx) && rect.size != window.bounds().size {
        window.resize(rect.size);
    }
}
pub(super) fn drag_pointer(window: &Window) -> Option<(bool, f32, f32)> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let (x, y) = cursor(window);
        Some((os::left_down(), x, y))
    }
    #[cfg(target_os = "linux")]
    os::drag_pointer(window)
}
pub(super) fn cursor(window: &Window) -> (f32, f32) {
    os::cursor(window).unwrap_or_else(|| {
        let p = window.mouse_position();
        (p.x.as_f32(), p.y.as_f32())
    })
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use std::ffi::{c_char, c_void};
    type Id = *mut c_void;
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Point {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    struct Rect {
        origin: Point,
        width: f64,
        height: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowLevelForKey(key: i32) -> i32;
    }
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_msgSend();
        fn sel_registerName(s: *const c_char) -> Id;
        fn objc_getClass(s: *const c_char) -> Id;
    }
    // All sends use the selector's native ABI. Only small CGPoint structs are returned.
    macro_rules! send {
        ($obj:expr,$sel:expr,$ret:ty $(,$arg:expr => $ty:ty)*) => {{
            let msg:unsafe extern "C" fn(Id,Id,$($ty),*)->$ret=std::mem::transmute(objc_msgSend as *const ());
            msg($obj,sel_registerName($sel.as_ptr()),$($arg),*)
        }};
    }
    fn panel(w: &Window) -> Option<Id> {
        let RawWindowHandle::AppKit(h) = HasWindowHandle::window_handle(w).ok()?.as_raw() else {
            return None;
        };
        let p = unsafe { send!(h.ns_view.as_ptr(), c"window", Id) };
        (!p.is_null()).then_some(p)
    }
    pub fn setup(w: &Window) {
        let Some(p) = panel(w) else { return };
        unsafe {
            send!(p,c"setStyleMask:",(),0=>usize);
            send!(p,c"setHasShadow:",(),0=>i8);
            send!(p,c"setHidesOnDeactivate:",(),0=>i8);
            send!(p,c"setExcludedFromWindowsMenu:",(),1=>i8);
            send!(p,c"setCanHide:",(),0=>i8);
            maintain(w);
            // All Spaces, skip window cycling, allow alongside full-screen apps.
            send!(p,c"setCollectionBehavior:",(),1|64|256=>usize);
            let clear = send!(objc_getClass(c"NSColor".as_ptr()), c"clearColor", Id);
            send!(p,c"setBackgroundColor:",(),clear=>Id);
        }
    }
    pub fn maintain(w: &Window) {
        let Some(p) = panel(w) else { return };
        unsafe {
            // Floating level is above normal windows and below system menus.
            let target = CGWindowLevelForKey(5) as isize;
            if send!(p, c"level", isize) < target {
                send!(p, c"setLevel:", (), target=>isize);
            }
        }
    }
    pub fn place(w: &Window, r: Bounds<Pixels>, _cx: &gpui::App) -> bool {
        let Some(p) = panel(w) else { return false };
        let old = w.bounds();
        let delta = Point {
            x: (r.origin.x - old.origin.x).as_f32() as f64,
            y: (old.origin.y + old.size.height - r.origin.y - r.size.height).as_f32() as f64,
        };
        // AppKit synchronously emits move/resize events. As with GPUI's own
        // resize implementation, dispatch after the current app borrow ends.
        struct Panel(Id);
        impl Drop for Panel {
            fn drop(&mut self) {
                unsafe {
                    send!(self.0, c"release", ());
                }
            }
        }
        // Resolve against the frame observed now. Another queued move may
        // already have run by the time AppKit receives this absolute target.
        let origin = unsafe { send!(p,c"convertPointToScreen:",Point,delta=>Point) };
        let hold = Panel(unsafe { send!(p, c"retain", Id) });
        _cx.foreground_executor()
            .spawn(async move {
                let panel = &hold;
                let p = panel.0;
                unsafe {
                    if send!(p, c"isVisible", i8) == 0 {
                        return;
                    }
                    if old.size == r.size {
                        send!(p,c"setFrameOrigin:",(),origin=>Point);
                    } else {
                        let frame = Rect {
                            origin,
                            width: r.size.width.as_f32() as f64,
                            height: r.size.height.as_f32() as f64,
                        };
                        send!(p,c"setFrame:display:",(),frame=>Rect,1=>i8);
                    }
                }
            })
            .detach();
        true
    }
    pub fn left_down() -> bool {
        unsafe {
            send!(
                objc_getClass(c"NSEvent".as_ptr()),
                c"pressedMouseButtons",
                usize
            ) & 1
                != 0
        }
    }
    pub fn cursor(w: &Window) -> Option<(f32, f32)> {
        let p = panel(w)?;
        let pos = unsafe { send!(p, c"mouseLocationOutsideOfEventStream", Point) };
        Some((pos.x as f32, w.bounds().size.height.as_f32() - pos.y as f32))
    }
}

#[cfg(target_os = "windows")]
mod os {
    use super::*;
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongW(h: isize, index: i32) -> i32;
        fn SetWindowLongW(h: isize, index: i32, value: i32) -> i32;
        fn SetWindowPos(
            h: isize,
            after: isize,
            x: i32,
            y: i32,
            w: i32,
            height: i32,
            flags: u32,
        ) -> i32;
        fn GetAsyncKeyState(key: i32) -> i16;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn ScreenToClient(h: isize, p: *mut Point) -> i32;
    }
    fn hwnd(w: &Window) -> Option<isize> {
        let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(w).ok()?.as_raw() else {
            return None;
        };
        Some(h.hwnd.get())
    }
    pub fn maintain(w: &Window) {
        let Some(h) = hwnd(w) else { return };
        unsafe {
            // WS_EX_TOPMOST may be cleared after a display or owner change.
            if GetWindowLongW(h, -20) & 0x8 == 0 {
                SetWindowPos(h, -1, 0, 0, 0, 0, 0x13);
            }
        }
    }
    pub fn setup(w: &Window) {
        let Some(h) = hwnd(w) else { return };
        unsafe {
            // Remove non-client chrome and the second taskbar entry, preserving DComp.
            let style = GetWindowLongW(h, -16);
            SetWindowLongW(h, -16, (style & !0x00cf0000) | i32::MIN);
            SetWindowLongW(h, -20, (GetWindowLongW(h, -20) & !0x40000) | 0x80);
            SetWindowPos(h, -1, 0, 0, 0, 0, 0x33);
        }
    }
    pub fn place(w: &Window, r: Bounds<Pixels>, _cx: &gpui::App) -> bool {
        let Some(h) = hwnd(w) else { return false };
        let dev = |p: Pixels| (p.as_f32() * w.scale_factor()).round() as i32;
        unsafe {
            SetWindowPos(
                h,
                0,
                dev(r.origin.x),
                dev(r.origin.y),
                dev(r.size.width),
                dev(r.size.height),
                0x14,
            ) != 0
        }
    }
    pub fn left_down() -> bool {
        unsafe { GetAsyncKeyState(1) < 0 }
    }
    pub fn cursor(w: &Window) -> Option<(f32, f32)> {
        let mut p = Point { x: 0, y: 0 };
        let h = hwnd(w)?;
        if unsafe { GetCursorPos(&mut p) == 0 || ScreenToClient(h, &mut p) == 0 } {
            return None;
        }
        Some((p.x as f32 / w.scale_factor(), p.y as f32 / w.scale_factor()))
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    use std::ffi::c_void;
    #[repr(C)]
    struct Cookie {
        sequence: u32,
    }
    #[link(name = "xcb")]
    unsafe extern "C" {
        fn xcb_configure_window(c: *mut c_void, id: u32, mask: u16, values: *const u32) -> Cookie;
        fn xcb_flush(c: *mut c_void) -> i32;
    }
    thread_local! {
        static X11: std::cell::RefCell<Option<(x11rb::rust_connection::RustConnection, usize)>> =
            const { std::cell::RefCell::new(None) };
    }

    fn with_x11<T>(f: impl FnOnce(&x11rb::rust_connection::RustConnection, usize) -> Option<T>) -> Option<T> {
        X11.with(|slot| {
            let mut slot = slot.try_borrow_mut().ok()?;
            if slot.is_none() {
                *slot = x11rb::connect(None).ok();
            }
            let (conn, screen) = slot.as_ref()?;
            let value = f(conn, *screen);
            if value.is_none() {
                *slot = None;
            }
            value
        })
    }

    pub fn drag_pointer(w: &Window) -> Option<(bool, f32, f32)> {
        use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};
        let RawWindowHandle::Xcb(h) = HasWindowHandle::window_handle(w).ok()?.as_raw() else {
            return None;
        };
        with_x11(|conn, _| {
            let p = conn.query_pointer(h.window.get()).ok()?.reply().ok()?;
            Some((
                p.mask.contains(KeyButMask::BUTTON1),
                p.win_x as f32 / w.scale_factor(),
                p.win_y as f32 / w.scale_factor(),
            ))
        })
    }

    pub fn setup(w: &Window) {
        maintain(w);
    }

    pub fn maintain(w: &Window) {
        use x11rb::{connection::Connection, protocol::xproto::*};
        let Some(RawWindowHandle::Xcb(h)) = HasWindowHandle::window_handle(w).ok().map(|v| v.as_raw()) else {
            return;
        };
        let _ = with_x11(|connection, screen| {
            let root = connection.setup().roots[screen].root;
            let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
            let state = atom(b"_NET_WM_STATE")?;
            let above = atom(b"_NET_WM_STATE_ABOVE")?;
            let current = connection.get_property(false, h.window.get(), state, AtomEnum::ATOM, 0, 64)
                .ok()?.reply().ok()?;
            if !current.value32().is_some_and(|mut ids| ids.any(|id| id == above)) {
                // EWMH ADD only when the mapped client has lost ABOVE.
                let event = ClientMessageEvent::new(32, h.window.get(), state, [1, above, 0, 1, 0]);
                let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
                connection.send_event(false, root, mask, event).ok()?;
                connection.flush().ok()?;
            }
            Some(())
        });
    }
    pub fn cursor(_: &Window) -> Option<(f32, f32)> {
        None
    }
    pub fn place(w: &Window, r: Bounds<Pixels>, _cx: &gpui::App) -> bool {
        // Wayland compositors own placement. Keep native move/resize there.
        let Ok(handle) = HasWindowHandle::window_handle(w) else {
            return false;
        };
        let Ok(display) = w.display_handle() else {
            return false;
        };
        let (RawWindowHandle::Xcb(h), RawDisplayHandle::Xcb(d)) =
            (handle.as_raw(), display.as_raw())
        else {
            return false;
        };
        let Some(conn) = d.connection else {
            return false;
        };
        let coords = [r.origin.x, r.origin.y, r.size.width, r.size.height]
            .map(|v| (v.as_f32() * w.scale_factor()).round() as i32 as u32);
        unsafe {
            xcb_configure_window(conn.as_ptr(), h.window.get(), 15, coords.as_ptr());
            xcb_flush(conn.as_ptr()) > 0
        }
    }
}
