//! Read only work-surface geometry. Never capture pixels or read titles.
//! Platform calls run on the background executor. No window handles cross
//! threads except opaque numeric IDs, which are never used to move other apps.
use gpui::{App, Bounds, Pixels, Window, point, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) type Surface = (u64, Bounds<Pixels>);
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Screen {
    pub pet: u64,
    display: u64,
    scale: f32,
}
// Per group of companions, only on the background executor. Coalesce
// concurrent enumerations at the same display scale, including empty results.
#[derive(Default)]
pub(super) struct Samples(std::sync::Mutex<Vec<(Screen, std::time::Instant, Vec<Surface>)>>);

impl Samples {
    pub fn read(&self, screen: Screen) -> Vec<Surface> {
        self.read_with(screen, || screen.sample())
    }

    fn read_with(&self, screen: Screen, sample: impl FnOnce() -> Vec<Surface>) -> Vec<Surface> {
        let Ok(mut cache) = self.0.lock() else { return sample() };
        cache.retain(|(_, at, _)| at.elapsed() < std::time::Duration::from_millis(135));
        if let Some((_, _, frames)) = cache.iter().find(|(s, _, _)| {
            s.display == screen.display && s.scale == screen.scale
        }) {
            return frames.clone();
        }
        let frames = sample();
        cache.push((screen, std::time::Instant::now(), frames.clone()));
        frames
    }
}

impl Screen {
    pub fn for_window(w: &Window, cx: &App) -> Option<Self> {
        let display = w.display(cx)?.id().into();
        let (pet, scale) = match HasWindowHandle::window_handle(w).ok()?.as_raw() {
            #[cfg(target_os = "macos")]
            RawWindowHandle::AppKit(h) => (os::number(h.ns_view.as_ptr()), 1.),
            #[cfg(target_os = "windows")]
            RawWindowHandle::Win32(h) => (h.hwnd.get() as u64, w.scale_factor()),
            #[cfg(target_os = "linux")]
            RawWindowHandle::Xcb(h) => (h.window.get() as u64, w.scale_factor()),
            _ => return None,
        };
        Some(Self {
            pet,
            display,
            scale,
        })
    }
    fn rect(self, id: u64, x: f32, y: f32, width: f32, height: f32) -> Option<Surface> {
        let unit = |v: f32| px(v / self.scale);
        (id != self.pet
            && width >= 150. * self.scale
            && height >= 88. * self.scale
            && [x, y, width, height].iter().all(|n| n.is_finite()))
        .then(|| {
            (
                id,
                Bounds::new(point(unit(x), unit(y)), size(unit(width), unit(height))),
            )
        })
    }
    pub fn sample(self) -> Vec<Surface> {
        os::sample(self)
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use std::ffi::{c_char, c_void};
    type Id = *mut c_void;
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(options: u32, relative: u32) -> Id;
        fn CGRectMakeWithDictionaryRepresentation(info: Id, out: *mut Rect) -> bool;
        static kCGWindowBounds: Id;
        static kCGWindowNumber: Id;
        static kCGWindowLayer: Id;
        static kCGWindowAlpha: Id;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(obj: Id);
        fn CFArrayGetCount(array: Id) -> isize;
        fn CFArrayGetValueAtIndex(array: Id, index: isize) -> Id;
        fn CFDictionaryGetValue(dict: Id, key: Id) -> Id;
        fn CFNumberGetValue(n: Id, ty: isize, out: *mut f64) -> bool;
    }
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_msgSend();
        fn sel_registerName(s: *const c_char) -> Id;
    }
    pub fn number(view: Id) -> u64 {
        // NSView.window and NSWindow.windowNumber are called on the UI thread only.
        unsafe {
            let window: unsafe extern "C" fn(Id, Id) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            let number: unsafe extern "C" fn(Id, Id) -> isize =
                std::mem::transmute(objc_msgSend as *const ());
            number(
                window(view, sel_registerName(c"window".as_ptr())),
                sel_registerName(c"windowNumber".as_ptr()),
            ) as u64
        }
    }
    pub(super) fn sample(s: Screen) -> Vec<Surface> {
        let mut frames = Vec::new();
        // On-screen, excluding desktop elements. Quartz uses global top-left
        // coordinates while GPUI's Mac window bounds are display-relative.
        let Some((origin, _)) = super::super::super::native::mapping(s.display.into()) else {
            return frames;
        };
        unsafe {
            let list = CGWindowListCopyWindowInfo(1 | 16, 0);
            if list.is_null() {
                return frames;
            }
            for index in 0..CFArrayGetCount(list) {
                let dict = CFArrayGetValueAtIndex(list, index);
                let value = |key: Id| {
                    let n = CFDictionaryGetValue(dict, key);
                    let mut v = 0.;
                    if n.is_null() || !CFNumberGetValue(n, 6, &mut v) {
                        return None;
                    }
                    Some(v)
                };
                if value(kCGWindowLayer) != Some(0.) || value(kCGWindowAlpha) == Some(0.) {
                    continue;
                }
                let Some(id) = value(kCGWindowNumber) else {
                    continue;
                };
                let mut r = Rect::default();
                let raw = CFDictionaryGetValue(dict, kCGWindowBounds);
                if !raw.is_null()
                    && CGRectMakeWithDictionaryRepresentation(raw, &mut r)
                    && let Some(frame) = s.rect(
                        id as u64,
                        r.x as f32 - origin.x.as_f32(),
                        r.y as f32 - origin.y.as_f32(),
                        r.width as f32,
                        r.height as f32,
                    )
                {
                    frames.push(frame);
                }
            }
            CFRelease(list);
        }
        frames
    }
}

#[cfg(target_os = "windows")]
mod os {
    use super::*;
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            callback: unsafe extern "system" fn(isize, isize) -> i32,
            data: isize,
        ) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *mut std::ffi::c_void,
            len: u32,
        ) -> i32;
    }
    struct List {
        screen: Screen,
        frames: Vec<Surface>,
    }
    unsafe extern "system" fn collect(h: isize, data: isize) -> i32 {
        // Skip minimized, cloaked, and utility windows. Prefer visible frame
        // bounds so the pet doesn't hover over the invisible resize border.
        unsafe {
            let list = &mut *(data as *mut List);
            let mut cloaked = 0u32;
            if IsWindowVisible(h) == 0
                || IsIconic(h) != 0
                || GetWindowLongW(h, -20) & 0x80 != 0
                || (DwmGetWindowAttribute(h, 14, (&raw mut cloaked).cast(), 4) == 0 && cloaked != 0)
            {
                return 1;
            }
            let mut r = Rect::default();
            if (DwmGetWindowAttribute(h, 9, (&raw mut r).cast(), 16) == 0
                || GetWindowRect(h, &mut r) != 0)
                && let Some(frame) = list.screen.rect(
                    h as u64,
                    r.l as f32,
                    r.t as f32,
                    r.r as f32 - r.l as f32,
                    r.b as f32 - r.t as f32,
                )
            {
                list.frames.push(frame);
            }
        }
        1
    }
    pub(super) fn sample(screen: Screen) -> Vec<Surface> {
        let mut list = List {
            screen,
            frames: vec![],
        };
        unsafe {
            EnumWindows(collect, (&raw mut list) as isize);
        }
        list.frames
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt, MapState},
        rust_connection::RustConnection,
    };

    struct CachedX11 {
        conn: RustConnection,
        root: u32,
        stacking: u32,
        extents: Option<u32>,
    }

    impl CachedX11 {
        fn connect() -> Option<Self> {
            let (conn, index) = x11rb::connect(None).ok()?;
            let root = conn.setup().roots.get(index)?.root;
            let atom = |name: &[u8]| {
                conn.intern_atom(true, name)
                    .ok()?
                    .reply()
                    .ok()
                    .map(|r| r.atom)
            };
            let stacking = atom(b"_NET_CLIENT_LIST_STACKING").filter(|id| *id != 0)?;
            let extents = atom(b"_NET_FRAME_EXTENTS").filter(|id| *id != 0);
            Some(Self {
                conn,
                root,
                stacking,
                extents,
            })
        }
    }

    static X11_CACHE: OnceLock<Mutex<Option<CachedX11>>> = OnceLock::new();

    pub(super) fn sample(s: Screen) -> Vec<Surface> {
        // This path is only entered for an XCB window, never native Wayland.
        let mut guard = X11_CACHE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = CachedX11::connect();
        }
        let reply_res = {
            let Some(cached) = guard.as_ref() else {
                return vec![];
            };
            cached
                .conn
                .get_property(false, cached.root, cached.stacking, AtomEnum::WINDOW, 0, 512)
                .ok()
                .and_then(|c| c.reply().ok())
        };
        let Some(reply) = reply_res else {
            // Reconnect on the next sample if the X11 server restarted or dropped the socket.
            *guard = None;
            return vec![];
        };
        let Some(cached) = guard.as_ref() else {
            return vec![];
        };
        let conn = &cached.conn;
        let root = cached.root;
        let extents = cached.extents;
        let ids = reply.value32().into_iter().flatten().collect::<Vec<_>>();
        // Pipeline requests so a busy desktop doesn't cost a round trip per property.
        let requests = ids
            .into_iter()
            .rev()
            .filter(|id| *id as u64 != s.pet)
            .take(48)
            .filter_map(|id| {
                Some((
                    id,
                    conn.get_window_attributes(id).ok()?,
                    conn.get_geometry(id).ok()?,
                    conn.translate_coordinates(id, root, 0, 0).ok()?,
                    extents.and_then(|atom| {
                        conn.get_property(false, id, atom, AtomEnum::CARDINAL, 0, 4)
                            .ok()
                    }),
                ))
            })
            .collect::<Vec<_>>();
        requests
            .into_iter()
            .filter_map(|(id, attrs, geo, origin, frame)| {
                let attrs = attrs.reply().ok()?;
                if attrs.map_state != MapState::VIEWABLE || attrs.override_redirect {
                    return None;
                }
                let g = geo.reply().ok()?;
                let p = origin.reply().ok()?;
                let mut pad = [0.; 4];
                if let Some(frame) = frame.and_then(|c| c.reply().ok())
                    && let Some(values) = frame.value32()
                {
                    for (v, n) in pad.iter_mut().zip(values) {
                        *v = n as f32;
                    }
                }
                let [l, r, t, b] = pad;
                s.rect(
                    id as u64,
                    p.dst_x as f32 - l,
                    p.dst_y as f32 - t,
                    g.width as f32 + l + r,
                    g.height as f32 + t + b,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Screen;
    use gpui::px;

    #[test]
    fn companions_share_one_scan_only_at_the_same_display_and_scale() {
        let cache = super::Samples::default();
        let mut screen = Screen { pet: 1, display: 5, scale: 1. };
        let frame = screen.rect(8, 30., 50., 640., 480.).unwrap();
        cache.read_with(screen, || vec![frame]);
        screen.pet = 2;
        assert_eq!(cache.read_with(screen, || panic!("redundant scan")), vec![frame]);
        screen.scale = 2.;
        assert!(cache.read_with(screen, Vec::new).is_empty());
        screen.display = 6;
        assert_eq!(cache.read_with(screen, || vec![frame]), vec![frame]);
    }

    #[test]
    fn skips_self_and_tiny_surfaces_and_preserves_negative_coordinates() {
        let s = Screen {
            pet: 17,
            display: 0,
            scale: 2.,
        };
        assert!(s.rect(17, 0., 0., 800., 600.).is_none());
        assert!(s.rect(23, 0., 0., 400., 40.).is_none());
        let (_, r) = s.rect(23, -1280., 40., 800., 600.).unwrap();
        assert_eq!(
            (r.left(), r.top(), r.size.width),
            (px(-640.), px(20.), px(400.))
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn quartz_excludes_the_current_panel() {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGMainDisplayID() -> u32;
        }
        let mut s = Screen {
            pet: 0,
            display: unsafe { CGMainDisplayID() } as u64,
            scale: 1.,
        };
        let visible = s.sample();
        eprintln!("Visible work surfaces: {}", visible.len());
        if let Some(&(id, rect)) = visible.first() {
            assert!(rect.size.width >= px(150.) && rect.size.height >= px(88.));
            s.pet = id;
            assert!(!s.sample().iter().any(|(other, _)| *other == id));
        }
    }
}
