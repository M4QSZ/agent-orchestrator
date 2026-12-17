//! Navegador interno nativo embebido dentro del panel derecho de Cockpit.
//!
//! - **Windows:** WebView2 (Edge Chromium del sistema, `0 MB` extra en el binario, 60 fps reales).
//! - **macOS:** WKWebView nativo del sistema (`0 MB` extra).
//! - **Linux:** módulo aislado `orchestrator_runtime::linux_headless_browser` (`--headless=new` + CDP
//!   en segundo plano sin ventana externa y sin exigir `webkit2gtk`; `0` bytes en Windows/macOS).
//!
//! Los perfiles normal y del asistente conservan pestañas y almacenes web independientes.

mod session;
mod storage;
pub(super) use storage::temporary_profile;
pub(super) use orchestrator_runtime::browser_profile::BrowserProfile;
pub(super) use session::BrowserSessions;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::{Arc, Mutex};

/// URL inicial por defecto al abrir el navegador interno sin destino específico.
pub const DEFAULT_HOME_URL: &str = "https://www.google.com";

/// Resumen ligero de una pestaña para pintar la barra de pestañas en GPUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeTabSummary {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub active: bool,
}

/// Resultado de sincronizar bounds, visibilidad y metadatos del WebView en cada frame.
#[derive(Default)]
pub struct NativeBrowserSyncResult {
    pub active_url_changed: Option<String>,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub tab_to_build: Option<imp::NativeBrowserTabBuild>,
}

/// Normaliza la entrada del usuario en la barra de direcciones (URL, `localhost`, dominio o búsqueda).
pub fn normalize_omnibox_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Escribe una URL o búsqueda.".into());
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("La dirección contiene caracteres de control inválidos.".into());
    }
    let low = trimmed.to_ascii_lowercase();
    if low == "about:blank" || low == "about:html" || low == "about:srcdoc" {
        return Ok(DEFAULT_HOME_URL.to_string());
    }
    if low.starts_with("http://")
        || low.starts_with("https://")
        || low.starts_with("file://")
    {
        return Ok(trimmed.to_string());
    }
    if low.starts_with("localhost")
        || low.starts_with("127.0.0.1")
        || low.starts_with("[::1]")
        || low.starts_with("0.0.0.0")
    {
        return Ok(format!("http://{trimmed}"));
    }
    let looks_like_host = !trimmed.contains(char::is_whitespace)
        && trimmed.contains('.')
        && !trimmed.starts_with('.')
        && !trimmed.ends_with('.');
    if looks_like_host {
        return Ok(format!("https://{trimmed}"));
    }
    let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    Ok(format!("https://www.google.com/search?q={encoded}"))
}

/// Only hand off the destination selected by the user. An embedded login,
/// challenge or OAuth callback belongs to its original browser session.
pub(super) fn canva_browser_target(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || !matches!(url.host_str(), Some("www.canva.com" | "canva.com"))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || raw.chars().any(char::is_control)
    {
        return None;
    }
    let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
    let simple_id = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let keep_path = match parts.as_slice() {
        ["design", id, "edit" | "view"] | ["folder", id] => simple_id(id),
        ["design", id, key, "edit" | "view"] => simple_id(id) && simple_id(key),
        ["projects" | "templates" | "brand"] => true,
        _ => false,
    };
    let path = if keep_path { url.path() } else { "/" };
    Some(format!("https://www.canva.com{path}"))
}

#[cfg(test)]
mod canva_tests {
    use super::canva_browser_target as target;

    #[test]
    fn handoff_preserves_design_and_folder_without_session_parameters() {
        for path in [
            "/design/D-01/edit",
            "/design/A_B/key-a/view",
            "/folder/F01",
            "/projects/",
        ] {
            let raw = format!("https://canva.com{path}?state=local#fragment");
            assert_eq!(target(&raw), Some(format!("https://www.canva.com{path}")));
        }
    }

    #[test]
    fn verification_and_sign_in_restart_at_canva_without_tokens() {
        for path in [
            "/login/?redirect=private",
            "/oauth/authorize?code=private",
            "/cdn-cgi/challenge-platform/",
            "/design/a%2fb/edit",
        ] {
            assert_eq!(
                target(&format!("https://www.canva.com{path}")).as_deref(),
                Some("https://www.canva.com/")
            );
        }
    }

    #[test]
    fn no_branded_action_on_unrelated_sites() {
        for url in [
            "https://canva.com.example.org",
            "http://canva.com",
            "https://canva.com@other.site/",
            "https://user@canva.com",
            "https://canva.com:444/",
            "https://fakecanva.com",
            "file:///canva.com",
        ] {
            assert_eq!(target(url), None, "{url}");
        }
    }
}

fn compact_title_from_url(url: &str) -> String {
    if let Ok(parsed) = url::Url::parse(url)
        && let Some(host) = parsed.host_str()
    {
        let clean = host.strip_prefix("www.").unwrap_or(host);
        if let Some(port) = parsed.port() {
            return format!("{clean}:{port}");
        }
        return clean.to_string();
    }
    url.chars().take(24).collect()
}

/// Clean, authentic desktop User-Agent strings so Google OAuth (`403 disallowed_useragent`),
/// Apple ID, Canva, Figma, Notion, and Cloudflare accept Cockpit's embedded WebView normally.
#[cfg(target_os = "macos")]
pub(crate) const DESKTOP_WEBVIEW_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Safari/605.1.15";
#[cfg(target_os = "windows")]
pub(crate) const DESKTOP_WEBVIEW_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36 Edg/134.0.0.0";

/// Detects OAuth / SSO sign-in popups (`window.open`) that rely on `window.opener` callbacks
/// (Google, Apple, Microsoft, GitHub, Canva, Figma, Slack, Notion, Clerk, Supabase, Auth0, Stripe)
/// including empty / `about:blank` initial popup windows before JS sets `location.href`, so they
/// open as real native popup windows sharing the same persistent cookie partition.
pub(crate) fn is_oauth_popup_url(raw: &str) -> bool {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() || low == "about:blank" {
        return true;
    }
    if !(low.starts_with("https://") || low.starts_with("http://")) {
        return false;
    }
    if let Ok(parsed) = url::Url::parse(&low)
        && let Some(host) = parsed.host_str()
    {
        let auth_host = host == "accounts.google.com"
            || host == "accounts.youtube.com"
            || host == "appleid.apple.com"
            || host == "login.microsoftonline.com"
            || host == "login.live.com"
            || host == "auth.openai.com"
            || host == "id.atlassian.com"
            || host == "login.salesforce.com"
            || host.ends_with(".auth0.com")
            || host.ends_with(".okta.com")
            || host.ends_with(".clerk.accounts.dev")
            || host.ends_with(".supabase.co")
            || host.ends_with(".firebaseapp.com");
        if auth_host {
            return true;
        }
        let path_q = format!(
            "{}?{}",
            parsed.path(),
            parsed.query().unwrap_or("")
        );
        return path_q.contains("/oauth")
            || path_q.contains("/authorize")
            || path_q.contains("/auth/")
            || path_q.contains("/signin")
            || path_q.contains("/sign-in")
            || path_q.contains("/login")
            || path_q.contains("/sso")
            || path_q.contains("/saml")
            || path_q.contains("/oidc")
            || path_q.contains("redirect_uri=")
            || path_q.contains("response_type=")
            || path_q.contains("client_id=");
    }
    false
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod imp {
    use super::*;
    use gpui::AsyncWindowContext;
    use std::collections::VecDeque;
    use wry::dpi::{LogicalPosition, LogicalSize};
    use wry::raw_window_handle::HasWindowHandle;
    use wry::{NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder};

    #[cfg(target_os = "windows")]
    use wry::raw_window_handle::{HandleError, RawWindowHandle, WindowHandle};

    #[cfg(target_os = "windows")]
    struct WebViewParent(RawWindowHandle);

    #[cfg(target_os = "windows")]
    impl HasWindowHandle for WebViewParent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // Captured from the live window on this thread immediately before Wry
            // reads the HWND and creates its child, ahead of its message pump.
            Ok(unsafe { WindowHandle::borrow_raw(self.0) })
        }
    }

    #[derive(Default)]
    struct SharedTabMeta {
        url: String,
        title: String,
        pending_new_tabs: Vec<String>,
        dirty: bool,
    }

    struct NativeBrowserTab {
        id: u64,
        webview: WebView,
        meta: Arc<Mutex<SharedTabMeta>>,
        last_bounds: Option<(i32, i32, i32, i32)>,
        visible: bool,
        corner_sync_pending: u8,
    }

    pub struct NativeBrowserHost {
        tabs: Vec<NativeBrowserTab>,
        web_context: Option<WebContext>,
        active_tab: usize,
        next_tab_id: u64,
        last_reported_url: String,
        pending_tabs: VecDeque<String>,
        building_tab: bool,
        initial_tab_failed: bool,
    }

    impl Default for NativeBrowserHost {
        fn default() -> Self {
            Self {
                web_context: None,
                tabs: Vec::new(),
                active_tab: 0,
                next_tab_id: 1,
                last_reported_url: String::new(),
                pending_tabs: VecDeque::new(),
                building_tab: false,
                initial_tab_failed: false,
            }
        }
    }

    /// Logical corner radius matching `preview_panel.rs` (`radius::SURFACE - 1px` border inset)
    /// so the native WKWebView (macOS) and WebView2 (Windows) clip smoothly inside the rounded panel.
    const WEBVIEW_CORNER_RADIUS: f64 = (crate::theme::radius::SURFACE - 1.0) as f64;

    #[cfg(target_os = "macos")]
    fn apply_webview_rounded_corners(webview: &WebView, _w: i32, _h: i32) {
        use std::ffi::{c_char, c_void};
        use wry::WebViewExtMacOS as _;

        unsafe extern "C" {
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        let wk = webview.webview();
        let wk_ptr = &*wk as *const _ as *mut c_void;
        if wk_ptr.is_null() {
            return;
        }
        unsafe {
            let msg_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, bool) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_get_id: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_f64: unsafe extern "C" fn(*mut c_void, *mut c_void, f64) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_set_id: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_nsstring: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());

            msg_set_bool(wk_ptr, sel_registerName(c"setWantsLayer:".as_ptr()), true);
            let layer = msg_get_id(wk_ptr, sel_registerName(c"layer".as_ptr()));
            if !layer.is_null() {
                msg_set_f64(
                    layer,
                    sel_registerName(c"setCornerRadius:".as_ptr()),
                    WEBVIEW_CORNER_RADIUS,
                );
                msg_set_bool(layer, sel_registerName(c"setMasksToBounds:".as_ptr()), true);
                let ns_str_cls = objc_getClass(c"NSString".as_ptr());
                if !ns_str_cls.is_null() {
                    let continuous = msg_nsstring(
                        ns_str_cls,
                        sel_registerName(c"stringWithUTF8String:".as_ptr()),
                        c"continuous".as_ptr(),
                    );
                    if !continuous.is_null() {
                        msg_set_id(
                            layer,
                            sel_registerName(c"setCornerCurve:".as_ptr()),
                            continuous,
                        );
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn apply_webview_rounded_corners(webview: &WebView, w: i32, h: i32) {
        use wry::WebViewExtWindows as _;

        #[derive(Clone, Copy, Default)]
        #[repr(C)]
        struct WinRect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }

        struct ChildClipCtx {
            parent_wr: WinRect,
            phys_w: i32,
            phys_h: i32,
            dia: i32,
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateRoundRectRgn(
                x1: i32,
                y1: i32,
                x2: i32,
                y2: i32,
                w_ellipse: i32,
                h_ellipse: i32,
            ) -> isize;
            fn DeleteObject(ho: isize) -> i32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowRgn(hwnd: isize, hrgn: isize, redraw: i32) -> i32;
            fn GetDpiForWindow(hwnd: isize) -> u32;
            fn GetClientRect(hwnd: isize, rect: *mut WinRect) -> i32;
            fn GetWindowRect(hwnd: isize, rect: *mut WinRect) -> i32;
            fn EnumChildWindows(
                hwnd_parent: isize,
                lp_enum_func: unsafe extern "system" fn(isize, isize) -> i32,
                lparam: isize,
            ) -> i32;
        }

        unsafe extern "system" fn clip_child_cb(child: isize, lparam: isize) -> i32 {
            unsafe {
                let ctx = &*(lparam as *const ChildClipCtx);
                let mut child_wr = WinRect::default();
                if GetWindowRect(child, &mut child_wr) == 0 {
                    return 1;
                }
                let dx = ctx.parent_wr.left - child_wr.left;
                let dy = ctx.parent_wr.top - child_wr.top;
                let rgn = CreateRoundRectRgn(
                    dx,
                    dy,
                    dx + ctx.phys_w + 1,
                    dy + ctx.phys_h + 1,
                    ctx.dia,
                    ctx.dia,
                );
                if rgn != 0 && SetWindowRgn(child, rgn, 1) == 0 {
                    DeleteObject(rgn);
                }
            }
            1
        }

        let hwnd = webview.hwnd().0 as isize;
        if hwnd == 0 || w <= 2 || h <= 2 {
            return;
        }
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi >= 96 { dpi as f64 / 96.0 } else { 1.0 };
            let mut client = WinRect::default();
            let (phys_w, phys_h) = if GetClientRect(hwnd, &mut client) != 0
                && client.right > 2
                && client.bottom > 2
            {
                (client.right, client.bottom)
            } else {
                (((w as f64) * scale).round() as i32, ((h as f64) * scale).round() as i32)
            };
            let dia = (WEBVIEW_CORNER_RADIUS * 2.0 * scale).round() as i32;
            let rgn = CreateRoundRectRgn(0, 0, phys_w + 1, phys_h + 1, dia, dia);
            if rgn != 0 && SetWindowRgn(hwnd, rgn, 1) == 0 {
                DeleteObject(rgn);
            }
            let mut parent_wr = WinRect::default();
            if GetWindowRect(hwnd, &mut parent_wr) != 0 {
                let ctx = ChildClipCtx {
                    parent_wr,
                    phys_w,
                    phys_h,
                    dia,
                };
                let _ = EnumChildWindows(hwnd, clip_child_cb, (&ctx as *const ChildClipCtx) as isize);
            }
        }
    }

    fn to_wry_rect(bounds: (f32, f32, f32, f32)) -> (Rect, (i32, i32, i32, i32)) {
        let x = bounds.0.round() as i32;
        let y = bounds.1.round() as i32;
        let w = (bounds.2.round() as i32).max(1);
        let h = (bounds.3.round() as i32).max(1);
        let rect = Rect {
            position: LogicalPosition::new(x as f64, y as f64).into(),
            size: LogicalSize::new(w as f64, h as f64).into(),
        };
        (rect, (x, y, w, h))
    }

    impl NativeBrowserHost {
        pub fn is_supported() -> bool {
            true
        }

        pub fn has_tabs(&self) -> bool {
            !self.tabs.is_empty()
        }

        pub fn tab_summaries(&self) -> Vec<NativeTabSummary> {
            self.tabs
                .iter()
                .enumerate()
                .map(|(ix, tab)| {
                    let (url, title) = tab
                        .meta
                        .lock()
                        .map(|m| (m.url.clone(), m.title.clone()))
                        .unwrap_or_default();
                    let display_title = if title.trim().is_empty() {
                        compact_title_from_url(&url)
                    } else {
                        title
                    };
                    NativeTabSummary {
                        id: tab.id,
                        title: display_title,
                        url,
                        active: ix == self.active_tab,
                    }
                })
                .collect()
        }

        pub fn active_url(&self) -> Option<String> {
            let tab = self.tabs.get(self.active_tab)?;
            if let Ok(live) = tab.webview.url()
                && !live.is_empty()
            {
                return Some(live);
            }
            tab.meta.lock().ok().map(|m| m.url.clone())
        }

        pub fn queue_new_tab(&mut self, url: String) {
            self.pending_tabs.push_back(url);
        }

        pub fn retry_initial_tab(&mut self) {
            self.initial_tab_failed = false;
        }

        pub fn finish_tab_build(
            &mut self,
            completed: NativeBrowserTabBuildResult,
            initial_url: &str,
        ) -> Result<String, String> {
            self.building_tab = false;
            self.web_context = Some(completed.web_context);
            let tab = completed
                .tab
                .inspect_err(|_| self.initial_tab_failed = self.tabs.is_empty())?;
            self.initial_tab_failed = false;
            self.next_tab_id += 1;
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
            self.last_reported_url.clear();
            if completed.initial && initial_url != completed.url {
                return self.navigate_active(initial_url);
            }
            Ok(completed.url)
        }

        pub fn select_tab(
            &mut self,
            ix: usize,
            bounds: Option<(f32, f32, f32, f32)>,
            visible: bool,
        ) {
            if ix >= self.tabs.len() {
                return;
            }
            self.active_tab = ix;
            let rect_pair = bounds.map(to_wry_rect);
            for (i, tab) in self.tabs.iter_mut().enumerate() {
                let want_vis = visible && i == ix;
                if want_vis
                    && let Some((ref rect, key)) = rect_pair
                    && tab.last_bounds != Some(key)
                {
                    let _ = tab.webview.set_bounds(*rect);
                    apply_webview_rounded_corners(&tab.webview, key.2, key.3);
                    tab.last_bounds = Some(key);
                }
                if tab.visible != want_vis {
                    let _ = tab.webview.set_visible(want_vis);
                    tab.visible = want_vis;
                    if want_vis {
                        tab.corner_sync_pending = 3;
                        if let Some((_, key)) = rect_pair {
                            apply_webview_rounded_corners(&tab.webview, key.2, key.3);
                        }
                    }
                }
            }
        }

        pub fn close_tab(
            &mut self,
            ix: usize,
            bounds: Option<(f32, f32, f32, f32)>,
            visible: bool,
        ) {
            if ix >= self.tabs.len() {
                return;
            }
            let removed = self.tabs.remove(ix);
            let _ = removed.webview.focus_parent();
            let _ = removed.webview.set_visible(false);
            let _ = removed.webview.focus_parent();
            drop(removed);
            if self.tabs.is_empty() {
                self.active_tab = 0;
                self.last_reported_url.clear();
                return;
            }
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
            self.select_tab(self.active_tab, bounds, visible);
        }

        pub fn navigate_active(&mut self, raw: &str) -> Result<String, String> {
            let url = normalize_omnibox_input(raw)?;
            let Some(tab) = self.tabs.get_mut(self.active_tab) else {
                return Err("No hay pestaña activa en el navegador interno.".into());
            };
            tab.webview
                .load_url(&url)
                .map_err(|e| format!("No se pudo cargar `{url}`: {e}"))?;
            if let Ok(mut g) = tab.meta.lock() {
                g.url = url.clone();
                g.dirty = true;
            }
            Ok(url)
        }

        pub fn inspect(&mut self, request: orchestrator_runtime::browser_snapshot::Request) {
            use orchestrator_runtime::browser_snapshot::{
                BrowserCommand, CLEAR_OVERLAYS_JS, build_click_script,
                build_extract_markdown_script, build_inspect_script, build_scroll_script,
                build_type_script,
            };
            match request.command().clone() {
                BrowserCommand::Navigate { url } => match self.navigate_active(&url) {
                    Ok(loaded) => {
                        request.reply(&serde_json::json!({ "ok": true, "url": loaded }).to_string());
                    }
                    Err(e) => {
                        request.reply(&serde_json::json!({ "ok": false, "error": e }).to_string());
                    }
                },
                BrowserCommand::Back => {
                    self.go_back();
                    request.reply(&serde_json::json!({ "ok": true, "action": "back" }).to_string());
                }
                BrowserCommand::Forward => {
                    self.go_forward();
                    request.reply(&serde_json::json!({ "ok": true, "action": "forward" }).to_string());
                }
                BrowserCommand::Reload => {
                    self.reload();
                    request.reply(&serde_json::json!({ "ok": true, "action": "reload" }).to_string());
                }
                cmd => {
                    let Some(tab) = self.tabs.get(self.active_tab) else {
                        return;
                    };
                    let script = match cmd {
                        BrowserCommand::Inspect { show_boxes, accent_hex } => {
                            build_inspect_script(show_boxes, accent_hex)
                        }
                        BrowserCommand::ClickElement { id, accent_hex } => {
                            build_click_script(id, accent_hex)
                        }
                        BrowserCommand::TypeInto { id, text, submit, accent_hex } => {
                            build_type_script(id, &text, submit, accent_hex)
                        }
                        BrowserCommand::ScrollPage { direction, amount } => {
                            build_scroll_script(&direction, amount)
                        }
                        BrowserCommand::ExtractMarkdown => build_extract_markdown_script(),
                        BrowserCommand::ClearOverlays => CLEAR_OVERLAYS_JS.to_string(),
                        BrowserCommand::Navigate { .. }
                        | BrowserCommand::Back
                        | BrowserCommand::Forward
                        | BrowserCommand::Reload => unreachable!(),
                    };
                    let _ = tab.webview.evaluate_script_with_callback(&script, move |raw| {
                        // WKWebView/WebView2 may JSON-quote string results returned by evaluate_script.
                        let unwrapped = serde_json::from_str::<String>(&raw).unwrap_or(raw);
                        request.reply(&unwrapped);
                    });
                }
            }
        }

        pub fn set_boxes_visible(&self, show: bool, accent_hex: u32) {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let script = if show {
                    orchestrator_runtime::browser_snapshot::build_inspect_script(true, accent_hex)
                } else {
                    orchestrator_runtime::browser_snapshot::CLEAR_OVERLAYS_JS.to_string()
                };
                let _ = tab.webview.evaluate_script(&script);
            }
        }

        pub fn go_back(&self) {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let _ = tab.webview.evaluate_script("history.back()");
            }
        }

        pub fn go_forward(&self) {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let _ = tab.webview.evaluate_script("history.forward()");
            }
        }

        pub fn reload(&self) {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                let _ = tab.webview.reload();
            }
        }

        pub fn toggle_devtools(&self) {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                if tab.webview.is_devtools_open() {
                    tab.webview.close_devtools();
                } else {
                    tab.webview.open_devtools();
                }
            }
        }

        pub fn has_pending_updates(&self) -> bool {
            for tab in &self.tabs {
                if let Ok(g) = tab.meta.lock()
                    && (g.dirty || !g.pending_new_tabs.is_empty())
                {
                    return true;
                }
            }
            if let Some(tab) = self.tabs.get(self.active_tab)
                && let Ok(live_url) = tab.webview.url()
                && !live_url.is_empty()
                && live_url != self.last_reported_url
            {
                return true;
            }
            false
        }

        pub fn has_visible_tab(&self) -> bool {
            self.tabs.iter().any(|t| t.visible)
        }

        pub fn focus_parent(&self) {
            if let Some(tab) = self.tabs.get(self.active_tab).or_else(|| self.tabs.first()) {
                let _ = tab.webview.focus_parent();
            }
            #[cfg(target_os = "windows")]
            crate::windows_shell::focus_main_hwnd();
        }

        pub fn hide_all(&mut self) {
            let mut hid_any = false;
            for tab in &mut self.tabs {
                if tab.visible {
                    // Restore native OS firstResponder / HWND focus back to the host GPUI
                    // view so keyboard input keeps working after closing/hiding the browser.
                    let _ = tab.webview.focus_parent();
                    let _ = tab.webview.set_visible(false);
                    let _ = tab.webview.focus_parent();
                    tab.visible = false;
                    hid_any = true;
                }
            }
            if hid_any {
                if let Some(tab) = self.tabs.first() {
                    let _ = tab.webview.focus_parent();
                }
            }
        }

        pub fn sync(
            &mut self,
            bounds: Option<(f32, f32, f32, f32)>,
            visible: bool,
            initial_url: &str,
        ) -> NativeBrowserSyncResult {
            let mut out = NativeBrowserSyncResult::default();
            let Some(b) = bounds.filter(|b| visible && b.2 >= 40.0 && b.3 >= 40.0) else {
                self.hide_all();
                return out;
            };

            for tab in &self.tabs {
                if let Ok(mut meta) = tab.meta.lock() {
                    self.pending_tabs.extend(meta.pending_new_tabs.drain(..));
                    meta.dirty = false;
                }
            }

            // Sincronizar bounds y visibilidad solo si cambiaron.
            let (rect, key) = to_wry_rect(b);
            for (ix, tab) in self.tabs.iter_mut().enumerate() {
                let want_vis = ix == self.active_tab;
                if want_vis && tab.last_bounds != Some(key) {
                    let _ = tab.webview.set_bounds(rect);
                    apply_webview_rounded_corners(&tab.webview, key.2, key.3);
                    tab.last_bounds = Some(key);
                    tab.corner_sync_pending = 2;
                } else if want_vis && tab.corner_sync_pending > 0 {
                    apply_webview_rounded_corners(&tab.webview, key.2, key.3);
                    tab.corner_sync_pending -= 1;
                }
                if tab.visible != want_vis {
                    let _ = tab.webview.set_visible(want_vis);
                    tab.visible = want_vis;
                    if want_vis {
                        tab.corner_sync_pending = 3;
                        apply_webview_rounded_corners(&tab.webview, key.2, key.3);
                        // Do not steal keyboard focus away from GPUI's chat composer merely
                        // because the side-panel browser appeared; the user will focus WebView
                        // explicitly when clicking inside the page.
                        let _ = tab.webview.focus_parent();
                        #[cfg(target_os = "windows")]
                        crate::windows_shell::focus_main_hwnd();
                    }
                }
            }

            // Mantener sincronizada la barra de URL con navegaciones internas (SPA/clics).
            if let Some(tab) = self.tabs.get(self.active_tab)
                && let Ok(live_url) = tab.webview.url()
                && !live_url.is_empty()
                && live_url != self.last_reported_url
            {
                self.last_reported_url = live_url.clone();
                if let Ok(mut g) = tab.meta.lock() {
                    g.url = live_url.clone();
                }
                out.active_url_changed = Some(live_url);
            }

            if !self.building_tab {
                let initial = self.pending_tabs.is_empty();
                if let Some(url) = self.pending_tabs.pop_front().or_else(|| {
                    (self.tabs.is_empty() && !self.initial_tab_failed)
                        .then(|| initial_url.to_owned())
                }) {
                    self.building_tab = true;
                    out.tab_to_build = Some(NativeBrowserTabBuild {
                        id: self.next_tab_id,
                        url,
                        initial,
                        bounds: b,
                        web_context: self.web_context.take(),
                    });
                }
            }
            out
        }
    }

    pub struct NativeBrowserTabBuild {
        id: u64,
        url: String,
        initial: bool,
        bounds: (f32, f32, f32, f32),
        web_context: Option<WebContext>,
    }

    pub struct NativeBrowserTabBuildResult {
        tab: Result<NativeBrowserTab, String>,
        url: String,
        initial: bool,
        web_context: WebContext,
    }

    impl NativeBrowserTabBuild {
        pub fn build(
            mut self,
            profile: BrowserProfile,
            cx: &mut AsyncWindowContext,
        ) -> Option<NativeBrowserTabBuildResult> {
            let mut web_context = self
                .web_context
                .take()
                .unwrap_or_else(|| WebContext::new(Some(profile.directory())));

            #[cfg(target_os = "windows")]
            let tab = {
                let parent = cx
                    .update(|window, _| {
                        HasWindowHandle::window_handle(window)
                            .map(|handle| WebViewParent(handle.as_raw()))
                    })
                    .ok()?;
                // WebView2 dispatches Windows messages during construction. Those
                // callbacks must be able to borrow the GPUI app and window again.
                parent
                    .map_err(|error| {
                        format!("No se pudo obtener la ventana del navegador: {error}")
                    })
                    .and_then(|parent| self.build_child(&parent, &mut web_context, profile))
            };
            #[cfg(target_os = "macos")]
            let tab = cx
                .update(|window, _| self.build_child(window, &mut web_context, profile))
                .ok()?;

            Some(NativeBrowserTabBuildResult {
                tab,
                url: self.url,
                initial: self.initial,
                web_context,
            })
        }

        fn build_child(
            &self,
            parent: &impl HasWindowHandle,
            web_context: &mut WebContext,
            profile: BrowserProfile,
        ) -> Result<NativeBrowserTab, String> {
            let (rect, key) = to_wry_rect(self.bounds);
            let meta = Arc::new(Mutex::new(SharedTabMeta {
                url: self.url.clone(),
                title: compact_title_from_url(&self.url),
                pending_new_tabs: Vec::new(),
                dirty: true,
            }));

            let nav_meta = Arc::clone(&meta);
            let title_meta = Arc::clone(&meta);
            let newwin_meta = Arc::clone(&meta);

            let effective_url = {
                let low = self.url.trim().to_ascii_lowercase();
                if low.is_empty() || low.starts_with("about:") {
                    DEFAULT_HOME_URL.to_string()
                } else {
                    self.url.clone()
                }
            };
            // Use a clean desktop User-Agent so Google OAuth, Apple ID, Canva & Figma do not reject
            // embedded sign-in, while preserving the named persistent website store per profile.
            let builder = WebViewBuilder::new_with_web_context(web_context)
                .with_user_agent(DESKTOP_WEBVIEW_UA)
                .with_url(&effective_url)
                .with_bounds(rect)
                .with_visible(false)
                .with_devtools(true)
                .with_clipboard(true)
                .with_autoplay(true);
            let builder = storage::configure(builder, profile);
            let webview = builder
                .with_navigation_handler(move |next_url| {
                    // #27: Never let internal `about:blank`/`about:html`/`about:srcdoc` frames
                    // clobber the real URL in the omnibox or tab state.
                    let low = next_url.trim().to_ascii_lowercase();
                    if !low.is_empty()
                        && !low.starts_with("about:")
                        && !low.starts_with("javascript:")
                        && !low.starts_with("blob:")
                        && let Ok(mut g) = nav_meta.lock()
                        && g.url != next_url
                    {
                        g.url = next_url;
                        g.dirty = true;
                    }
                    true
                })
                .with_document_title_changed_handler(move |next_title| {
                    if let Ok(mut g) = title_meta.lock()
                        && !next_title.trim().is_empty()
                        && g.title != next_title
                    {
                        g.title = next_title;
                        g.dirty = true;
                    }
                })
                .with_new_window_req_handler(move |popup_url, _features| {
                    let low = popup_url.to_ascii_lowercase();
                    if is_oauth_popup_url(&low) {
                        NewWindowResponse::Allow
                    } else if low.starts_with("http://") || low.starts_with("https://") {
                        if let Ok(mut g) = newwin_meta.lock() {
                            if g.pending_new_tabs.len() < 4 {
                                g.pending_new_tabs.push(popup_url);
                            }
                            g.dirty = true;
                        }
                        NewWindowResponse::Deny
                    } else {
                        NewWindowResponse::Deny
                    }
                })
                .build_as_child(parent)
                .map_err(|e| format!("No se pudo crear el navegador embebido: {e}"))?;

            apply_webview_rounded_corners(&webview, key.2, key.3);

            Ok(NativeBrowserTab {
                id: self.id,
                webview,
                meta,
                last_bounds: Some(key),
                visible: false,
                corner_sync_pending: 3,
            })
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    use super::*;

    #[derive(Default)]
    pub struct NativeBrowserHost;

    impl NativeBrowserHost {
        pub fn is_supported() -> bool {
            false
        }
        pub fn has_tabs(&self) -> bool {
            false
        }
        pub fn tab_summaries(&self) -> Vec<NativeTabSummary> {
            Vec::new()
        }
        pub fn active_url(&self) -> Option<String> {
            None
        }
        pub fn queue_new_tab(&mut self, _url: String) {}
        pub fn retry_initial_tab(&mut self) {}
        pub fn select_tab(
            &mut self,
            _ix: usize,
            _bounds: Option<(f32, f32, f32, f32)>,
            _visible: bool,
        ) {
        }
        pub fn close_tab(
            &mut self,
            _ix: usize,
            _bounds: Option<(f32, f32, f32, f32)>,
            _visible: bool,
        ) {
        }
        pub fn navigate_active(&mut self, _raw: &str) -> Result<String, String> {
            Err("Usa la pestaña Chrome CDP en este sistema.".into())
        }
        pub fn inspect(&mut self, _request: orchestrator_runtime::browser_snapshot::Request) {}
        pub fn go_back(&self) {}
        pub fn go_forward(&self) {}
        pub fn reload(&self) {}
        pub fn toggle_devtools(&self) {}
        pub fn set_boxes_visible(&self, _show: bool, _accent_hex: u32) {}
        pub fn has_pending_updates(&self) -> bool {
            false
        }
        pub fn has_visible_tab(&self) -> bool {
            false
        }
        pub fn focus_parent(&self) {}
        pub fn hide_all(&mut self) {}
        pub fn sync(
            &mut self,
            _bounds: Option<(f32, f32, f32, f32)>,
            _visible: bool,
            _initial_url: &str,
        ) -> NativeBrowserSyncResult {
            NativeBrowserSyncResult::default()
        }
    }
}

pub use imp::NativeBrowserHost;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn browser_sync_waits_for_bounds_and_schedules_one_build_at_a_time() {
        let mut host = NativeBrowserHost::default();
        let bounds = Some((20., 80., 400., 300.));

        assert!(
            host.sync(None, true, DEFAULT_HOME_URL)
                .tab_to_build
                .is_none()
        );
        assert!(
            host.sync(bounds, false, DEFAULT_HOME_URL)
                .tab_to_build
                .is_none()
        );
        assert!(
            host.sync(bounds, true, DEFAULT_HOME_URL)
                .tab_to_build
                .is_some()
        );

        host.queue_new_tab(DEFAULT_HOME_URL.to_owned());
        assert!(
            host.sync(bounds, true, DEFAULT_HOME_URL)
                .tab_to_build
                .is_none()
        );
    }

    #[test]
    fn omnibox_normalizes_urls_localhost_and_search_queries() {
        assert_eq!(
            normalize_omnibox_input("https://github.com/M4QSZ").unwrap(),
            "https://github.com/M4QSZ"
        );
        assert_eq!(
            normalize_omnibox_input("localhost:5173").unwrap(),
            "http://localhost:5173"
        );
        assert_eq!(
            normalize_omnibox_input("127.0.0.1:3000/app").unwrap(),
            "http://127.0.0.1:3000/app"
        );
        assert_eq!(
            normalize_omnibox_input("youtube.com").unwrap(),
            "https://youtube.com"
        );
        assert_eq!(
            normalize_omnibox_input("rust gpui docs").unwrap(),
            "https://www.google.com/search?q=rust+gpui+docs"
        );
        assert!(normalize_omnibox_input("   ").is_err());
    }

    #[test]
    fn oauth_popup_detector_allows_sign_in_popups_and_tabs_normal_links() {
        assert!(is_oauth_popup_url(""));
        assert!(is_oauth_popup_url("about:blank"));
        assert!(is_oauth_popup_url("https://accounts.google.com/o/oauth2/v2/auth?client_id=abc"));
        assert!(is_oauth_popup_url("https://www.canva.com/oauth/authorize?redirect_uri=x"));
        assert!(is_oauth_popup_url("https://appleid.apple.com/auth/authorize"));
        assert!(is_oauth_popup_url("https://auth.openai.com/authorize?response_type=code"));
        assert!(is_oauth_popup_url("https://github.com/login?return_to=%2Fsettings"));
        assert!(!is_oauth_popup_url("https://www.canva.com/design/DAHdcymfTSs/edit"));
        assert!(!is_oauth_popup_url("https://github.com/M4QSZ/Cockpit"));
    }
}
