// Run on the AppKit main thread in a separate process. Never touches the installed app.
#[cfg(target_os = "macos")]
type Icons = [&'static [u8]; 7];

#[cfg(target_os = "macos")]
#[derive(Debug)]
enum Notice {
    Ready,
}

#[cfg(target_os = "macos")]
#[path = "../src/app_icon/catalog.rs"]
mod catalog;
#[cfg(target_os = "macos")]
#[path = "../src/app_icon/macos.rs"]
mod macos;

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let main = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main);
    let mut unique = std::collections::HashSet::new();
    for i in [1, 2, 3, 4, 5, 6, 0] {
        macos::apply(i, catalog::COCKPIT).unwrap();
        if i != 0 {
            let icon = app.applicationIconImage().unwrap();
            let data = icon.TIFFRepresentation().unwrap();
            let image = data.to_vec();
            assert!(image.len() > 4096);
            assert!(unique.insert(image));
        }
        println!("{} applied", catalog::KEYS[i]);
    }
    assert_eq!(unique.len(), 6);
}

#[cfg(not(target_os = "macos"))]
fn main() {}
