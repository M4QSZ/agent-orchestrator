//! Local web storage belongs to a browser role, never to a chat, name or avatar.
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserProfile {
    Cockpit,
    Assistant,
}

impl BrowserProfile {
    pub fn directory(self) -> PathBuf {
        crate::skills::app_data_dir().join(match self {
            // Keep existing Chromium and WebView2 sign-ins in place.
            Self::Cockpit => "browser-profile",
            Self::Assistant => "browser-assistant-profile",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_keeps_its_own_durable_profile() {
        let base = crate::skills::app_data_dir();
        assert_eq!(
            BrowserProfile::Cockpit.directory(),
            base.join("browser-profile")
        );
        let assistant = BrowserProfile::Assistant.directory();
        assert_eq!(assistant, base.join("browser-assistant-profile"));
        assert_ne!(assistant, base.join("browser-work-profile"));
    }
}
