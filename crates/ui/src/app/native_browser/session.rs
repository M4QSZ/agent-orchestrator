//! Only the last safe HTTPS origin is saved by Cockpit. The native engine
//! owns cookies, website storage and the lifetime of each website's session.
use super::{BrowserProfile, DEFAULT_HOME_URL, NativeBrowserHost, is_oauth_popup_url};
use crate::app::ThreadId;
use std::path::PathBuf;
use std::sync::Arc;

fn restorable_origin(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    let host = url.domain()?.trim_end_matches('.');
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !host.contains('.')
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || is_oauth_popup_url(raw)
        || host
            .split('.')
            .any(|label| matches!(label, "auth" | "login" | "sso" | "oauth" | "accounts"))
        || url.path().to_ascii_lowercase().split('/').any(|part| {
            matches!(
                part,
                "auth" | "login" | "signin" | "callback" | "logout" | "oauth2" | "saml"
            )
        })
        || url.query_pairs().any(|(name, _)| {
            matches!(
                name.to_ascii_lowercase().as_str(),
                "code" | "state" | "access_token" | "id_token" | "token"
            )
        })
        || url.fragment().is_some_and(|f| {
            let f = f.to_ascii_lowercase();
            f.contains("token=") || f.contains("code=") || f.contains("state=")
        })
    {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

pub(in crate::app) struct BrowserSession {
    pub profile: BrowserProfile,
    pub host: NativeBrowserHost,
    pub initial_url: String,
    #[cfg(target_os = "linux")]
    pub active_page: Option<String>,
    #[cfg(target_os = "linux")]
    pub current_url: String,
    site_path: PathBuf,
    last_site: Option<String>,
}

impl BrowserSession {
    fn new(profile: BrowserProfile) -> Self {
        Self {
            profile,
            host: NativeBrowserHost::default(),
            initial_url: String::new(),
            #[cfg(target_os = "linux")]
            active_page: None,
            #[cfg(target_os = "linux")]
            current_url: String::new(),
            site_path: profile.directory().join("cockpit-last-site.txt"),
            last_site: None,
        }
    }

    fn restore_once(&mut self) {
        if !self.initial_url.is_empty() {
            return;
        }
        self.last_site = std::fs::read_to_string(&self.site_path).ok().filter(|s| {
            // A modified state file cannot supply a path, search, scheme or secret.
            restorable_origin(s).as_ref() == Some(s)
        });
        self.initial_url = self
            .last_site
            .clone()
            .unwrap_or_else(|| DEFAULT_HOME_URL.into());
    }

    pub fn remember_site(&mut self, live_url: &str) {
        if let Some(site) = restorable_origin(live_url)
            && self.last_site.as_ref() != Some(&site)
            && orchestrator_runtime::workspace_state::atomic_write_bytes(
                &self.site_path,
                site.as_bytes(),
            )
            .is_ok()
        {
            self.last_site = Some(site);
        }
    }
}

pub(in crate::app) struct BrowserSessions {
    pub active: BrowserSession,
    parked: BrowserSession,
    pub thread: Option<ThreadId>,
    pub open: bool,
    pub epoch: u64,
    pub reset_inputs: bool,
    pub show_sign_in_hint: bool,
    // A pending snapshot holds only a weak reference. Dropping this grant
    // invalidates replies even when a WebView is still evaluating the script.
    pub reader: Option<Arc<ThreadId>>,
    /// Set when the user explicitly pauses AI on an auth/payment/captcha page.
    pub manual_paused: bool,
}

impl Default for BrowserSessions {
    fn default() -> Self {
        Self {
            active: BrowserSession::new(BrowserProfile::Cockpit),
            parked: BrowserSession::new(BrowserProfile::Assistant),
            thread: None,
            open: false,
            epoch: 0,
            reset_inputs: false,
            show_sign_in_hint: false,
            reader: None,
            manual_paused: false,
        }
    }
}

impl BrowserSessions {
    pub fn has_visible_tab(&self) -> bool {
        self.active.host.has_visible_tab()
    }

    pub fn focus_parent(&self) {
        self.active.host.focus_parent();
    }

    pub fn hide_all(&mut self) {
        self.active.host.hide_all();
    }

    pub fn activate(&mut self, profile: BrowserProfile, thread: Option<ThreadId>) -> bool {
        if self.open && self.thread == thread && self.active.profile == profile {
            return false;
        }
        self.close();
        if self.active.profile != profile {
            std::mem::swap(&mut self.active, &mut self.parked);
        }
        self.active.restore_once();
        self.show_sign_in_hint = profile == BrowserProfile::Cockpit
            && self.active.last_site.is_none()
            && super::storage::named_webkit_store(profile).is_some();
        self.active.host.retry_initial_tab();
        self.thread = thread;
        self.open = true;
        self.reset_inputs = true;
        true
    }

    pub fn close(&mut self) {
        self.reader = None;
        self.manual_paused = false;
        self.epoch = self.epoch.wrapping_add(1);
        self.open = false;
        self.thread = None;
        self.active.host.hide_all();
    }

    // Native tab creation can re-enter the event loop while WebView2 builds.
    // Always return the tab and its WebContext to their original owner.
    #[cfg(any(target_os = "windows", target_os = "macos", test))]
    pub fn for_profile(&mut self, profile: BrowserProfile) -> &mut BrowserSession {
        if self.active.profile == profile {
            &mut self.active
        } else {
            &mut self.parked
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BrowserProfile::{Assistant, Cockpit};

    #[test]
    fn restores_only_safe_https_origins() {
        assert_eq!(
            restorable_origin("https://Docs.Example.com:8443/file/private?q=secret#x").as_deref(),
            Some("https://docs.example.com:8443")
        );
        for url in [
            "file:///tmp/data",
            "about:blank",
            "http://localhost:3030",
            "https://127.0.0.1",
            "https://[::1]",
            "https://app.localhost",
            "https://user:pass@example.com",
            "https://accounts.google.com/",
            "https://login.example.org/",
            "https://example.com/oauth/authorize",
            "https://example.com/callback",
            "https://example.com/?coDe=abc",
            "https://example.com/#access_token=secret",
        ] {
            assert_eq!(restorable_origin(url), None, "{url}");
        }
    }

    #[test]
    fn isolated_profiles_survive_different_chats_and_a_restart() {
        let dir = std::env::temp_dir().join(format!("cockpit-browser-test-{}", ThreadId::new()));
        let sessions = || {
            let mut sessions = BrowserSessions::default();
            sessions.active.site_path = dir.join("normal");
            sessions.parked.site_path = dir.join("assistant");
            sessions
        };
        let mut state = sessions();
        let chat = ThreadId::new();
        assert!(state.activate(Cockpit, Some(chat)));
        state
            .active
            .remember_site("https://docs.example.org/project?secret=xyz");
        state.reader = Some(Arc::new(chat));
        let pending = Arc::downgrade(state.reader.as_ref().unwrap());
        let epoch = state.epoch;
        assert!(!state.activate(Cockpit, Some(chat)));
        assert!(state.activate(Assistant, Some(ThreadId::new())));
        assert!(pending.upgrade().is_none());
        assert_ne!(state.epoch, epoch);
        assert_eq!(state.active.initial_url, DEFAULT_HOME_URL);
        state
            .active
            .remember_site("https://mail.example.org/inbox#private");
        state
            .active
            .remember_site("https://accounts.google.com/o/oauth2");
        assert_eq!(
            state.for_profile(Cockpit).last_site.as_deref(),
            Some("https://docs.example.org")
        );
        state.close();
        let mut restored = sessions();
        restored.activate(Assistant, Some(ThreadId::new()));
        assert_eq!(restored.active.initial_url, "https://mail.example.org");
        restored.activate(Cockpit, None);
        assert_eq!(restored.active.initial_url, "https://docs.example.org");
        std::fs::write(
            dir.join("normal"),
            "https://docs.example.org/path?secret=xyz",
        )
        .unwrap();
        let mut tampered = sessions();
        tampered.activate(Cockpit, None);
        assert_eq!(tampered.active.initial_url, DEFAULT_HOME_URL);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
