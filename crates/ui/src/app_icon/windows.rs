use super::{Icons, Notice};
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateIconFromResourceEx(
        data: *mut u8,
        length: u32,
        icon: i32,
        version: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> isize;
    fn DestroyIcon(icon: isize) -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, kind: usize, icon: isize) -> isize;
    fn SetClassLongPtrW(hwnd: isize, index: i32, icon: isize) -> isize;
}

// Win32 borrows these handles for both the window and its class. Cache
// at most two per finish for the process lifetime, even after DPI changes.
static HANDLES: [OnceLock<Option<[isize; 2]>>; 7] = [const { OnceLock::new() }; 7];
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn load(bytes: &[u8]) -> Option<[isize; 2]> {
    let mut data = bytes.to_vec();
    let mut make = |size| unsafe {
        CreateIconFromResourceEx(
            data.as_mut_ptr(),
            data.len() as u32,
            1,
            0x0003_0000,
            size,
            size,
            0,
        )
    };
    let small = make(32);
    if small == 0 {
        return None;
    }
    let large = make(64);
    if large == 0 {
        unsafe { DestroyIcon(small) };
        return None;
    }
    Some([small, large])
}

/// Legacy frame and delayed taskbar refreshes must reapply the user's choice.
pub fn selected(kind: usize) -> Option<isize> {
    let index = ACTIVE.load(Ordering::Acquire);
    let pair = HANDLES[index].get()?.as_ref()?;
    Some(pair[usize::from(kind == 1)])
}

pub(super) fn apply(index: usize, icons: Icons, window: Option<&Window>) -> Result<Notice, ()> {
    let pair = HANDLES[index]
        .get_or_init(|| load(icons[index]))
        .ok_or(())?;
    // Startup prepares the handles before the first HWND exists.
    let Some(window) = window else {
        ACTIVE.store(index, Ordering::Release);
        return Ok(Notice::Ready);
    };
    let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
        .map_err(|_| ())?
        .as_raw()
    else {
        return Err(());
    };
    let hwnd = handle.hwnd.get();
    ACTIVE.store(index, Ordering::Release);
    unsafe {
        SetClassLongPtrW(hwnd, -34, pair[0]);
        SetClassLongPtrW(hwnd, -14, pair[1]);
        SendMessageW(hwnd, 0x0080, 0, pair[0]);
        SendMessageW(hwnd, 0x0080, 1, pair[1]);
    }
    Ok(Notice::Ready)
}
