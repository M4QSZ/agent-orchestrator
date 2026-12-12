use super::BrowserProfile;

// WKWebView ignores WebContext's directory. A fixed UUID selects the same
// local store after an update, assistant rename, new chat or relaunch.
#[cfg(any(target_os = "macos", test))]
fn webkit_identifier(profile: BrowserProfile, major: isize) -> Option<[u8; 16]> {
    if major < 14 {
        return None;
    }
    Some(match profile {
        BrowserProfile::Cockpit => [
            0xab, 0xa4, 0x68, 0xbe, 0x7e, 0xf0, 0x4b, 0xbb, 0x90, 0x92, 0x3a, 0xf0, 0xec, 0x79,
            0xc1, 0x58,
        ],
        BrowserProfile::Assistant => [
            0x65, 0x90, 0xc9, 0xc7, 0x12, 0x59, 0x41, 0x9c, 0x91, 0x12, 0x76, 0x54, 0x4d, 0x8f,
            0x25, 0x03,
        ],
    })
}

pub(crate) fn named_webkit_store(profile: BrowserProfile) -> Option<[u8; 16]> {
    #[cfg(target_os = "macos")]
    {
        let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        webkit_identifier(profile, version.majorVersion)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = profile;
        None
    }
}

/// On older macOS Wry silently falls back to the default store. Keep that
/// store for Cockpit only, never share it with the assistant.
pub(crate) fn temporary_profile(profile: BrowserProfile) -> bool {
    cfg!(target_os = "macos")
        && profile == BrowserProfile::Assistant
        && named_webkit_store(profile).is_none()
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(super) fn configure(
    builder: wry::WebViewBuilder<'_>,
    profile: BrowserProfile,
) -> wry::WebViewBuilder<'_> {
    #[cfg(target_os = "macos")]
    if let Some(id) = named_webkit_store(profile) {
        use wry::WebViewBuilderExtDarwin as _;
        return builder.with_incognito(false).with_data_store_identifier(id);
    }
    builder.with_incognito(temporary_profile(profile))
}

#[cfg(test)]
mod tests {
    use super::*;
    use BrowserProfile::{Assistant, Cockpit};

    #[test]
    fn distinct_stores_on_supported_macos_releases() {
        assert_eq!(webkit_identifier(Cockpit, 13), None);
        assert_eq!(webkit_identifier(Assistant, 13), None);
        let normal = webkit_identifier(Cockpit, 14).unwrap();
        let assistant = webkit_identifier(Assistant, 14).unwrap();
        assert_ne!(normal, assistant);
        assert_eq!(webkit_identifier(Cockpit, 26), Some(normal));
        assert_eq!(webkit_identifier(Assistant, 26), Some(assistant));
    }
}
