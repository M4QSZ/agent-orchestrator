//! Cliente Chrome DevTools Protocol (CDP) en Rust puro para el **Navegador Embebido GPUI**
//! sin `HWND` airspace ni binario Chromium extra (`0 MB` en release).
//!
//! Conecta vía WebSocket (`tokio-tungstenite`) a Chrome Trabajo (`127.0.0.1:9223`,
//! perfil persistente con sesiones reales de Google/Canva/GitHub) o al Chrome remoto del usuario
//! (`127.0.0.1:9222`), transmite frames JPEG vía `Page.startScreencast` y reenvía navegación,
//! clicks, scroll y texto vía `Input.dispatchMouseEvent` / `Input.insertText` / `Page.navigate`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::bridges::CHROME_WORK_CDP_PORT;

/// URL por defecto cuando no se especifica destino o se intenta navegar a `about:blank`/`about:html`.
pub const DEFAULT_BROWSER_URL: &str = "https://www.google.com";

/// Resultado de detección de reto anti-bot / Cloudflare / verificación humana.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HumanVerificationHandoff {
    pub detected: bool,
    pub reason: String,
    pub domain: String,
    pub recommend_canva_mcp: bool,
    pub user_message: String,
}

/// Devuelve `true` si la URL está vacía o corresponde a una pestaña en blanco / placeholder
/// (`about:blank`, `about:html`, `about:srcdoc`, `chrome://newtab`, etc.).
pub fn is_blank_or_placeholder_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.is_empty()
        || low == "about:blank"
        || low == "about:html"
        || low == "about:srcdoc"
        || low.starts_with("about:")
        || low.starts_with("chrome://newtab")
        || low.starts_with("chrome://new-tab-page")
        || low.starts_with("edge://newtab")
}

/// Normaliza una URL introducida por el usuario y garantiza un destino HTTP(S) real
/// (jamás `about:blank` ni `about:html`), recurriendo a `DEFAULT_BROWSER_URL` si viene vacía.
pub fn normalize_navigation_url_or_default(raw: Option<&str>) -> String {
    raw.and_then(|u| normalize_navigation_url(u).ok())
        .unwrap_or_else(|| DEFAULT_BROWSER_URL.to_string())
}

/// Indica si el dominio es un sitio interactivo o protegido por Cloudflare/login
/// donde siempre se debe usar Chrome real visible (jamás `--headless`).
pub fn is_cloudflare_or_interactive_domain(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    [
        "canva.com",
        "canva.cn",
        "cloudflare.com",
        "challenges.cloudflare.com",
        "accounts.google.com",
        "drive.google.com",
        "mail.google.com",
        "docs.google.com",
        "colab.research.google.com",
        "chatgpt.com",
        "openai.com",
        "claude.ai",
        "leonardo.ai",
        "elevenlabs.io",
        "github.com",
    ]
    .iter()
    .any(|d| low.contains(d))
}

/// Construye argumentos para lanzar Chrome real e interactivo con perfil persistente y URL inicial válida.
/// Jamás usa `--headless` ni flags de automatización que rompen sesiones normales (`--disable-blink-features`).
pub fn build_interactive_chrome_args(
    port: u16,
    profile_dir: &std::path::Path,
    initial_url: Option<&str>,
) -> Vec<String> {
    let target_url = normalize_navigation_url_or_default(initial_url);
    vec![
        format!("--remote-debugging-port={port}"),
        "--remote-debugging-address=127.0.0.1".to_string(),
        format!("--user-data-dir={}", profile_dir.display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
        "--new-window".to_string(),
        target_url,
    ]
}

fn extract_host_domain(url: &str) -> String {
    url.trim()
        .parse::<hyper::Uri>()
        .ok()
        .and_then(|u| u.host().map(|h| h.to_ascii_lowercase()))
        .unwrap_or_default()
}

/// Detecta si una página muestra un reto de Cloudflare, Turnstile, CAPTCHA o verificación humana.
/// Nunca intenta evadirlo: devuelve un handoff claro para que el usuario complete la verificación
/// directamente en la ventana visible de Chrome (y recomienda Canva MCP cuando aplica).
pub fn detect_human_verification_challenge(
    url: &str,
    title: &str,
    body_excerpt: &str,
) -> Option<HumanVerificationHandoff> {
    let url_low = url.trim().to_ascii_lowercase();
    let title_low = title.trim().to_ascii_lowercase();
    let body_low = body_excerpt.trim().to_ascii_lowercase();
    let combined = format!("{title_low}\n{body_low}");

    let reason = if url_low.contains("challenges.cloudflare.com")
        || url_low.contains("/cdn-cgi/challenge-platform")
        || combined.contains("cf-turnstile")
        || combined.contains("checking your browser")
        || (combined.contains("cloudflare")
            && (combined.contains("ray id")
                || combined.contains("verify")
                || combined.contains("human")
                || combined.contains("attention required")
                || combined.contains("just a moment")))
        || title_low.contains("just a moment")
        || title_low.contains("attention required")
    {
        "Cloudflare human verification challenge"
    } else if combined.contains("verify you are human")
        || combined.contains("verificando que eres humano")
        || combined.contains("verifica que eres humano")
        || combined.contains("confirm you are human")
        || combined.contains("are you a robot")
        || combined.contains("recaptcha")
        || combined.contains("hcaptcha")
        || combined.contains("captcha")
        || combined.contains("ddos-guard")
    {
        "Anti-bot / CAPTCHA human verification challenge"
    } else {
        return None;
    };

    let domain = extract_host_domain(url);
    let recommend_canva_mcp = domain.contains("canva.")
        || url_low.contains("canva.com")
        || title_low.contains("canva")
        || body_low.contains("canva");
    let mut user_message = format!(
        "Human verification ({reason}) detected{}. Please complete the verification directly in the visible Chrome window, then tell the assistant to continue.",
        if domain.is_empty() {
            String::new()
        } else {
            format!(" on `{domain}`")
        }
    );
    if recommend_canva_mcp {
        user_message.push_str(
            " Tip: For Canva tasks, use the official Canva MCP bridge (`canva` / `cockpit_canva_studio`) instead of browser automation.",
        );
    }
    Some(HumanVerificationHandoff {
        detected: true,
        reason: reason.to_string(),
        domain,
        recommend_canva_mcp,
        user_message,
    })
}

/// Trae al frente la ventana visible de Google Chrome (best-effort multiplataforma)
/// para que el usuario pueda completar login o verificación humana directamente.
pub fn bring_chrome_window_to_foreground() {
    if cfg!(test) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("osascript")
            .args(["-e", r#"tell application "Google Chrome" to activate"#])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("wmctrl")
            .args(["-a", "Chrome"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$ws = New-Object -ComObject WScript.Shell; $null = $ws.AppActivate('Chrome')",
            ])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Navega explícitamente una pestaña CDP local mediante `Page.navigate` y espera confirmación
/// de que la navegación inició correctamente (evita quedar atascado en `about:blank`/`about:html`).
pub fn navigate_cdp_page_blocking(ws_url: &str, url: &str) -> Result<String, String> {
    if !is_local_cdp_ws_url(ws_url) {
        return Err("Solo se permiten conexiones WebSocket CDP locales.".into());
    }
    let normalized = normalize_navigation_url(url)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("No se pudo crear runtime Tokio para navegación CDP: {e}"))?;
    rt.block_on(async {
        let (ws_stream, _) = tokio::time::timeout(
            Duration::from_secs(4),
            tokio_tungstenite::connect_async(ws_url),
        )
        .await
        .map_err(|_| "Timeout conectando a WebSocket CDP para navegar.".to_string())?
        .map_err(|e| format!("Error conectando a WebSocket CDP: {e}"))?;
        let (mut ws_tx, mut ws_rx) = ws_stream.split();
        let mut next_id = 0u64;
        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Page.enable", json!({})).await;
        send_cdp_method(
            &mut ws_tx,
            &mut next_id,
            "Page.navigate",
            json!({ "url": normalized }),
        )
        .await?;
        let nav_id = next_id;
        let _ = tokio::time::timeout(Duration::from_secs(4), async {
            while let Some(Ok(Message::Text(txt))) = ws_rx.next().await {
                if let Ok(val) = serde_json::from_str::<Value>(txt.as_str()) {
                    if val["id"].as_u64() == Some(nav_id) {
                        if let Some(err_txt) = val["result"]["errorText"].as_str()
                            && !err_txt.is_empty()
                        {
                            return Err(format!("Error navegando a `{normalized}`: {err_txt}"));
                        }
                        break;
                    }
                }
            }
            Ok::<(), String>(())
        })
        .await;
        Ok(normalized)
    })
}

/// Pestaña/página descubierta en un Chrome con puerto CDP local.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CdpPageInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub ws_url: String,
    pub port: u16,
}

/// Estado observable más reciente del stream CDP para pintar en GPUI sin bloquear.
#[derive(Debug, Clone)]
pub struct CdpFrameSnapshot {
    pub frame_seq: u64,
    pub jpeg_bytes: Vec<u8>,
    pub device_width: f64,
    pub device_height: f64,
    pub current_url: String,
    pub page_title: String,
    pub connected: bool,
    pub status: String,
    pub error: Option<String>,
}

impl Default for CdpFrameSnapshot {
    fn default() -> Self {
        Self {
            frame_seq: 0,
            jpeg_bytes: Vec::new(),
            device_width: 1120.0,
            device_height: 700.0,
            current_url: String::new(),
            page_title: String::new(),
            connected: false,
            status: "Desconectado".into(),
            error: None,
        }
    }
}

/// Comandos interactivos enviados desde el panel GPUI hacia Chrome vía CDP.
#[derive(Debug, Clone)]
pub enum CdpCommand {
    Inspect(crate::browser_snapshot::Request),
    EvalJs(String),
    Navigate(String),
    Back,
    Forward,
    Reload,
    MouseClick {
        x: f64,
        y: f64,
        button: &'static str,
    },
    Scroll {
        x: f64,
        y: f64,
        delta_x: f64,
        delta_y: f64,
    },
    InsertText(String),
    KeyEnter,
    KeyBackspace,
    Stop,
}

/// Normaliza una URL introducida por el usuario para `Page.navigate`.
/// Rechaza explícitamente placeholders en blanco (`about:blank`, `about:html`) y esquemas inseguros.
pub fn normalize_navigation_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL vacía.".into());
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("La URL contiene caracteres de control inválidos.".into());
    }
    if is_blank_or_placeholder_url(trimmed) {
        return Err(
            "No se permite abrir una pestaña en blanco (`about:blank` / `about:html`); indica una URL http(s) válida."
                .into(),
        );
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(trimmed.to_string());
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("javascript:") || low.starts_with("file:") || low.starts_with("chrome:") {
        return Err("Esquema de URL no permitido en el navegador embebido.".into());
    }
    if trimmed.starts_with("localhost")
        || trimmed.starts_with("127.0.0.1")
        || trimmed.starts_with("[::1]")
    {
        Ok(format!("http://{trimmed}"))
    } else if trimmed.contains('.') && !trimmed.contains(' ') {
        Ok(format!("https://{trimmed}"))
    } else {
        let encoded = trimmed.replace(' ', "+");
        Ok(format!("https://www.google.com/search?q={encoded}"))
    }
}

/// Valida estrictamente que una URL WebSocket CDP apunte únicamente a loopback local
/// (`127.0.0.1`, `localhost` o `[::1]`) sin userinfo (`@`) ni confusión de prefijo.
pub fn is_local_cdp_ws_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.contains('@')
        || trimmed.contains('\\')
    {
        return false;
    }
    let Ok(uri) = trimmed.parse::<hyper::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("ws") {
        return false;
    }
    let Some(auth) = uri.authority() else {
        return false;
    };
    if auth.as_str().contains('@') {
        return false;
    }
    if auth.port_u16().filter(|&p| p > 0).is_none() {
        return false;
    }
    matches!(
        auth.host().to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "::1"
    )
}

/// Parsea el JSON de `http://127.0.0.1:{port}/json/list` en pestañas `type == "page"`.
pub fn parse_cdp_pages_json(raw: &str, port: u16) -> Result<Vec<CdpPageInfo>, String> {
    let arr: Vec<Value> =
        serde_json::from_str(raw).map_err(|e| format!("JSON CDP inválido en :{port}: {e}"))?;
    let mut pages = Vec::new();
    for item in arr {
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
        if kind != "page" {
            continue;
        }
        let ws = item
            .get("webSocketDebuggerUrl")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if ws.is_empty() || !is_local_cdp_ws_url(ws) {
            continue;
        }
        let url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if url.starts_with("devtools://") || url.starts_with("chrome-extension://") {
            continue;
        }
        pages.push(CdpPageInfo {
            id: item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            title: item
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&url)
                .to_string(),
            url,
            ws_url: ws.to_string(),
            port,
        });
    }
    Ok(pages)
}

/// Lista las pestañas disponibles en Chrome Trabajo (`:9223`) o Chrome remoto (`:9222`).
pub fn list_cdp_pages() -> Result<Vec<CdpPageInfo>, String> {
    let ports = [CHROME_WORK_CDP_PORT, 9222];
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(450))
        .timeout_read(Duration::from_millis(900))
        .build();
    let mut last_err = String::new();
    for port in ports {
        let endpoint = format!("{}/json/list", crate::http_client::loopback_origin(port));
        match agent.get(&endpoint).call() {
            Ok(resp) => {
                if let Ok(body) = resp.into_string()
                    && let Ok(pages) = parse_cdp_pages_json(&body, port)
                    && !pages.is_empty()
                {
                    return Ok(pages);
                }
            }
            Err(e) => {
                last_err = format!(":{port} ({e})");
            }
        }
    }
    Err(format!(
        "No hay pestañas Chrome CDP abiertas en :9223 ni :9222 ({last_err}). Pulsa «Abrir Chrome» para iniciar Chrome Trabajo."
    ))
}

/// Asegura que Chrome Trabajo (`:9223`) esté abierto y devuelve la lista de pestañas disponibles.
pub fn ensure_work_chrome_pages() -> Result<Vec<CdpPageInfo>, String> {
    ensure_work_chrome_pages_at(None)
}

/// Asegura que Chrome Trabajo (`:9223`) esté abierto en una URL inicial válida (nunca atascado en `about:blank`/`about:html`),
/// esperando target readiness con reintentos y navegando vía CDP si la pestaña inicial quedó en blanco.
pub fn ensure_work_chrome_pages_at(initial_url: Option<&str>) -> Result<Vec<CdpPageInfo>, String> {
    let desired_url = initial_url.and_then(|u| normalize_navigation_url(u).ok());
    if let Ok(mut pages) = list_cdp_pages()
        && !pages.is_empty()
    {
        if let Some(ref target) = desired_url
            && pages.iter().all(|p| is_blank_or_placeholder_url(&p.url))
            && let Some(first) = pages.first_mut()
            && navigate_cdp_page_blocking(&first.ws_url, target).is_ok()
        {
            first.url = target.clone();
        }
        return Ok(pages);
    }
    crate::bridges::launch_chrome_work_profile_with_url(desired_url.as_deref())?;
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(mut pages) = list_cdp_pages()
            && !pages.is_empty()
        {
            if let Some(ref target) = desired_url
                && pages.iter().all(|p| is_blank_or_placeholder_url(&p.url))
                && let Some(first) = pages.first_mut()
                && navigate_cdp_page_blocking(&first.ws_url, target).is_ok()
            {
                first.url = target.clone();
            }
            return Ok(pages);
        }
    }
    Err("Chrome Trabajo se lanzó pero no expuso pestañas CDP a tiempo en :9223.".into())
}

/// Convierte una posición relativa `(nx, ny)` en `0.0..=1.0` dentro del canvas GPUI
/// a coordenadas exactas del viewport de Chrome.
pub fn map_canvas_to_viewport(nx: f64, ny: f64, device_w: f64, device_h: f64) -> (f64, f64) {
    let x = (nx.clamp(0.0, 1.0) * device_w.max(1.0)).round();
    let y = (ny.clamp(0.0, 1.0) * device_h.max(1.0)).round();
    (x, y)
}

/// Sesión interactiva de screencast CDP corriendo en hilo dedicado (0 bloqueo en GPUI).
pub struct CdpScreencastSession {
    cmd_tx: flume::Sender<CdpCommand>,
    frames: flume::Receiver<()>,
    state: Arc<Mutex<CdpFrameSnapshot>>,
    alive: Arc<AtomicBool>,
    page: CdpPageInfo,
}

impl CdpScreencastSession {
    pub fn connect(page: CdpPageInfo) -> Result<Self, String> {
        if !is_local_cdp_ws_url(&page.ws_url) {
            return Err("Solo se permiten conexiones WebSocket CDP locales (127.0.0.1 / localhost / [::1]).".into());
        }
        let (notify, frames) = flume::bounded(1);
        let (cmd_tx, cmd_rx) = flume::unbounded::<CdpCommand>();
        let state = Arc::new(Mutex::new(CdpFrameSnapshot {
            current_url: page.url.clone(),
            page_title: page.title.clone(),
            status: format!("Conectando a Chrome :{}…", page.port),
            ..Default::default()
        }));
        let alive = Arc::new(AtomicBool::new(true));

        let st_bg = Arc::clone(&state);
        let alive_bg = Arc::clone(&alive);
        let ws_url = page.ws_url.clone();
        let port = page.port;

        std::thread::Builder::new()
            .name("cockpit-cdp-screencast".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    if let Ok(mut g) = st_bg.lock() {
                        g.error = Some("No se pudo iniciar runtime Tokio para CDP.".into());
                        g.status = "Error".into();
                    }
                    alive_bg.store(false, Ordering::Relaxed);
                    return;
                };
                rt.block_on(run_cdp_loop(ws_url, port, cmd_rx, st_bg, alive_bg, notify));
            })
            .map_err(|e| format!("No se pudo lanzar hilo CDP: {e}"))?;

        Ok(Self {
            cmd_tx,
            frames,
            state,
            alive,
            page,
        })
    }

    pub fn frames(&self) -> flume::Receiver<()> {
        self.frames.clone()
    }

    pub fn page(&self) -> &CdpPageInfo {
        &self.page
    }

    pub fn snapshot(&self) -> CdpFrameSnapshot {
        self.state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Mouse input and layout only need geometry, URLs and status.
    pub fn metadata(&self) -> CdpFrameSnapshot {
        self.state.lock().map(|g| CdpFrameSnapshot {
            frame_seq: g.frame_seq,
            device_width: g.device_width,
            device_height: g.device_height,
            current_url: g.current_url.clone(),
            page_title: g.page_title.clone(),
            connected: g.connected,
            status: g.status.clone(),
            error: g.error.clone(),
            jpeg_bytes: Vec::new(),
        }).unwrap_or_default()
    }

    pub fn frame_seq(&self) -> u64 {
        self.state
            .lock()
            .map(|g| g.frame_seq)
            .unwrap_or(0)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn send(&self, cmd: CdpCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn stop(&self) {
        self.alive.store(false, Ordering::Relaxed);
        let _ = self.cmd_tx.send(CdpCommand::Stop);
    }
}

impl Drop for CdpScreencastSession {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn send_cdp_method<S>(
    ws_tx: &mut S,
    next_id: &mut u64,
    method: &str,
    params: Value,
) -> Result<(), String>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    *next_id += 1;
    let msg = json!({
        "id": *next_id,
        "method": method,
        "params": params,
    });
    ws_tx
        .send(Message::Text(msg.to_string().into()))
        .await
        .map_err(|e| format!("Error enviando `{method}`: {e}"))
}

async fn run_cdp_loop(
    ws_url: String,
    port: u16,
    cmd_rx: flume::Receiver<CdpCommand>,
    state: Arc<Mutex<CdpFrameSnapshot>>,
    alive: Arc<AtomicBool>,
    notify: flume::Sender<()>,
) {
    let conn = tokio::time::timeout(
        Duration::from_secs(5),
        tokio_tungstenite::connect_async(&ws_url),
    )
    .await;
    let Ok(Ok((ws_stream, _))) = conn else {
        if let Ok(mut g) = state.lock() {
            g.connected = false;
            g.status = "Sin conexión CDP".into();
            g.error = Some(format!(
                "No se pudo abrir WebSocket CDP en :{port}. Verifica que Chrome Trabajo siga abierto."
            ));
        }
        alive.store(false, Ordering::Relaxed);
        return;
    };

    let (mut ws_tx, mut ws_rx) = ws_stream.split();
    let mut next_id = 0u64;

    // Mantener comportamiento seguro por defecto de Chrome para descargas (sin auto-descarga silenciosa).
    let _ = send_cdp_method(
        &mut ws_tx,
        &mut next_id,
        "Browser.setDownloadBehavior",
        json!({
            "behavior": "default",
            "eventsEnabled": false
        }),
    )
    .await;

    let init_ok = send_cdp_method(&mut ws_tx, &mut next_id, "Page.enable", json!({}))
        .await
        .is_ok()
        && send_cdp_method(
            &mut ws_tx,
            &mut next_id,
            "Page.startScreencast",
            json!({
                "format": "jpeg",
                "quality": 72,
                "maxWidth": 1120,
                "maxHeight": 720,
                "everyNthFrame": 1
            }),
        )
        .await
        .is_ok();

    if !init_ok {
        if let Ok(mut g) = state.lock() {
            g.connected = false;
            g.error = Some("Chrome rechazó Page.startScreencast.".into());
        }
        alive.store(false, Ordering::Relaxed);
        return;
    }

    if let Ok(mut g) = state.lock() {
        g.connected = true;
        g.status = format!("En vivo · Chrome :{port} (CDP)");
        g.error = None;
    }

    let mut inspection = None;
    while alive.load(Ordering::Relaxed) {
        tokio::select! {
            cmd_res = cmd_rx.recv_async() => {
                match cmd_res {
                    Ok(CdpCommand::Stop) | Err(_) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Page.stopScreencast", json!({})).await;
                        break;
                    }
                    Ok(CdpCommand::EvalJs(expr)) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({
                            "expression": expr,
                            "returnByValue": true
                        })).await;
                    }
                    Ok(CdpCommand::Inspect(request)) => {
                        use crate::browser_snapshot::{
                            BrowserCommand, CLEAR_OVERLAYS_JS, build_click_script,
                            build_extract_markdown_script, build_inspect_script,
                            build_scroll_script, build_type_script,
                        };
                        match request.command().clone() {
                            BrowserCommand::Navigate { url } => {
                                match send_cdp_method(&mut ws_tx, &mut next_id, "Page.navigate", json!({ "url": url })).await {
                                    Ok(()) => {
                                        if let Ok(mut g) = state.lock() {
                                            g.current_url = url.clone();
                                            g.error = None;
                                        }
                                        request.reply(&json!({ "ok": true, "url": url }).to_string());
                                    }
                                    Err(e) => {
                                        request.reply(&json!({ "ok": false, "error": e }).to_string());
                                    }
                                }
                            }
                            BrowserCommand::Back => {
                                let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({ "expression": "history.back()" })).await;
                                request.reply(&json!({ "ok": true, "action": "back" }).to_string());
                            }
                            BrowserCommand::Forward => {
                                let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({ "expression": "history.forward()" })).await;
                                request.reply(&json!({ "ok": true, "action": "forward" }).to_string());
                            }
                            BrowserCommand::Reload => {
                                let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Page.reload", json!({})).await;
                                request.reply(&json!({ "ok": true, "action": "reload" }).to_string());
                            }
                            cmd => {
                                let expr = match cmd {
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
                                if send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({
                                    "expression": expr,
                                    "returnByValue": true
                                })).await.is_ok() {
                                    inspection = Some((next_id, request));
                                }
                            }
                        }
                    }
                    Ok(CdpCommand::Navigate(raw)) => {
                        match normalize_navigation_url(&raw) {
                            Ok(url) => {
                                let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Page.navigate", json!({ "url": url })).await;
                                if let Ok(mut g) = state.lock() {
                                    g.current_url = url;
                                    g.error = None;
                                }
                            }
                            Err(e) => {
                                if let Ok(mut g) = state.lock() {
                                    g.error = Some(e);
                                }
                            }
                        }
                    }
                    Ok(CdpCommand::Back) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({ "expression": "history.back()" })).await;
                    }
                    Ok(CdpCommand::Forward) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({ "expression": "history.forward()" })).await;
                    }
                    Ok(CdpCommand::Reload) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Page.reload", json!({})).await;
                    }
                    Ok(CdpCommand::MouseClick { x, y, button }) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchMouseEvent", json!({
                            "type": "mouseMoved", "x": x, "y": y, "button": "none", "clickCount": 0
                        })).await;
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchMouseEvent", json!({
                            "type": "mousePressed", "x": x, "y": y, "button": button, "clickCount": 1
                        })).await;
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchMouseEvent", json!({
                            "type": "mouseReleased", "x": x, "y": y, "button": button, "clickCount": 1
                        })).await;
                    }
                    Ok(CdpCommand::Scroll { x, y, delta_x, delta_y }) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchMouseEvent", json!({
                            "type": "mouseWheel",
                            "x": x,
                            "y": y,
                            "deltaX": delta_x,
                            "deltaY": delta_y
                        })).await;
                    }
                    Ok(CdpCommand::InsertText(text)) => {
                        if !text.is_empty() {
                            let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.insertText", json!({ "text": text })).await;
                        }
                    }
                    Ok(CdpCommand::KeyEnter) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchKeyEvent", json!({
                            "type": "rawKeyDown", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13, "text": "\r"
                        })).await;
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchKeyEvent", json!({
                            "type": "keyUp", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13
                        })).await;
                    }
                    Ok(CdpCommand::KeyBackspace) => {
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchKeyEvent", json!({
                            "type": "rawKeyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8
                        })).await;
                        let _ = send_cdp_method(&mut ws_tx, &mut next_id, "Input.dispatchKeyEvent", json!({
                            "type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8
                        })).await;
                    }
                }
            }
            ws_item = ws_rx.next() => {
                match ws_item {
                    Some(Ok(Message::Text(txt))) => {
                        let Ok(val) = serde_json::from_str::<Value>(txt.as_str()) else {
                            continue;
                        };
                        if inspection.as_ref().is_some_and(|(id, _)| val["id"].as_u64() == Some(*id))
                            && let Some((_, request)) = inspection.take()
                        {
                            let raw_reply = match val["result"]["result"]["value"].as_str() {
                                Some(s) => s.to_string(),
                                None => val["result"]["result"]["value"].to_string(),
                            };
                            request.reply(&raw_reply);
                            continue;
                        }
                        let method = val.get("method").and_then(Value::as_str).unwrap_or("");
                        if method == "Page.screencastFrame" {
                            let params = val.get("params").unwrap_or(&Value::Null);
                            if let Some(sid) = params.get("sessionId").and_then(Value::as_u64) {
                                let _ = send_cdp_method(
                                    &mut ws_tx,
                                    &mut next_id,
                                    "Page.screencastFrameAck",
                                    json!({ "sessionId": sid }),
                                )
                                .await;
                            }
                            if let Some(b64) = params.get("data").and_then(Value::as_str)
                                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
                            {
                                let meta = params.get("metadata");
                                let dw = meta
                                    .and_then(|m| m.get("deviceWidth"))
                                    .and_then(Value::as_f64)
                                    .filter(|v| *v > 10.0);
                                let dh = meta
                                    .and_then(|m| m.get("deviceHeight"))
                                    .and_then(Value::as_f64)
                                    .filter(|v| *v > 10.0);
                                if let Ok(mut g) = state.lock() {
                                    g.frame_seq = g.frame_seq.saturating_add(1);
                                    g.jpeg_bytes = bytes;
                                    if let Some(w) = dw { g.device_width = w; }
                                    if let Some(h) = dh { g.device_height = h; }
                                    let _ = notify.try_send(());
                                }
                            }
                        } else if method == "Page.frameNavigated"
                            && let Some(url) = val
                                .get("params")
                                .and_then(|p| p.get("frame"))
                                .and_then(|f| {
                                    // Solo frame principal (sin parentId)
                                    if f.get("parentId").is_none() {
                                        f.get("url").and_then(Value::as_str)
                                    } else {
                                        None
                                    }
                                })
                            && let Ok(mut g) = state.lock()
                        {
                            g.current_url = url.to_string();
                            if let Some(handoff) =
                                detect_human_verification_challenge(url, &g.page_title, "")
                            {
                                g.status = handoff.user_message;
                                bring_chrome_window_to_foreground();
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                        break;
                    }
                    _ => {}
                }
            }
        }
    }

    if let Ok(mut g) = state.lock() {
        g.connected = false;
        g.status = "Sesión CDP cerrada".into();
    }
    alive.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_blocks_unsafe_schemes() {
        assert_eq!(
            normalize_navigation_url("localhost:3000/app").unwrap(),
            "http://localhost:3000/app"
        );
        assert_eq!(
            normalize_navigation_url("github.com/openai").unwrap(),
            "https://github.com/openai"
        );
        assert_eq!(
            normalize_navigation_url("https://canva.com").unwrap(),
            "https://canva.com"
        );
        assert_eq!(
            normalize_navigation_url("rust gpui docs").unwrap(),
            "https://www.google.com/search?q=rust+gpui+docs"
        );
        assert!(normalize_navigation_url("javascript:alert(1)").is_err());
        assert!(normalize_navigation_url("file:///C:/Windows").is_err());
    }

    #[test]
    fn parses_cdp_json_list_filtering_pages_only() {
        let raw = r#"[
            {"id":"1","type":"page","title":"Canva","url":"https://www.canva.com","webSocketDebuggerUrl":"ws://127.0.0.1:9223/devtools/page/1"},
            {"id":"2","type":"service_worker","title":"SW","url":"https://www.canva.com/sw.js","webSocketDebuggerUrl":"ws://127.0.0.1:9223/devtools/page/2"},
            {"id":"3","type":"page","title":"DevTools","url":"devtools://devtools/bundled/inspector.html","webSocketDebuggerUrl":"ws://127.0.0.1:9223/devtools/page/3"}
        ]"#;
        let pages = parse_cdp_pages_json(raw, 9223).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].title, "Canva");
        assert_eq!(pages[0].port, 9223);
    }

    #[test]
    fn maps_canvas_coordinates_clamped_to_viewport() {
        assert_eq!(map_canvas_to_viewport(0.5, 0.25, 1200.0, 800.0), (600.0, 200.0));
        assert_eq!(map_canvas_to_viewport(-0.2, 1.5, 1000.0, 500.0), (0.0, 500.0));
    }

    #[test]
    fn local_cdp_ws_url_blocks_userinfo_and_host_prefix_bypasses() {
        assert!(is_local_cdp_ws_url("ws://127.0.0.1:9223/devtools/page/1"));
        assert!(is_local_cdp_ws_url("ws://localhost:9222/devtools/page/2"));
        assert!(is_local_cdp_ws_url("ws://[::1]:9223/devtools/page/3"));
        assert!(!is_local_cdp_ws_url("ws://127.0.0.1:9223@attacker.example/devtools/page/1"));
        assert!(!is_local_cdp_ws_url("ws://localhost.attacker.example:9223/devtools/page/1"));
        assert!(!is_local_cdp_ws_url("wss://127.0.0.1:9223/devtools/page/1"));
        assert!(!is_local_cdp_ws_url("ws://192.168.1.5:9223/devtools/page/1"));
    }

    #[test]
    fn url_normalization_rejects_blank_placeholders_and_interactive_args_stay_visible() {
        assert!(is_blank_or_placeholder_url(""));
        assert!(is_blank_or_placeholder_url("about:blank"));
        assert!(is_blank_or_placeholder_url("about:html"));
        assert!(is_blank_or_placeholder_url("chrome://newtab/"));
        assert!(!is_blank_or_placeholder_url("https://www.canva.com"));

        assert!(normalize_navigation_url("about:blank").is_err());
        assert!(normalize_navigation_url("about:html").is_err());
        assert_eq!(
            normalize_navigation_url_or_default(Some("about:blank")),
            DEFAULT_BROWSER_URL
        );
        assert_eq!(
            normalize_navigation_url_or_default(Some("about:html")),
            DEFAULT_BROWSER_URL
        );
        assert_eq!(
            normalize_navigation_url_or_default(Some("canva.com/design")),
            "https://canva.com/design"
        );

        let dir = std::path::Path::new("/tmp/cockpit-chat-profile");
        let args = build_interactive_chrome_args(9225, dir, Some("canva.com"));
        assert!(!args.iter().any(|a| a.contains("--headless")));
        assert!(!args.iter().any(|a| a.contains("--disable-blink-features")));
        assert!(!args.iter().any(|a| a.contains("--enable-automation")));
        assert!(args.iter().any(|a| a == "--remote-debugging-port=9225"));
        assert!(args.iter().any(|a| a.starts_with("--user-data-dir=")));
        assert_eq!(args.last().map(String::as_str), Some("https://canva.com"));
        assert!(is_cloudflare_or_interactive_domain("https://www.canva.com/projects"));
    }

    #[test]
    fn cloudflare_detection_returns_visible_window_handoff_and_canva_mcp_tip() {
        let handoff = detect_human_verification_challenge(
            "https://www.canva.com/design/abc",
            "Just a moment...",
            "Checking your browser before accessing canva.com. Ray ID: 998877",
        )
        .expect("should detect Cloudflare challenge");
        assert!(handoff.detected);
        assert!(handoff.recommend_canva_mcp);
        assert!(handoff.user_message.contains("visible Chrome window"));
        assert!(handoff.user_message.contains("Canva MCP"));

        let generic = detect_human_verification_challenge(
            "https://example.org/login",
            "Security Check",
            "Please verify you are human to continue.",
        )
        .expect("should detect generic human verification");
        assert!(generic.detected);
        assert!(!generic.recommend_canva_mcp);
        assert!(generic.user_message.contains("visible Chrome window"));

        assert!(
            detect_human_verification_challenge(
                "https://github.com/rust-lang/rust",
                "GitHub - rust-lang/rust",
                "Empowering everyone to build reliable and efficient software."
            )
            .is_none()
        );
    }
}
