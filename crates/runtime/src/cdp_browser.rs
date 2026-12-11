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
pub fn normalize_navigation_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL vacía.".into());
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("La URL contiene caracteres de control inválidos.".into());
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("about:")
    {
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
        let endpoint = format!("http://127.0.0.1:{port}/json/list");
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
    if let Ok(pages) = list_cdp_pages()
        && !pages.is_empty()
    {
        return Ok(pages);
    }
    crate::bridges::launch_chrome_work_profile()?;
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(pages) = list_cdp_pages()
            && !pages.is_empty()
        {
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
                    Ok(CdpCommand::Inspect(request)) => {
                        if send_cdp_method(&mut ws_tx, &mut next_id, "Runtime.evaluate", json!({
                            "expression": crate::browser_snapshot::READ_VISIBLE,
                            "returnByValue": true
                        })).await.is_ok() {
                            inspection = Some((next_id, request));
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
                            request.reply(&val["result"]["result"]["value"].to_string());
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
}
