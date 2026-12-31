//! GPUI exposes resizing and interactive drags, but no cross-platform move-to.
//! Touch only this companion's live native handle, on the UI thread.
use gpui::{Bounds, DisplayId, Pixels, Window, WindowBackgroundAppearance};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use gpui::{point, px};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn setup(window: &mut Window) {
    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
    os::setup(window);
}
/// Configures a transparent always-on-top HUD window excluded from screen capture & focus theft.
pub(in crate::app) fn setup_hud(window: &mut Window) {
    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
    os::setup(window);
    os::setup_hud_extra(window);
}
// Verify stacking on an existing pet clock, never make the pet key or
// reorder it every frame. X11 delegates stacking to its EWMH window manager.
pub(in crate::app) fn maintain(window: &Window) {
    os::maintain(window);
}
pub(super) fn place(window: &mut Window, rect: Bounds<Pixels>, cx: &gpui::App) {
    if !os::place(window, rect, cx, false) && rect.size != window.bounds().size {
        window.resize(rect.size);
    }
}
// Absolute desktop space is Quartz points, Win32 device pixels, or X11 root
// logical pixels. Never convert a destination using the panel's previous DPI.
pub(super) fn mapping(id: DisplayId) -> Option<(gpui::Point<Pixels>, f32)> {
    os::mapping(id)
}
pub(super) fn global_bounds(w: &Window) -> Bounds<Pixels> {
    os::global_bounds(w)
}
pub(super) fn place_global(w: &mut Window, rect: Bounds<Pixels>, cx: &gpui::App) {
    os::place(w, rect, cx, true);
}
pub(super) fn drag_pointer(window: &Window) -> Option<(bool, f32, f32)> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let (x, y) = os::global_cursor(window)?;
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
        fn CGDisplayBounds(id: u32) -> Rect;
        fn CGMainDisplayID() -> u32;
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
    pub fn setup_hud_extra(w: &Window) {
        let Some(p) = panel(w) else { return };
        unsafe {
            // NSWindowSharingNone = 0 -> exclude Dive In HUD from screenshots/ScreenCaptureKit.
            send!(p, c"setSharingType:", (), 0usize => usize);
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
    pub fn mapping(id: DisplayId) -> Option<(gpui::Point<Pixels>, f32)> {
        let frame = unsafe { CGDisplayBounds(u64::from(id) as u32) };
        (frame.width > 0. && frame.height > 0.).then(|| {
            // Both APIs already use points, even on a mixed Retina desktop.
            (point(px(frame.origin.x as f32), px(frame.origin.y as f32)), 1.)
        })
    }
    fn flip(y: f64) -> f64 {
        // AppKit's origin is the bottom left of the menu-bar display.
        unsafe { CGDisplayBounds(CGMainDisplayID()).height - y }
    }
    pub fn global_cursor(_: &Window) -> Option<(f32, f32)> {
        let pos = unsafe { send!(objc_getClass(c"NSEvent".as_ptr()), c"mouseLocation", Point) };
        Some((pos.x as f32, flip(pos.y) as f32))
    }
    pub fn global_bounds(w: &Window) -> Bounds<Pixels> {
        let mut r = w.bounds();
        if let Some(p) = panel(w) {
            let top = Point { x: 0., y: r.size.height.as_f32() as f64 };
            let at = unsafe { send!(p, c"convertPointToScreen:", Point, top=>Point) };
            r.origin = point(px(at.x as f32), px(flip(at.y) as f32));
        }
        r
    }
    pub fn place(w: &Window, r: Bounds<Pixels>, _cx: &gpui::App, global: bool) -> bool {
        let Some(p) = panel(w) else { return false };
        let old = w.bounds();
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
        let origin = if global {
            Point {
                x: r.left().as_f32() as f64,
                y: flip(r.bottom().as_f32() as f64),
            }
        } else {
            let delta = Point {
                x: (r.left() - old.left()).as_f32() as f64,
                y: (old.bottom() - r.bottom()).as_f32() as f64,
            };
            unsafe { send!(p,c"convertPointToScreen:",Point,delta=>Point) }
        };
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
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "shcore")]
    unsafe extern "system" {
        fn GetDpiForMonitor(h: isize, kind: i32, x: *mut u32, y: *mut u32) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowRect(h: isize, r: *mut Rect) -> i32;
        fn GetWindowLongW(h: isize, index: i32) -> i32;
        fn SetWindowLongW(h: isize, index: i32, value: i32) -> i32;
        fn SetWindowDisplayAffinity(h: isize, affinity: u32) -> i32;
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
    pub fn setup_hud_extra(w: &Window) {
        let Some(h) = hwnd(w) else { return };
        unsafe {
            // WS_EX_NOACTIVATE (0x0800_0000) prevents stealing focus; WDA_EXCLUDEFROMCAPTURE (0x11) hides from screenshots.
            let ex = GetWindowLongW(h, -20);
            SetWindowLongW(h, -20, ex | 0x0800_0000 | 0x80 | 0x8);
            let _ = SetWindowDisplayAffinity(h, 0x0000_0011);
            SetWindowPos(h, -1, 0, 0, 0, 0, 0x33);
        }
    }
    pub fn mapping(id: DisplayId) -> Option<(gpui::Point<Pixels>, f32)> {
        // GPUI CE uses the HMONITOR as DisplayId and divides both the virtual
        // origin and size by MDT_EFFECTIVE_DPI / 96 for each monitor.
        let (mut x, mut y) = (0, 0);
        let status = unsafe { GetDpiForMonitor(u64::from(id) as isize, 0, &mut x, &mut y) };
        (status == 0 && x > 0).then(|| (gpui::Point::default(), x as f32 / 96.))
    }
    pub fn global_cursor(_: &Window) -> Option<(f32, f32)> {
        let mut p = Point { x: 0, y: 0 };
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x as f32, p.y as f32))
    }
    pub fn global_bounds(w: &Window) -> Bounds<Pixels> {
        let mut r = Rect::default();
        if let Some(h) = hwnd(w)
            && unsafe { GetWindowRect(h, &mut r) } != 0
        {
            return Bounds::new(
                point(px(r.left as f32), px(r.top as f32)),
                gpui::size(px((r.right - r.left) as f32), px((r.bottom - r.top) as f32)),
            );
        }
        w.bounds().map(|v| v * w.scale_factor())
    }
    // SetWindowPos can synchronously send WM_MOVE, WM_SIZE and
    // WM_DPICHANGED. Run it outside GPUI's borrowed App and only after
    // checking that the original WindowId still owns the native handle.
    thread_local! {
        static MOVES: std::cell::RefCell<std::collections::HashMap<gpui::WindowId, [i32; 4]>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    pub fn place(w: &Window, r: Bounds<Pixels>, cx: &gpui::App, global: bool) -> bool {
        use gpui::AppContext as _;
        let Some(h) = hwnd(w) else { return false };
        let scale = if global { 1. } else { w.scale_factor() };
        let dev = |p: Pixels| (p.as_f32() * scale).round() as i32;
        let target = [dev(r.left()), dev(r.top()), dev(r.size.width), dev(r.size.height)];
        if target[2] <= 0 || target[3] <= 0 { return false; }
        let handle = w.window_handle();
        let id = handle.window_id();
        if MOVES.with(|moves| moves.borrow_mut().insert(id, target).is_some()) {
            return true;
        }
        let mut app = cx.to_async();
        cx.foreground_executor().spawn(async move {
            let Some([x, y, width, height]) = MOVES.with(|moves| moves.borrow_mut().remove(&id))
                else { return };
            if app.update_window(handle, |_, w, _| hwnd(w)).ok().flatten() != Some(h) {
                return;
            }
            unsafe {
                let mut old = Rect::default();
                if GetWindowRect(h, &mut old) == 0 { return; }
                let same_size = old.right - old.left == width && old.bottom - old.top == height;
                if same_size && old.left == x && old.top == y { return; }
                SetWindowPos(h, 0, x, y, width, height, 0x14 | u32::from(same_size));
            }
        }).detach();
        true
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

    // X11's single GPUI screen spans the root. Keep its existing logical
    // coordinate system. Wayland still delegates placement to the compositor.
    pub fn mapping(_: DisplayId) -> Option<(gpui::Point<Pixels>, f32)> {
        Some((gpui::Point::default(), 1.))
    }
    pub fn global_bounds(w: &Window) -> Bounds<Pixels> {
        w.bounds()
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
                p.root_x as f32 / w.scale_factor(),
                p.root_y as f32 / w.scale_factor(),
            ))
        })
    }

    pub fn setup(w: &Window) {
        maintain(w);
    }

    pub fn setup_hud_extra(_w: &Window) {}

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
    pub fn place(w: &Window, r: Bounds<Pixels>, _cx: &gpui::App, _global: bool) -> bool {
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
