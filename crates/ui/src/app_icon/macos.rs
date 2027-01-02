use super::{Icons, Notice};
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSImage};
use objc2_foundation::NSData;

pub(super) fn apply(index: usize, icons: Icons) -> Result<Notice, ()> {
    let main = MainThreadMarker::new().ok_or(())?;
    let app = NSApplication::sharedApplication(main);
    let icon = if index == 0 {
        None
    } else {
        let data = NSData::with_bytes(icons[index]);
        Some(NSImage::initWithData(NSImage::alloc(), &data).ok_or(())?)
    };
    // NSApplication.h declares this property null_resettable. Passing nil
    // restores the bundle icon without writing to the signed application.
    unsafe { app.setApplicationIconImage(icon.as_deref()) };
    Ok(Notice::Ready)
}
