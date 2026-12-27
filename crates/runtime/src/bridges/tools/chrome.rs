use super::*;

/// Puerto local fijo del perfil dedicado de trabajo Chrome (solo loopback `127.0.0.1`).
/// Usa `9223` en lugar del `9222` por defecto de `chrome://inspect/#remote-debugging`
/// (Chrome 144+) para evitar colisiones y falsos positivos HTTP 404 con el Chrome personal.
pub const CHROME_WORK_CDP_PORT: u16 = 9223;
pub(in crate::bridges) const CHROME_PRIMARY_CDP_PORT: u16 = 9222;

/// Carpeta persistente dedicada de Chrome para sesiones de trabajo (sin popups de `--autoConnect`,
/// separada del perfil personal del usuario y multiplataforma).
pub fn browser_work_profile_dir() -> PathBuf {
    crate::skills::app_data_dir().join("browser-work-profile")
}

/// Carpeta persistente aislada por chat para que cada chat mantenga cookies y sesión real sin colisiones.
pub fn browser_chat_profile_dir(chat_id: &str) -> PathBuf {
    let safe: String = chat_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if safe.is_empty() {
        return browser_work_profile_dir();
    }
    crate::skills::app_data_dir()
        .join("browser-chat-profiles")
        .join(safe)
}

/// Carpeta persistente dedicada para `@playwright/mcp` cuando Chrome Trabajo `:9223` no está abierto.
pub fn playwright_work_profile_dir() -> PathBuf {
    crate::skills::app_data_dir().join("playwright-work-profile")
}

/// Modo de conexión activo para los puentes de navegador (`chrome-devtools` y `playwright`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeAttachMode {
    /// Chrome Trabajo dedicado (`127.0.0.1:9223`, HTTP `/json/version` verificado, 0-popup, apto 4G).
    WorkCdp,
    /// Chrome principal con CDP HTTP verificado, incluso sin archivo DevToolsActivePort.
    PersonalCdp(u16),
    /// Chrome personal ya abierto del usuario con `chrome://inspect/#remote-debugging` activo
    /// (`DevToolsActivePort` válido + puerto loopback escuchando).
    PersonalAutoConnect(u16),
    /// Ningún Chrome debuggable activo: perfil persistente aislado de Cockpit.
    IsolatedProfile,
}

static CHROME_ATTACH_CACHE: std::sync::LazyLock<
    std::sync::Mutex<Option<(std::time::Instant, ChromeAttachMode)>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

fn invalidate_chrome_work_cdp_cache() {
    if let Ok(mut g) = CHROME_ATTACH_CACHE.lock() {
        *g = None;
    }
}

/// Carpeta `User Data` por defecto de Google Chrome estable en Windows, macOS o Linux.
pub(crate) fn default_chrome_user_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|base| base.join("Google").join("Chrome").join("User Data"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library").join("Application Support").join("Google").join("Chrome"))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let base = std::env::var_os("CHROME_USER_DATA_DIR").map(PathBuf::from).or_else(|| {
            let cfg = std::env::var_os("CHROME_CONFIG_HOME")
                .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
            Some(cfg.join("google-chrome"))
        })?;
        Some(base)
    }
}

/// Parsea `DevToolsActivePort` (`<puerto>\n/devtools/browser/<id>`).
pub(crate) fn parse_devtools_active_port(raw: &str) -> Option<(u16, String)> {
    let mut lines = raw.lines().map(str::trim).filter(|l| !l.is_empty());
    let port: u16 = lines.next()?.parse().ok()?;
    let ws_path = lines.next()?;
    if port == 0 || !valid_browser_ws_path(ws_path) {
        return None;
    }
    Some((port, ws_path.to_string()))
}

/// Verifica si un directorio de perfil Chrome tiene `DevToolsActivePort` válido y puerto loopback vivo.
pub(crate) fn personal_chrome_remote_debugging_port_from(user_data_dir: &std::path::Path) -> Option<u16> {
    let raw = std::fs::read_to_string(user_data_dir.join("DevToolsActivePort")).ok()?;
    let (port, _ws_path) = parse_devtools_active_port(&raw)?;
    let addr: std::net::SocketAddr = ([127, 0, 0, 1], port).into();
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(80))
        .ok()
        .map(|_| port)
}

/// Comprueba si el Chrome ya abierto del usuario expone `chrome://inspect/#remote-debugging`.
pub fn personal_chrome_remote_debugging_port() -> Option<u16> {
    let dir = default_chrome_user_data_dir()?;
    personal_chrome_remote_debugging_port_from(&dir)
}

fn valid_browser_ws_path(path: &str) -> bool {
    path.strip_prefix("/devtools/browser/").is_some_and(|id| {
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// El puerto debe devolver un endpoint de navegador en el mismo socket local.
/// Un texto que mencione la clave, un ID de pestaña o un enlace externo no bastan.
pub(in crate::bridges) fn valid_cdp_version(body: &str, port: u16) -> bool {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    let Some(ws) = json.get("webSocketDebuggerUrl").and_then(|v| v.as_str()) else {
        return false;
    };
    ["127.0.0.1", "localhost"].iter().any(|host| {
        ws.strip_prefix(&format!("ws://{host}:{port}")).is_some_and(valid_browser_ws_path)
    })
}

/// Sondeo HTTP local acotado. El Chrome con autorización interactiva puede responder 404.
pub(crate) fn is_cdp_http_live_on_port(port: u16) -> bool {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::{Duration, Instant};

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(80)) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(120)));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(150)));
    let req = format!(
        "GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 8192];
    let mut total = 0usize;
    let deadline = Instant::now() + Duration::from_millis(200);
    while total < buf.len() && Instant::now() < deadline {
        match stream.read(&mut buf[total..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => total += n,
        }
        let Ok(raw) = std::str::from_utf8(&buf[..total]) else { continue };
        let Some((head, body)) = raw.split_once("\r\n\r\n") else { continue };
        if !head.starts_with("HTTP/1.1 200 ") && !head.starts_with("HTTP/1.0 200 ") {
            return false;
        }
        if body.trim_end().ends_with('}') && valid_cdp_version(body, port) {
            return true;
        }
    }
    false
}

pub(in crate::bridges) fn select_chrome_mode(
    work_only: bool,
    http_live: impl Fn(u16) -> bool,
    auto_connect: impl FnOnce() -> Option<u16>,
) -> ChromeAttachMode {
    if !work_only {
        if http_live(CHROME_PRIMARY_CDP_PORT) {
            return ChromeAttachMode::PersonalCdp(CHROME_PRIMARY_CDP_PORT);
        }
        if let Some(port) = auto_connect() {
            return ChromeAttachMode::PersonalAutoConnect(port);
        }
    }
    if http_live(CHROME_WORK_CDP_PORT) {
        ChromeAttachMode::WorkCdp
    } else {
        ChromeAttachMode::IsolatedProfile
    }
}

/// Playwright solo debe usar `--cdp-endpoint` cuando HTTP `/json/version` responde en vivo
/// (`WorkCdp` o `PersonalCdp`), nunca en `PersonalAutoConnect` donde Chrome 144+ bloquea
/// `initializeServer` sin aprobación interactiva.
pub(crate) fn playwright_attach_mode(mode: ChromeAttachMode) -> ChromeAttachMode {
    match mode {
        ChromeAttachMode::WorkCdp | ChromeAttachMode::PersonalCdp(_) => mode,
        ChromeAttachMode::PersonalAutoConnect(_) | ChromeAttachMode::IsolatedProfile => {
            ChromeAttachMode::IsolatedProfile
        }
    }
}

/// En local, prioriza el Chrome abierto del usuario. En remoto, solo el de trabajo.
pub fn detect_chrome_attach_mode() -> ChromeAttachMode {
    let mode = select_chrome_mode(
        std::env::var_os("COCKPIT_REMOTE_RUN").is_some(),
        is_cdp_http_live_on_port,
        personal_chrome_remote_debugging_port,
    );
    if let Ok(mut g) = CHROME_ATTACH_CACHE.lock() {
        *g = Some((std::time::Instant::now(), mode));
    }
    mode
}

/// Versión con caché breve (5s) para renderizado UI y regeneración MCP sin bloquear frames/spawns.
pub fn detect_chrome_attach_mode_cached() -> ChromeAttachMode {
    if let Ok(g) = CHROME_ATTACH_CACHE.lock()
        && let Some((ts, mode)) = *g
        && ts.elapsed() < std::time::Duration::from_secs(5)
    {
        return mode;
    }
    detect_chrome_attach_mode()
}

// Chrome Trabajo puede estar activo aunque el modo preferido sea el personal.
static WORK_LIVE_CACHE: std::sync::Mutex<Option<(std::time::Instant, bool)>> =
    std::sync::Mutex::new(None);

pub fn is_chrome_work_cdp_live() -> bool {
    let live = is_cdp_http_live_on_port(CHROME_WORK_CDP_PORT);
    if let Ok(mut cache) = WORK_LIVE_CACHE.lock() {
        *cache = Some((std::time::Instant::now(), live));
    }
    live
}

pub fn is_chrome_work_cdp_live_cached() -> bool {
    if let Ok(cache) = WORK_LIVE_CACHE.lock()
        && let Some((ts, live)) = *cache
        && ts.elapsed() < std::time::Duration::from_millis(1500)
    {
        return live;
    }
    is_chrome_work_cdp_live()
}

/// Localiza el binario instalado de Google Chrome / Chromium en Windows, macOS o Linux.
pub fn find_chrome_executable() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                candidates.push(PathBuf::from(&base).join("Google").join("Chrome").join("Application").join("chrome.exe"));
                candidates.push(PathBuf::from(&base).join("Chromium").join("Application").join("chrome.exe"));
            }
        }
        for p in candidates {
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            let apps = PathBuf::from(home).join("Applications");
            candidates.push(apps.join("Google Chrome.app/Contents/MacOS/Google Chrome"));
            candidates.push(apps.join("Chromium.app/Contents/MacOS/Chromium"));
        }
        for pb in candidates {
            if pb.is_file() {
                return Some(pb);
            }
        }
        None
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                for name in [
                    "google-chrome",
                    "google-chrome-stable",
                    "chromium",
                    "chromium-browser",
                    "brave-browser",
                    "microsoft-edge",
                ] {
                    let p = dir.join(name);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
        for fallback in ["/snap/bin/chromium", "/usr/bin/google-chrome", "/usr/bin/chromium"] {
            let p = PathBuf::from(fallback);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

/// Abre el navegador Chrome Trabajo con perfil persistente y CDP local `127.0.0.1:9223`
/// para iniciar sesión una sola vez en Gmail/Drive/Canva/portales sin popups de permiso.
pub fn launch_chrome_work_profile() -> Result<String, String> {
    launch_chrome_work_profile_with_url(None)
}

/// Abre Chrome Trabajo en una URL inicial válida (nunca `about:blank`/`about:html`),
/// esperando target readiness y navegando explícitamente vía CDP si la pestaña quedó en blanco.
pub fn launch_chrome_work_profile_with_url(initial_url: Option<&str>) -> Result<String, String> {
    let profile_dir = browser_work_profile_dir();
    launch_interactive_chrome_profile(&profile_dir, CHROME_WORK_CDP_PORT, initial_url, true)
}

/// Abre una instancia persistente e interactiva de Chrome dedicada a un chat específico
/// (sin `--headless`, sin `--disable-blink-features`), navegando explícitamente a `initial_url`.
pub fn launch_per_chat_chrome(
    chat_id: &str,
    port: u16,
    initial_url: Option<&str>,
) -> Result<String, String> {
    let profile_dir = browser_chat_profile_dir(chat_id);
    launch_interactive_chrome_profile(&profile_dir, port, initial_url, false)
}

fn ensure_chrome_target_navigated(port: u16, target_url: &str) {
    let agent = crate::http_client::shared_loopback_fast_agent();
    let list_url = format!("{}/json/list", crate::http_client::loopback_origin(port));
    for _ in 0..8 {
        if let Ok(resp) = agent.get(&list_url).call()
            && let Ok(body) = resp.into_string()
            && let Ok(pages) = crate::cdp_browser::parse_cdp_pages_json(&body, port)
            && !pages.is_empty()
        {
            if pages
                .iter()
                .all(|p| crate::cdp_browser::is_blank_or_placeholder_url(&p.url))
            {
                let _ = crate::cdp_browser::navigate_cdp_page_blocking(&pages[0].ws_url, target_url);
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

fn launch_interactive_chrome_profile(
    profile_dir: &Path,
    port: u16,
    initial_url: Option<&str>,
    resync_mcp: bool,
) -> Result<String, String> {
    std::fs::create_dir_all(profile_dir)
        .map_err(|e| format!("No se pudo crear el perfil de navegador: {e}"))?;
    let target_url = crate::cdp_browser::normalize_navigation_url_or_default(initial_url);

    if is_cdp_http_live_on_port(port) {
        if initial_url.is_some() {
            ensure_chrome_target_navigated(port, &target_url);
        }
        if resync_mcp {
            let _ = crate::bridges::storage::regenerate_mcp_file(
                &crate::bridges::storage::load_state(),
                &crate::bridges::storage::load_custom_bridges(),
                true,
            );
        }
        return Ok(format!(
            "Chrome Trabajo ya está activo en 127.0.0.1:{port} (CDP verificado, sin popups)."
        ));
    }

    let chrome = find_chrome_executable()
        .ok_or_else(|| "No se encontró Google Chrome o Chromium instalado en este equipo.".to_string())?;
    let args = crate::cdp_browser::build_interactive_chrome_args(port, profile_dir, Some(&target_url));
    let mut cmd = std::process::Command::new(&chrome);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| format!("No se pudo abrir Chrome Trabajo ({}): {e}", chrome.display()))?;

    // Espera hasta ~3s para que CDP abra `/json/version` antes de verificar target readiness.
    let mut live = false;
    for _ in 0..25 {
        if is_cdp_http_live_on_port(port) {
            live = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    if port == CHROME_WORK_CDP_PORT {
        invalidate_chrome_work_cdp_cache();
    }
    if !live {
        live = is_cdp_http_live_on_port(port);
    }
    if live {
        ensure_chrome_target_navigated(port, &target_url);
    }
    if resync_mcp {
        let _ = crate::bridges::storage::regenerate_mcp_file(
            &crate::bridges::storage::load_state(),
            &crate::bridges::storage::load_custom_bridges(),
            true,
        );
    }
    if !live {
        return Err(format!(
            "Chrome abrió pero no expuso CDP HTTP en 127.0.0.1:{port}/json/version. Si ya había otra ventana usando este perfil, ciérrala y vuelve a pulsar Abrir Chrome."
        ));
    }
    Ok(format!(
        "✓ Chrome Trabajo abierto en 127.0.0.1:{port} (CDP verificado). Inicia sesión 1 vez en tus páginas de trabajo (Gmail, Drive, Canva…); la IA lo reutilizará sin pedir permisos."
    ))
}

/// Diagnóstico del modo Chrome CDP disponible antes de lanzar herramientas de navegador.
pub fn chrome_cdp_preflight_summary() -> String {
    match detect_chrome_attach_mode() {
        ChromeAttachMode::WorkCdp => format!(
            "WorkCdp live on 127.0.0.1:{CHROME_WORK_CDP_PORT} (0-popup, ready)"
        ),
        ChromeAttachMode::PersonalCdp(port) => format!("PersonalCdp live on 127.0.0.1:{port}"),
        ChromeAttachMode::PersonalAutoConnect(port) => format!(
            "PersonalAutoConnect live on 127.0.0.1:{port} (requires Allow popup in Chrome; use Work Chrome :{CHROME_WORK_CDP_PORT} for 0-popup)"
        ),
        ChromeAttachMode::IsolatedProfile => format!(
            "No live Chrome CDP detected (open Work Chrome :{CHROME_WORK_CDP_PORT} in Puentes MCP or enable chrome://inspect/#remote-debugging)"
        ),
    }
}
