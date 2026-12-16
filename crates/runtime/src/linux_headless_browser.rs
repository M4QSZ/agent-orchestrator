//! Embedded Linux Chromium. Each role owns its own child and data directory.
//! A fresh DevToolsActivePort file identifies that child. Never probe or
//! attach to a pre-existing Chrome, even when our own startup fails.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use crate::browser_profile::BrowserProfile;
use crate::cdp_browser::{
    CdpPageInfo, is_blank_or_placeholder_url, is_cloudflare_or_interactive_domain,
    navigate_cdp_page_blocking, normalize_navigation_url, normalize_navigation_url_or_default,
    parse_cdp_pages_json,
};

pub const DEFAULT_LINUX_BROWSER_URL: &str = "https://www.google.com";

struct OwnedBrowser {
    child: Child,
    port: u16,
    browser_ws: String,
}

fn slot(profile: BrowserProfile) -> &'static Mutex<Option<OwnedBrowser>> {
    static COCKPIT: Mutex<Option<OwnedBrowser>> = Mutex::new(None);
    static ASSISTANT: Mutex<Option<OwnedBrowser>> = Mutex::new(None);
    match profile {
        BrowserProfile::Cockpit => &COCKPIT,
        BrowserProfile::Assistant => &ASSISTANT,
    }
}

fn endpoint_from_file(raw: &str) -> Option<(u16, String)> {
    let mut lines = raw.lines();
    let port = lines.next()?.parse::<u16>().ok()?;
    let path = lines.next()?;
    let id = path.strip_prefix("/devtools/browser/")?;
    if port == 0 || !valid_id(id) {
        return None;
    }
    Some((port, format!("ws://127.0.0.1:{port}{path}")))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn owns_page(port: u16, page: &CdpPageInfo) -> bool {
    page.port == port
        && valid_id(&page.id)
        && page.ws_url == format!("ws://127.0.0.1:{port}/devtools/page/{}", page.id)
}

/// Construye los argumentos exactos para lanzar Chrome/Chromium headless en segundo plano.
pub fn build_headless_chrome_args(port: u16, profile_dir: &Path, initial_url: &str) -> Vec<String> {
    let target_url = normalize_navigation_url(initial_url)
        .unwrap_or_else(|_| DEFAULT_LINUX_BROWSER_URL.to_string());
    vec![
        "--headless=new".to_string(),
        format!("--remote-debugging-port={port}"),
        "--remote-debugging-address=127.0.0.1".to_string(),
        format!("--user-data-dir={}", profile_dir.display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--window-size=1120,760".to_string(),
        target_url,
    ]
}

/// Prepara una URL para el query string literal que espera `DevToolsHttpHandler` en `/json/new?<url>`.
pub fn sanitize_cdp_new_tab_query(raw_url: &str) -> Result<String, String> {
    let normalized = normalize_navigation_url(raw_url)?;
    Ok(normalized.replace(' ', "%20"))
}

/// Parsea el JSON de una sola pestaña devuelto por `/json/new`.
pub fn parse_single_cdp_page_json(raw: &str, port: u16) -> Result<CdpPageInfo, String> {
    let item: Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON CDP inválido en /json/new: {e}"))?;
    let ws = item
        .get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if ws.is_empty() {
        return Err("La pestaña nueva de Chromium headless no expuso webSocketDebuggerUrl.".into());
    }
    let url = item
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&url)
        .to_string();
    let page = CdpPageInfo {
        id: item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        title,
        url,
        ws_url: ws.to_string(),
        port,
    };
    if !owns_page(port, &page) {
        return Err("La pestaña no pertenece a este navegador.".into());
    }
    Ok(page)
}

fn cdp_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_millis(350))
        .timeout_read(Duration::from_millis(900))
        .build()
}

fn read_pages(port: u16) -> Result<Vec<CdpPageInfo>, String> {
    let body = cdp_http_agent()
        .get(&format!("{}/json/list", crate::http_client::loopback_origin(port)))
        .call()
        .map_err(|e| format!("Chromium interno no responde: {e}"))?
        .into_string()
        .map_err(|e| format!("No se pudo leer la respuesta de Chromium: {e}"))?;
    let mut pages = parse_cdp_pages_json(&body, port)?;
    pages.retain(|page| owns_page(port, page));
    Ok(pages)
}

fn launch(profile: BrowserProfile, initial_url: &str) -> Result<OwnedBrowser, String> {
    let chrome = crate::bridges::find_chrome_executable().ok_or_else(|| {
        "Instala Chromium o Google Chrome para usar el navegador interno.".to_string()
    })?;
    let dir = profile.directory();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear el perfil del navegador interno: {e}"))?;
    let active_port = dir.join("DevToolsActivePort");
    let previous = std::fs::read_to_string(&active_port).ok();
    // 0 asks Chromium to allocate an unused loopback port for this process.
    let mut cmd = Command::new(chrome);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let use_interactive = is_cloudflare_or_interactive_domain(initial_url)
        && (std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some());
    let launch_args = if use_interactive {
        crate::cdp_browser::build_interactive_chrome_args(0, &dir, Some(initial_url))
    } else {
        build_headless_chrome_args(0, &dir, initial_url)
    };
    let mut child = cmd
        .args(launch_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar Chromium: {e}"))?;

    for _ in 0..32 {
        std::thread::sleep(Duration::from_millis(125));
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        if let Ok(raw) = std::fs::read_to_string(&active_port)
            && previous.as_ref() != Some(&raw)
            && let Some((port, browser_ws)) = endpoint_from_file(&raw)
            && let Ok(response) = cdp_http_agent()
                .get(&format!("{}/json/version", crate::http_client::loopback_origin(port)))
                .call()
            && let Ok(version) = serde_json::from_reader::<_, Value>(response.into_reader())
            && version["webSocketDebuggerUrl"].as_str() == Some(&browser_ws)
            && matches!(child.try_wait(), Ok(None))
        {
            return Ok(OwnedBrowser {
                child,
                port,
                browser_ws,
            });
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("No se pudo iniciar un navegador aislado para este perfil.".into())
}

// Serialize startup and tab operations per profile. A closed or missing child
// cannot be replaced by an unrelated process listening on its former port.
fn with_browser<T>(
    profile: BrowserProfile,
    initial_url: Option<&str>,
    action: impl FnOnce(u16) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = slot(profile)
        .lock()
        .map_err(|_| "Perfil de navegador no disponible.")?;
    if let Some(browser) = guard.as_mut() {
        match browser.child.try_wait() {
            Ok(None) => return action(browser.port),
            Ok(Some(_)) => *guard = None,
            Err(e) => return Err(format!("No se pudo comprobar Chromium: {e}")),
        }
    }
    let url = initial_url.ok_or("El navegador interno no está abierto.")?;
    let browser = launch(profile, url)?;
    let port = browser.port;
    *guard = Some(browser);
    action(port)
}

pub fn list_linux_embedded_pages(profile: BrowserProfile) -> Result<Vec<CdpPageInfo>, String> {
    with_browser(profile, None, read_pages)
}

pub fn ensure_linux_embedded_pages(
    profile: BrowserProfile,
    initial_url: &str,
) -> Result<Vec<CdpPageInfo>, String> {
    let target_url = normalize_navigation_url_or_default(Some(initial_url));
    with_browser(profile, Some(&target_url), |port| {
        // Chromium may publish its endpoint before creating/navigating the initial page.
        for _ in 0..10 {
            let mut pages = read_pages(port)?;
            if !pages.is_empty() {
                if pages.iter().all(|p| is_blank_or_placeholder_url(&p.url)) {
                    if let Some(first) = pages.first_mut()
                        && navigate_cdp_page_blocking(&first.ws_url, &target_url).is_ok()
                    {
                        first.url = target_url.clone();
                    } else if let Ok(tab) = new_tab(port, &target_url) {
                        return Ok(vec![tab]);
                    }
                }
                return Ok(pages);
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        Ok(vec![new_tab(port, &target_url)?])
    })
}

pub fn open_linux_embedded_tab(profile: BrowserProfile, url: &str) -> Result<CdpPageInfo, String> {
    with_browser(profile, None, |port| new_tab(port, url))
}

fn new_tab(port: u16, url: &str) -> Result<CdpPageInfo, String> {
    let query = sanitize_cdp_new_tab_query(url)?;
    let endpoint = format!("{}/json/new?{query}", crate::http_client::loopback_origin(port));
    let response = cdp_http_agent()
        .put(&endpoint)
        .call()
        .map_err(|e| format!("No se pudo abrir la pestaña: {e}"))?;
    let body = response
        .into_string()
        .map_err(|e| format!("No se pudo leer la nueva pestaña: {e}"))?;
    parse_single_cdp_page_json(&body, port)
}

pub fn close_linux_embedded_tab(profile: BrowserProfile, page_id: &str) -> Result<(), String> {
    if !valid_id(page_id) {
        return Err("ID de pestaña CDP inválido.".into());
    }
    with_browser(profile, None, |port| {
        cdp_http_agent()
            .get(&format!("{}/json/close/{page_id}", crate::http_client::loopback_origin(port)))
            .call()
            .map_err(|e| format!("No se pudo cerrar la pestaña: {e}"))?;
        Ok(())
    })
}

fn stop(mut browser: OwnedBrowser) {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    if !matches!(browser.child.try_wait(), Ok(None)) {
        return;
    }
    // Ask Chromium to flush persistent cookies and storage before exiting.
    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        rt.block_on(async {
            let _ = tokio::time::timeout(Duration::from_millis(800), async {
                if let Ok((mut ws, _)) = tokio_tungstenite::connect_async(&browser.browser_ws).await
                {
                    let _ = ws
                        .send(Message::text(r#"{"id":1,"method":"Browser.close"}"#))
                        .await;
                }
            })
            .await;
        });
    }
    for _ in 0..20 {
        if !matches!(browser.child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = browser.child.kill();
    let _ = browser.child.wait();
}

pub fn stop_linux_embedded_browser() {
    std::thread::scope(|scope| {
        for profile in [BrowserProfile::Cockpit, BrowserProfile::Assistant] {
            if let Ok(mut guard) = slot(profile).lock()
                && let Some(browser) = guard.take()
            {
                scope.spawn(move || stop(browser));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_profiles_never_attach_to_another_browser() {
        assert!(!std::ptr::eq(
            slot(BrowserProfile::Cockpit),
            slot(BrowserProfile::Assistant)
        ));
        assert_eq!(
            endpoint_from_file("60314\n/devtools/browser/c4-f2"),
            Some((60314, "ws://127.0.0.1:60314/devtools/browser/c4-f2".into()))
        );
        for bad in [
            "0\n/devtools/browser/test",
            "9222",
            "9222\n/devtools/page/a",
            "9222\n//host",
        ] {
            assert!(endpoint_from_file(bad).is_none());
        }
        let page = r#"{"id":"A","webSocketDebuggerUrl":"ws://127.0.0.1:9222/devtools/page/A"}"#;
        assert!(parse_single_cdp_page_json(page, 60314).is_err());
        assert!(parse_single_cdp_page_json(&page.replace("page/A", "page/B"), 9222).is_err());
    }

    #[test]
    fn builds_headless_new_args_with_persistent_profile_and_port() {
        let dir = std::path::PathBuf::from("/tmp/cockpit-profile");
        let args = build_headless_chrome_args(9224, &dir, "localhost:5173");
        assert!(args.iter().any(|a| a == "--headless=new"));
        assert!(args.iter().any(|a| a == "--remote-debugging-port=9224"));
        assert!(
            args.iter()
                .any(|a| a == "--remote-debugging-address=127.0.0.1")
        );
        assert!(args.iter().any(|a| a.starts_with("--user-data-dir=")));
        assert_eq!(
            args.last().map(String::as_str),
            Some("http://localhost:5173")
        );
    }

    #[test]
    fn parses_single_new_tab_json_payload() {
        let raw = r#"{"id":"ABC123","title":"GitHub","url":"https://github.com","webSocketDebuggerUrl":"ws://127.0.0.1:9224/devtools/page/ABC123"}"#;
        let page = parse_single_cdp_page_json(raw, 9224).unwrap();
        assert_eq!(page.id, "ABC123");
        assert_eq!(page.title, "GitHub");
        assert_eq!(page.url, "https://github.com");
        assert_eq!(page.port, 9224);
    }

    #[test]
    fn sanitizes_new_tab_query_without_breaking_scheme() {
        assert_eq!(
            sanitize_cdp_new_tab_query("https://example.com/a b").unwrap(),
            "https://example.com/a%20b"
        );
        assert!(sanitize_cdp_new_tab_query("javascript:alert(1)").is_err());
    }
}
