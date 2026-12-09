//! Navegador interno embebido **solo para Linux** vía Chromium `--headless=new` + CDP.
//!
//! Este módulo se compila exclusivamente en Linux (`#[cfg(any(target_os = "linux", test))]`
//! en `lib.rs`): añade **0 bytes** y **0 dependencias extra** a los binarios de Windows y macOS
//! (que usan WebView2 y WKWebView nativos vía `wry`), y evita requerir `libwebkit2gtk-4.1` en Linux.
//!
//! Lanza una instancia silenciosa de Chrome/Chromium del sistema con `--headless=new` en el
//! puerto local dedicado `127.0.0.1:9224` y perfil persistente `<datos_cockpit>/browser-profile`,
//! sin abrir ninguna ventana externa, y se cierra automáticamente al salir de Cockpit.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use crate::cdp_browser::{CdpPageInfo, normalize_navigation_url, parse_cdp_pages_json};

/// Puerto CDP local exclusivo del navegador interno headless en Linux (no colisiona con `:9223` ni `:9222`).
pub const LINUX_EMBEDDED_CDP_PORT: u16 = 9224;

/// URL por defecto al iniciar el navegador interno en Linux sin destino explícito.
pub const DEFAULT_LINUX_BROWSER_URL: &str = "https://www.google.com";

static HEADLESS_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Carpeta persistente del perfil interno (cookies, sesiones y caché entre reinicios).
pub fn linux_browser_profile_dir() -> PathBuf {
    let base = crate::workspace_state::workspace_state_path()
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("browser-profile")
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
    Ok(CdpPageInfo {
        id: item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        title,
        url,
        ws_url: ws.to_string(),
        port,
    })
}

fn cdp_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(350))
        .timeout_read(Duration::from_millis(900))
        .build()
}

/// Lista las pestañas activas del navegador interno headless (`127.0.0.1:9224`).
pub fn list_linux_embedded_pages() -> Result<Vec<CdpPageInfo>, String> {
    let endpoint = format!("http://127.0.0.1:{LINUX_EMBEDDED_CDP_PORT}/json/list");
    let resp = cdp_http_agent()
        .get(&endpoint)
        .call()
        .map_err(|e| format!("Chromium headless no responde en :{LINUX_EMBEDDED_CDP_PORT} ({e})"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("No se pudo leer respuesta CDP en :{LINUX_EMBEDDED_CDP_PORT}: {e}"))?;
    let pages = parse_cdp_pages_json(&body, LINUX_EMBEDDED_CDP_PORT)?;
    if pages.is_empty() {
        return Err("Chromium headless está activo pero no tiene pestañas abiertas.".into());
    }
    Ok(pages)
}

/// Asegura que Chromium `--headless=new` esté corriendo en segundo plano en Linux y devuelve sus pestañas.
pub fn ensure_linux_embedded_pages(initial_url: &str) -> Result<Vec<CdpPageInfo>, String> {
    if let Ok(pages) = list_linux_embedded_pages()
        && !pages.is_empty()
    {
        return Ok(pages);
    }

    let chrome = crate::bridges::find_chrome_executable().ok_or_else(|| {
        "No se encontró Chrome/Chromium en este equipo Linux. Instala `chromium` o `google-chrome` para usar el navegador interno sin ventana externa.".to_string()
    })?;
    let profile_dir = linux_browser_profile_dir();
    std::fs::create_dir_all(&profile_dir)
        .map_err(|e| format!("No se pudo crear el perfil del navegador interno: {e}"))?;

    let args = build_headless_chrome_args(LINUX_EMBEDDED_CDP_PORT, &profile_dir, initial_url);
    let mut cmd = Command::new(&chrome);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = cmd.spawn().map_err(|e| {
        format!(
            "No se pudo iniciar Chromium headless ({}): {e}",
            chrome.display()
        )
    })?;

    if let Ok(mut guard) = HEADLESS_CHILD.lock() {
        if let Some(mut prev) = guard.take() {
            let _ = prev.kill();
            let _ = prev.wait();
        }
        *guard = Some(child);
    }

    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(150));
        if let Ok(pages) = list_linux_embedded_pages()
            && !pages.is_empty()
        {
            return Ok(pages);
        }
    }

    Err(format!(
        "Chromium headless inició ({}) pero no expuso CDP en 127.0.0.1:{LINUX_EMBEDDED_CDP_PORT} a tiempo.",
        chrome.display()
    ))
}

/// Abre una nueva pestaña dentro del Chromium headless de Linux (sin ventana externa).
pub fn open_linux_embedded_tab(url: &str) -> Result<CdpPageInfo, String> {
    let query = sanitize_cdp_new_tab_query(url)?;
    if list_linux_embedded_pages().is_err() {
        let pages = ensure_linux_embedded_pages(url)?;
        if let Some(first) = pages.into_iter().next() {
            return Ok(first);
        }
    }

    let endpoint = format!("http://127.0.0.1:{LINUX_EMBEDDED_CDP_PORT}/json/new?{query}");
    let agent = cdp_http_agent();
    let resp = match agent.put(&endpoint).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(405, _)) => agent
            .get(&endpoint)
            .call()
            .map_err(|e| format!("No se pudo abrir pestaña en Chromium headless: {e}"))?,
        Err(e) => {
            return Err(format!(
                "No se pudo abrir nueva pestaña en Chromium headless: {e}"
            ));
        }
    };
    let body = resp
        .into_string()
        .map_err(|e| format!("Error leyendo pestaña nueva CDP: {e}"))?;
    parse_single_cdp_page_json(&body, LINUX_EMBEDDED_CDP_PORT)
}

/// Cierra una pestaña por su `page_id` en el Chromium headless de Linux.
pub fn close_linux_embedded_tab(page_id: &str) -> Result<(), String> {
    let clean = page_id.trim();
    if clean.is_empty()
        || !clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("ID de pestaña CDP inválido.".into());
    }
    let endpoint = format!("http://127.0.0.1:{LINUX_EMBEDDED_CDP_PORT}/json/close/{clean}");
    cdp_http_agent()
        .get(&endpoint)
        .call()
        .map_err(|e| format!("No se pudo cerrar la pestaña CDP `{clean}`: {e}"))?;
    Ok(())
}

/// Detiene limpiamente el proceso hijo Chromium headless de Linux al cerrar Cockpit.
pub fn stop_linux_embedded_browser() {
    if let Ok(mut guard) = HEADLESS_CHILD.lock()
        && let Some(mut child) = guard.take()
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_headless_new_args_with_persistent_profile_and_port() {
        let dir = PathBuf::from("/tmp/cockpit-profile");
        let args = build_headless_chrome_args(9224, &dir, "localhost:5173");
        assert!(args.iter().any(|a| a == "--headless=new"));
        assert!(args.iter().any(|a| a == "--remote-debugging-port=9224"));
        assert!(args.iter().any(|a| a == "--remote-debugging-address=127.0.0.1"));
        assert!(args.iter().any(|a| a.starts_with("--user-data-dir=")));
        assert_eq!(args.last().map(String::as_str), Some("http://localhost:5173"));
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
