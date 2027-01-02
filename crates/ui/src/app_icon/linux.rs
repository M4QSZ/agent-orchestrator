use super::Notice;
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode};
use x11rb::wrapper::ConnectionExt as _;

pub(super) fn decode(bytes: &[u8]) -> Result<image::RgbaImage, ()> {
    // Keep _NET_WM_ICON below the default X11 request length.
    let bitmap = image::load_from_memory(bytes).map_err(|_| ())?;
    Ok(bitmap.thumbnail(192, 192).into_rgba8())
}

pub(super) fn apply(bytes: &[u8], window: &Window) -> Result<Notice, ()> {
    let handle = HasWindowHandle::window_handle(window).map_err(|_| ())?;
    let xid = match handle.as_raw() {
        RawWindowHandle::Xcb(x) => x.window.get(),
        RawWindowHandle::Xlib(x) => u32::try_from(x.window).map_err(|_| ())?,
        // GPUI provides the Wayland toplevel only during window creation.
        RawWindowHandle::Wayland(_) => return Ok(Notice::Relaunch),
        _ => return Err(()),
    };
    let bitmap = decode(bytes)?;
    let mut argb = vec![bitmap.width(), bitmap.height()];
    argb.extend(bitmap.pixels().map(|p| {
        let [r, g, b, a] = p.0;
        u32::from_be_bytes([a, r, g, b])
    }));
    let (conn, _) = x11rb::connect(None).map_err(|_| ())?;
    let atom = conn
        .intern_atom(false, b"_NET_WM_ICON")
        .map_err(|_| ())?
        .reply()
        .map_err(|_| ())?
        .atom;
    conn.change_property32(PropMode::REPLACE, xid, atom, AtomEnum::CARDINAL, &argb)
        .map_err(|_| ())?
        .check()
        .map_err(|_| ())?;
    Ok(Notice::Ready)
}
