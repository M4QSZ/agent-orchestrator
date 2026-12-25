//! Detección multiplataforma de ejecutables, estado en vivo de programas y binario MCP estable.

use std::path::{Path, PathBuf};

use super::types::{Bridge, Input, Need};

pub(super) fn expand(s: &str) -> String {
    s.replace(
        "{LOCALAPPDATA}",
        &std::env::var("LOCALAPPDATA").unwrap_or_default(),
    )
}

/// Localiza el ejecutable `npx` en Windows, macOS o Linux, incluyendo rutas de Homebrew/Volta/npm-global
/// cuando la app GUI hereda un `PATH` mínimo.
pub(crate) fn find_npx_exe() -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".cmd", ".exe", ".bat", ""]
    } else {
        &[""]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for ext in exts {
                let p = dir.join(format!("npx{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                let p = PathBuf::from(pf).join("nodejs").join("npx.cmd");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let volta = PathBuf::from(home).join(".volta").join("bin").join("npx.exe");
            if volta.is_file() {
                return Some(volta);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut preferred = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            preferred.push(PathBuf::from(&home).join(".volta").join("bin").join("npx"));
            preferred.push(PathBuf::from(&home).join(".npm-global").join("bin").join("npx"));
            preferred.push(PathBuf::from(&home).join(".local").join("bin").join("npx"));
        }
        preferred.push(PathBuf::from("/opt/homebrew/bin/npx"));
        preferred.push(PathBuf::from("/usr/local/bin/npx"));
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Localiza el ejecutable `uvx` en Windows, macOS o Linux, priorizando instalaciones oficiales.
pub(crate) fn find_uvx_exe() -> Option<PathBuf> {
    let mut deferred_krita: Option<PathBuf> = None;
    #[cfg(windows)]
    {
        let mut preferred = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            preferred.push(PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links").join("uvx.exe"));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            preferred.push(PathBuf::from(&home).join(".local").join("bin").join("uvx.exe"));
            preferred.push(PathBuf::from(&home).join(".cargo").join("bin").join("uvx.exe"));
        }
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut preferred = Vec::new();
        if let Ok(home) = std::env::var("HOME") {
            preferred.push(PathBuf::from(&home).join(".local").join("bin").join("uvx"));
            preferred.push(PathBuf::from(&home).join(".cargo").join("bin").join("uvx"));
        }
        preferred.push(PathBuf::from("/opt/homebrew/bin/uvx"));
        preferred.push(PathBuf::from("/usr/local/bin/uvx"));
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        let exts: &[&str] = if cfg!(windows) {
            &[".exe", ".cmd", ".bat"]
        } else {
            &[""]
        };
        for dir in std::env::split_paths(&path) {
            let is_krita = dir.to_string_lossy().to_ascii_lowercase().contains("krita");
            for ext in exts {
                let p = dir.join(format!("uvx{ext}"));
                if p.is_file() {
                    if is_krita {
                        deferred_krita.get_or_insert(p);
                    } else {
                        return Some(p);
                    }
                }
            }
        }
    }
    if let Some(p) = deferred_krita {
        return Some(p);
    }
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(&appdata)
            .join("krita").join("ai_diffusion").join("server").join("uv").join("uvx.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Puerto local fijo del perfil dedicado de trabajo Chrome (solo loopback `127.0.0.1`).
/// Usa `9223` en lugar del `9222` por defecto de `chrome://inspect/#remote-debugging`
/// (Chrome 144+) para evitar colisiones y falsos positivos HTTP 404 con el Chrome personal.
pub const CHROME_WORK_CDP_PORT: u16 = 9223;
pub(super) const CHROME_PRIMARY_CDP_PORT: u16 = 9222;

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
pub(super) fn valid_cdp_version(body: &str, port: u16) -> bool {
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

pub(super) fn select_chrome_mode(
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
            let _ = super::storage::regenerate_mcp_file(
                &super::storage::load_state(),
                &super::storage::load_custom_bridges(),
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
        let _ = super::storage::regenerate_mcp_file(
            &super::storage::load_state(),
            &super::storage::load_custom_bridges(),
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

/// Comprueba en <120ms si el socket del add-on MCP de Blender (`127.0.0.1:9876`) responde.
pub fn is_blender_mcp_live() -> bool {
    let addr: std::net::SocketAddr = ([127, 0, 0, 1], 9876).into();
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(120)).is_ok()
}

/// URL oficial de descargas de Scarlet (editor de video open-source con MCP nativo).
pub const SCARLET_RELEASES_URL: &str = "https://github.com/Forward-Future/scarlet/releases/latest";

/// Localiza el binario sidecar oficial `scarlet-engine` (Windows/macOS/Linux) para `scarlet-engine mcp`.
pub fn find_scarlet_mcp_exe() -> Option<PathBuf> {
    let bin_names: &[&str] = if cfg!(windows) {
        &[
            "scarlet-engine.exe",
            "scarlet-engine-x86_64-pc-windows-msvc.exe",
            "scarlet-engine.cmd",
        ]
    } else {
        &["scarlet-engine"]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in bin_names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(&local);
            for dir in [
                base.join("Scarlet"),
                base.join("Scarlet").join("binaries"),
                base.join("Programs").join("Scarlet"),
                base.join("Programs").join("Scarlet").join("binaries"),
            ] {
                for name in bin_names {
                    candidates.push(dir.join(name));
                }
            }
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                let dir = PathBuf::from(pf).join("Scarlet");
                for name in bin_names {
                    candidates.push(dir.join(name));
                    candidates.push(dir.join("binaries").join(name));
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Scarlet.app/Contents/MacOS/scarlet-engine"));
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(
                PathBuf::from(&home)
                    .join("Applications")
                    .join("Scarlet.app")
                    .join("Contents")
                    .join("MacOS")
                    .join("scarlet-engine"),
            );
            candidates.push(PathBuf::from(&home).join(".local").join("bin").join("scarlet-engine"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/scarlet-engine"));
        candidates.push(PathBuf::from("/usr/local/bin/scarlet-engine"));
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(&home).join(".local").join("bin").join("scarlet-engine"));
        }
        for p in [
            "/usr/bin/scarlet-engine",
            "/usr/local/bin/scarlet-engine",
            "/opt/Scarlet/scarlet-engine",
            "/usr/lib/scarlet/scarlet-engine",
        ] {
            candidates.push(PathBuf::from(p));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Localiza el ejecutable principal de la app de escritorio Scarlet (para abrirla desde Cockpit).
pub fn find_scarlet_app_exe() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(&local);
            candidates.push(base.join("Scarlet").join("Scarlet.exe"));
            candidates.push(base.join("Programs").join("Scarlet").join("Scarlet.exe"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                candidates.push(PathBuf::from(pf).join("Scarlet").join("Scarlet.exe"));
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![PathBuf::from("/Applications/Scarlet.app")];
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(home).join("Applications").join("Scarlet.app"));
        }
        candidates.into_iter().find(|p| p.exists())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                let p = dir.join("scarlet");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        for p in ["/usr/bin/scarlet", "/usr/local/bin/scarlet", "/opt/Scarlet/scarlet"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
        None
    }
}

/// Comprueba si la app de escritorio Scarlet (o su motor `scarlet-engine`) está en ejecución.
pub fn is_scarlet_running() -> bool {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes().values().any(|proc_| {
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        name == "scarlet"
            || name == "scarlet.exe"
            || name.starts_with("scarlet-engine")
    })
}

/// Abre Scarlet Desktop si está instalado, o abre la página oficial de descargas si falta.
pub fn launch_scarlet_app() -> Result<String, String> {
    if is_scarlet_running() {
        return Ok("✓ Scarlet ya está abierto y listo para recibir comandos MCP (`scarlet-engine mcp`).".into());
    }
    if let Some(app) = find_scarlet_app_exe() {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&app)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("No se pudo abrir Scarlet ({}): {e}", app.display()))?;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mut cmd = std::process::Command::new(&app);
            cmd.stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            cmd.spawn()
                .map_err(|e| format!("No se pudo abrir Scarlet ({}): {e}", app.display()))?;
        }
        return Ok(format!(
            "✓ Scarlet abierto ({}). El puente MCP conectará automáticamente al proyecto activo.",
            app.display()
        ));
    }
    crate::browser_open::open_url(SCARLET_RELEASES_URL)
        .map_err(|e| format!("No se encontró Scarlet instalado y falló abrir descargas: {e}"))?;
    Ok(format!(
        "Scarlet no está instalado todavía. Se abrió {SCARLET_RELEASES_URL} para descargarlo."
    ))
}

/// Comprueba si Roblox Studio GUI está en ejecución para que StudioMCP tenga herramientas activas.
/// Resultado cacheado 8 s para evitar enumerar todos los procesos del SO en cada turno/subagente.
pub fn is_roblox_studio_running() -> bool {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static CACHE: OnceLock<Mutex<Option<(Instant, bool)>>> = OnceLock::new();
    static SYS: OnceLock<Mutex<sysinfo::System>> = OnceLock::new();
    const TTL: Duration = Duration::from_secs(8);
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cell.lock()
        && let Some((at, val)) = *guard
        && at.elapsed() < TTL
    {
        return val;
    }
    let running = if let Ok(mut sys) = SYS.get_or_init(|| Mutex::new(sysinfo::System::new())).lock()
    {
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        sys.processes().values().any(|proc_| {
            let name = proc_.name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("robloxstudiobeta") || name == "robloxstudio"
        })
    } else {
        false
    };
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((Instant::now(), running));
    }
    running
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

/// Devuelve el estado conciso en vivo para puentes que dependen de una app de escritorio.
pub fn live_bridge_status(bridge_id: &str, enabled: bool) -> String {
    if !enabled {
        return "-".into();
    }
    match bridge_id {
        "blender" => if is_blender_mcp_live() { "live(:9876)".into() } else { "offline(:9876 -> ensure_mcp)".into() },
        "roblox-studio" => if is_roblox_studio_running() { "live(Studio)".into() } else { "offline(abre .rbxlx en Studio)".into() },
        "scarlet" => if is_scarlet_running() { "live(Scarlet)".into() } else { "offline(abre Scarlet)".into() },
        "chrome-devtools" | "playwright" => {
            if cfg!(test) {
                "ready".into()
            } else {
                match detect_chrome_attach_mode() {
                    ChromeAttachMode::WorkCdp => format!("live(:{CHROME_WORK_CDP_PORT} trabajo · 0-popup)"),
                    ChromeAttachMode::PersonalCdp(port) => format!("live(:{port} tu Chrome · CDP)"),
                    ChromeAttachMode::PersonalAutoConnect(port) => {
                        if bridge_id == "playwright" {
                            "ready (perfil persistente)".into()
                        } else {
                            format!("live(:{port} tu Chrome · popup Allow)")
                        }
                    }
                    ChromeAttachMode::IsolatedProfile => "ready".into(),
                }
            }
        }
        "google-workspace" => {
            let state = super::storage::load_state();
            let pair = state.get(bridge_id).and_then(|s| s.value.split_once(':'));
            let has = |key| std::env::var(key).is_ok_and(|s| !s.trim().is_empty());
            if pair.is_some_and(|(a,b)| !a.trim().is_empty() && !b.trim().is_empty())
                || (has("GOOGLE_OAUTH_CLIENT_ID") && has("GOOGLE_OAUTH_CLIENT_SECRET")) {
                "configured(OAuth unverified)".into()
            } else {
                "check OAuth client ID + secret".into()
            }
        }
        "google-cli" => if crate::cli_catalog::gws_path().is_some() {
            "installed(check gws auth status)".into()
        } else { "missing(gws)".into() },
        "gmail-autoauth" => if std::env::home_dir().is_some_and(|h| h.join(".gmail-mcp/credentials.json").is_file()) {
            "configured(OAuth unverified)".into()
        } else { "check Gmail OAuth".into() },
        "windows" => "redundant(usa cockpit pc_*)".into(),
        "obliterate" | "orbit" | "inertia" | "tess" | "kepler"
            if !cfg!(test) && crate::mcp_server::suite_live::is_suite_bridge_installed() =>
        {
            "redundant(usa cockpit_suite_live)".into()
        }
        id if super::catalog::CATALOG.iter().find(|b| b.id == id)
            .is_some_and(|b| super::oauth::is_oauth_remote_bridge(b, &super::storage::load_state())) => {
            if super::oauth::has_oauth_token(id) { "token(unverified)".into() }
            else { "check OAuth (Cockpit or client)".into() }
        }
        _ => "ready".into(),
    }
}

pub(super) const BLENDER_AUTOSTART_SCRIPT: &str = r#"# Cockpit auto-start bridge for MCP for Blender (localhost:9876).
# Safe in headless `--background` mode (exits immediately without touching sockets).
import bpy


def _cockpit_autostart_blender_mcp():
    if bpy.app.background:
        return None
    try:
        import addon_utils
        addon_utils.enable("blender_mcp", default_set=True, persistent=True)
    except Exception:
        pass
    try:
        import blender_mcp
        scene = getattr(bpy.context, "scene", None)
        if scene is None:
            return 0.6
        if hasattr(scene, "blendermcp_auto_start_server"):
            scene.blendermcp_auto_start_server = True
        if hasattr(blender_mcp, "_user_stopped_server"):
            blender_mcp._user_stopped_server = False
        if hasattr(blender_mcp, "_blendermcp_ensure_server_running"):
            return blender_mcp._blendermcp_ensure_server_running()
    except Exception as exc:
        print(f"[Cockpit] BlenderMCP autostart skipped: {exc}")
    return None


def register():
    if not bpy.app.background:
        if not bpy.app.timers.is_registered(_cockpit_autostart_blender_mcp):
            bpy.app.timers.register(_cockpit_autostart_blender_mcp, first_interval=0.6, persistent=True)


def unregister():
    pass
"#;

fn blender_config_base() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA no disponible".to_string())?;
        Ok(PathBuf::from(appdata).join("Blender Foundation").join("Blender"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").map_err(|_| "HOME no disponible".to_string())?;
        Ok(PathBuf::from(home).join("Library").join("Application Support").join("Blender"))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let home = std::env::var("HOME").map_err(|_| "HOME no disponible".to_string())?;
        Ok(PathBuf::from(home).join(".config").join("blender"))
    }
}

/// Instala `cockpit_mcp_autostart.py` en cada versión de Blender que tenga `blender_mcp`.
pub fn install_blender_mcp_autostart() -> Result<Vec<PathBuf>, String> {
    let base = blender_config_base()?;
    let entries = std::fs::read_dir(&base)
        .map_err(|e| format!("No se encontró carpeta de configuración de Blender ({}): {e}", base.display()))?;
    let mut written = Vec::new();
    for entry in entries.flatten() {
        let ver_dir = entry.path();
        if !ver_dir.is_dir() {
            continue;
        }
        let addons = ver_dir.join("scripts").join("addons");
        let has_addon = std::fs::read_dir(&addons).ok().is_some_and(|rd| {
            rd.flatten().any(|f| {
                let n = f.file_name().to_string_lossy().to_ascii_lowercase();
                n.contains("blender_mcp") || n.contains("mcp_for_blender")
            })
        });
        if !has_addon {
            continue;
        }
        let startup_dir = ver_dir.join("scripts").join("startup");
        std::fs::create_dir_all(&startup_dir).map_err(|e| e.to_string())?;
        let target = startup_dir.join("cockpit_mcp_autostart.py");
        if std::fs::read_to_string(&target).ok().as_deref() != Some(BLENDER_AUTOSTART_SCRIPT) {
            crate::workspace_state::atomic_write_bytes(&target, BLENDER_AUTOSTART_SCRIPT.as_bytes())?;
        }
        written.push(target);
    }
    if written.is_empty() {
        return Err("No se encontró `blender_mcp.py` instalado en ninguna versión de Blender.".into());
    }
    Ok(written)
}

/// Localiza el binario `StudioMCP` más reciente de Roblox Studio (Windows y macOS).
pub fn find_roblox_studio_mcp_exe() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mac_bin = PathBuf::from("/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP");
        if mac_bin.is_file() {
            return Some(mac_bin);
        }
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let versions_dir = PathBuf::from(local).join("Roblox").join("Versions");
    let rd = std::fs::read_dir(versions_dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in rd.flatten() {
        let exe = entry.path().join("StudioMCP.exe");
        if exe.is_file() {
            let mtime = std::fs::metadata(&exe)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime > *t) {
                best = Some((mtime, exe));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Comprueba si el add-on MCP de Blender está instalado en el sistema actual.
pub fn blender_addon_installed() -> bool {
    let Ok(base) = blender_config_base() else {
        return false;
    };
    let Ok(versions) = std::fs::read_dir(base) else {
        return false;
    };
    for v in versions.flatten() {
        let addons = v.path().join("scripts").join("addons");
        if let Ok(entries) = std::fs::read_dir(&addons) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("blender_mcp") || name.contains("mcp_for_blender") || name == "addon.py" {
                    return true;
                }
            }
        }
    }
    false
}

/// Instala el add-on de `mcp-for-blender` mediante `uvx` y registra su autoarranque.
pub fn install_blender_addon() -> Result<String, String> {
    let uvx = find_uvx_exe().ok_or_else(|| "No se encontró `uvx`. Instala `uv` primero.".to_string())?;
    let mut cmd = std::process::Command::new(&uvx);
    cmd.args(["mcp-for-blender", "install-addon"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("Error ejecutando uvx: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let auto_note = match install_blender_mcp_autostart() {
            Ok(paths) => format!(" Auto-connect :9876 instalado ({} ruta(s)).", paths.len()),
            Err(_) => String::new(),
        };
        Ok(if !stdout.is_empty() {
            format!("{stdout}{auto_note}")
        } else {
            format!("Add-on de Blender instalado.{auto_note}")
        })
    } else {
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

/// Indica qué requisito falta para ejecutar un puente (`None` = listo).
pub fn missing_requirement(b: &Bridge) -> Option<String> {
    match b.need {
        Need::None => None,
        Need::Cmd("uvx") if find_uvx_exe().is_none() => {
            if cfg!(windows) {
                Some("Instala uv: winget install astral-sh.uv".to_string())
            } else {
                Some("Instala uv: curl -LsSf https://astral.sh/uv/install.sh | sh".to_string())
            }
        }
        Need::Cmd("npx") if find_npx_exe().is_none() => Some("Instala Node.js (nodejs.org)".to_string()),
        Need::Cmd("gws") if crate::cli_catalog::gws_path().is_none() => Some("npm install -g @googleworkspace/cli".into()),
        Need::Cmd(_) => None,
        Need::RobloxStudioMcp => {
            let bat = PathBuf::from(expand("{LOCALAPPDATA}\\Roblox\\mcp.bat"));
            (find_roblox_studio_mcp_exe().is_none() && !bat.is_file())
                .then(|| "No se encontró Roblox Studio (StudioMCP / mcp.bat)".to_string())
        }
        Need::ScarletMcp => find_scarlet_mcp_exe().is_none().then(|| {
            "Instala Scarlet (github.com/Forward-Future/scarlet/releases) para obtener `scarlet-engine`".to_string()
        }),
    }
}

/// Indica si el puente exige un valor obligatorio antes de poder activarse.
pub fn needs_input(b: &Bridge) -> bool {
    matches!(
        b.input,
        Input::Env { .. } | Input::BearerHeader { .. } | Input::Arg { .. }
    )
}

/// Indica si el puente admite configuración manual (obligatoria u opcional).
pub fn has_configurable_input(b: &Bridge) -> bool {
    !matches!(b.input, Input::None)
}

/// Verificación rápida (<1s) de un comando o URL MCP antes de guardarlo.
pub fn test_bridge_command(command_or_url: &str) -> Result<String, String> {
    let trimmed = command_or_url.trim();
    if trimmed.is_empty() {
        return Err("Escribe un comando (ej. npx, uvx) o una URL https://".into());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(format!("✓ URL HTTP válida ({trimmed})"));
    }
    if Path::new(trimmed).exists() {
        return Ok(format!("✓ Ejecutable encontrado ({trimmed})"));
    }
    let checker = if cfg!(windows) { "where" } else { "which" };
    let mut cmd = std::process::Command::new(checker);
    cmd.arg(trimmed)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if cmd.status().ok().is_some_and(|s| s.success()) {
        Ok(format!("✓ `{trimmed}` está instalado y listo en PATH"))
    } else {
        Err(format!("✗ `{trimmed}` no se encontró en PATH (instálalo primero)"))
    }
}

pub(crate) fn stable_cockpit_mcp_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-mcp.exe" } else { "cockpit-mcp" })
}

#[allow(dead_code)]
pub(crate) fn stable_cockpit_shim_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-shim.exe" } else { "cockpit-shim" })
}

#[allow(dead_code)]
pub(crate) fn stable_cockpit_exec_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-exec.exe" } else { "cockpit-exec" })
}

/// A Windows GNU build needs its WebView2 import next to each executable,
/// including the detached installer and the stable MCP host. MSVC is static.
#[cfg(any(windows, test))]
pub(crate) fn sync_webview_loader(source: &Path, target: &Path) -> std::io::Result<()> {
    const NAME: &str = "WebView2Loader.dll";
    let src = source.with_file_name(NAME);
    if !src.try_exists()? {
        return Ok(());
    }
    let dst = target.with_file_name(NAME);
    let contents = std::fs::read(&src)?;
    if std::fs::read(&dst).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut tmp, &contents)?;
    tmp.persist(&dst)?;
    Ok(())
}

#[test]
fn loader_follows_helpers_and_updates_only_when_shipped() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("orchestrator-ui.exe");
    let target = root.path().join("tools with spaces/cockpit-mcp.exe");
    let dst = target.with_file_name("WebView2Loader.dll");
    sync_webview_loader(&source, &target).unwrap();
    assert!(!dst.exists());
    for data in [b"one", b"one", b"two"] {
        std::fs::write(root.path().join("WebView2Loader.dll"), data).unwrap();
        sync_webview_loader(&source, &target).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), data);
    }
}

/// Copia atómicamente el binario de Cockpit a una ruta estable fuera de `target/release/`.
#[allow(dead_code)]
pub(super) fn sync_stable_mcp_binary(source: &Path, target: &Path) -> PathBuf {
    sync_stable_binary(source, target, "cockpit-mcp", true)
}

#[allow(dead_code)]
pub(crate) fn sync_stable_binary(
    source: &Path,
    target: &Path,
    prefix: &str,
    with_webview_loader: bool,
) -> PathBuf {
    let Ok(src_meta) = std::fs::metadata(source) else {
        return source.to_path_buf();
    };
    #[cfg(windows)]
    if with_webview_loader && sync_webview_loader(source, target).is_err() {
        return source.to_path_buf();
    }
    #[cfg(not(windows))]
    let _ = with_webview_loader;
    if let Ok(dst_meta) = std::fs::metadata(target) {
        let same_len = dst_meta.len() == src_meta.len();
        let up_to_date = match (dst_meta.modified().ok(), src_meta.modified().ok()) {
            (Some(dm), Some(sm)) => dm >= sm,
            _ => false,
        };
        if same_len && up_to_date {
            return target.to_path_buf();
        }
    }
    let Some(parent) = target.parent() else {
        return source.to_path_buf();
    };
    if std::fs::create_dir_all(parent).is_err() {
        return source.to_path_buf();
    }
    let old_prefix = format!("{prefix}.old.");
    if let Ok(rd) = std::fs::read_dir(parent) {
        for entry in rd.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with(&old_prefix)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let pid = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let staging = parent.join(format!("{prefix}.staging.{pid}.{stamp}{ext}"));
    if std::fs::copy(source, &staging).is_err() {
        let _ = std::fs::remove_file(&staging);
        return if target.is_file() { target.to_path_buf() } else { source.to_path_buf() };
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755));
    }
    let backup = if target.is_file() {
        let b = parent.join(format!("{prefix}.old.{pid}.{stamp}{ext}"));
        std::fs::rename(target, &b).ok().map(|_| b)
    } else {
        None
    };
    if std::fs::rename(&staging, target).is_ok() {
        if let Some(b) = backup {
            let _ = std::fs::remove_file(b);
        }
        target.to_path_buf()
    } else {
        let _ = std::fs::remove_file(&staging);
        if let Some(b) = backup && !target.is_file() {
            let _ = std::fs::rename(&b, target);
        }
        if target.is_file() { target.to_path_buf() } else { source.to_path_buf() }
    }
}

/// Devuelve la ruta estable para lanzar `cockpit --mcp-bridge` incluso durante recompilaciones.
pub fn stable_cockpit_mcp_exe_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_string_lossy().to_ascii_lowercase();
    if stem.contains("cockpit-mcp") && exe.is_file() {
        return Some(exe);
    }
    if (stem.contains("orchestrator-ui") || stem == "cockpit") && exe.is_file() {
        let mcp_name = if cfg!(windows) {
            "cockpit-mcp.exe"
        } else {
            "cockpit-mcp"
        };
        let sibling_mcp = exe.with_file_name(mcp_name);
        #[cfg(windows)]
        {
            let target = stable_cockpit_mcp_target();
            if sibling_mcp.is_file() {
                return Some(sync_stable_mcp_binary(&sibling_mcp, &target));
            }
            // Never overwrite an already-lean `bin/cockpit-mcp.exe` with the 88 MB GUI binary.
            if target.is_file()
                && let (Ok(t_meta), Ok(gui_meta)) = (std::fs::metadata(&target), std::fs::metadata(&exe))
                && t_meta.len() > 0
                && t_meta.len() < gui_meta.len()
            {
                return Some(target);
            }
            return Some(sync_stable_mcp_binary(&exe, &target));
        }
        #[cfg(not(windows))]
        {
            let source = if sibling_mcp.is_file() { sibling_mcp } else { exe };
            // On macOS/Linux open executables can be atomically replaced without file locks,
            // and copying outside `Cockpit.app` on macOS breaks bundle signing / inherits quarantine.
            return Some(source);
        }
    }
    None
}

/// Devuelve la ruta del lanzador ligero `cockpit-exec` (~400 KB) para `--exec-hidden` / `mcp_gate`,
/// cayendo a `cockpit-mcp` solo si `cockpit-exec` aún no está instalado junto al ejecutable.
pub fn stable_cockpit_exec_exe_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exec_name = if cfg!(windows) {
        "cockpit-exec.exe"
    } else {
        "cockpit-exec"
    };
    let sibling = exe.with_file_name(exec_name);
    #[cfg(windows)]
    {
        let target = stable_cockpit_exec_target();
        if sibling.is_file() {
            return Some(sync_stable_binary(&sibling, &target, "cockpit-exec", false));
        }
        if target.is_file() {
            return Some(target);
        }
    }
    #[cfg(not(windows))]
    if sibling.is_file() {
        return Some(sibling);
    }
    stable_cockpit_mcp_exe_path()
}

/// Auto-repara fuera del hilo UI los binarios auxiliares en `%LOCALAPPDATA%\agent-orchestrator\bin\`
/// (`cockpit-mcp`, `cockpit-exec`, `cockpit-shim`) contra los binarios hermanos del ejecutable actual
/// para sanar cualquier copia antigua/sobreescrita por OTA (p. ej. `bin/cockpit-mcp.exe` de 88 MB).
pub fn self_heal_helper_binaries() {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) else {
            return;
        };
        let low = stem.to_ascii_lowercase();
        if !low.contains("orchestrator-ui") && low != "cockpit" {
            return;
        }
        let sibling_mcp = exe.with_file_name("cockpit-mcp.exe");
        if sibling_mcp.is_file() {
            let _ = sync_stable_mcp_binary(&sibling_mcp, &stable_cockpit_mcp_target());
        }
        let sibling_exec = exe.with_file_name("cockpit-exec.exe");
        if sibling_exec.is_file() {
            let _ = sync_stable_binary(
                &sibling_exec,
                &stable_cockpit_exec_target(),
                "cockpit-exec",
                false,
            );
        }
        let sibling_shim = exe.with_file_name("cockpit-shim.exe");
        if sibling_shim.is_file() {
            let stable_shim = sync_stable_binary(
                &sibling_shim,
                &stable_cockpit_shim_target(),
                "cockpit-shim",
                false,
            );
            crate::cli_filter::refresh_windows_cli_shims_in(
                &crate::cli_filter::cli_shims_dir(),
                Some(&stable_shim),
                true,
            );
        }
    }
}

pub(super) fn cockpit_exe_path() -> Option<PathBuf> {
    stable_cockpit_mcp_exe_path()
}

/// Localiza la raíz del repositorio `agent-orchestrator` para auto-edición e inspección.
/// Localiza `ffmpeg` o `ffprobe` en Windows, macOS o Linux, incluyendo rutas de Homebrew/WinGet/Scoop
/// cuando la app GUI hereda un `PATH` mínimo.
fn find_media_cli_exe(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for ext in exts {
                let p = dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        let exe_name = format!("{name}.exe");
        let mut preferred = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let l = PathBuf::from(&local);
            preferred.push(l.join("Microsoft").join("WinGet").join("Links").join(&exe_name));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let h = PathBuf::from(&home);
            preferred.push(h.join("scoop").join("shims").join(&exe_name));
            preferred.push(h.join(".local").join("bin").join(&exe_name));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                let base = PathBuf::from(pf);
                preferred.push(base.join("ffmpeg").join("bin").join(&exe_name));
                preferred.push(base.join("FFmpeg").join("bin").join(&exe_name));
            }
        }
        if let Ok(pd) = std::env::var("ProgramData") {
            preferred.push(PathBuf::from(pd).join("chocolatey").join("bin").join(&exe_name));
        }
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut preferred = vec![
            PathBuf::from("/opt/homebrew/bin").join(name),
            PathBuf::from("/usr/local/bin").join(name),
            PathBuf::from("/usr/bin").join(name),
        ];
        if let Ok(home) = std::env::var("HOME") {
            let h = PathBuf::from(home);
            preferred.push(h.join(".local").join("bin").join(name));
            preferred.push(h.join(".homebrew").join("bin").join(name));
        }
        for p in preferred {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Localiza el binario `ffmpeg` en Windows, macOS o Linux.
pub fn find_ffmpeg_exe() -> Option<PathBuf> {
    find_media_cli_exe("ffmpeg")
}

/// Localiza el binario `ffprobe` en Windows, macOS o Linux.
pub fn find_ffprobe_exe() -> Option<PathBuf> {
    find_media_cli_exe("ffprobe")
}

/// Instrucción de instalación de FFmpeg adaptada al sistema operativo actual.
pub fn ffmpeg_install_hint() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "brew install ffmpeg"
    }
    #[cfg(windows)]
    {
        "winget install Gyan.FFmpeg"
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        "sudo apt install ffmpeg"
    }
}

pub fn detect_cockpit_repo_root() -> Option<PathBuf> {
    let is_cockpit_repo = |dir: &Path| {
        let ui_src = dir.join("crates").join("ui").join("src");
        dir.join("Cargo.toml").is_file()
            && (ui_src.join("app.rs").is_file() || ui_src.join("app").join("mod.rs").is_file())
    };
    if let Ok(custom) = std::env::var("COCKPIT_REPO_DIR")
        && !custom.trim().is_empty()
    {
        let p = PathBuf::from(custom.trim());
        if is_cockpit_repo(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            if is_cockpit_repo(anc) {
                return Some(anc.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            if is_cockpit_repo(anc) {
                return Some(anc.to_path_buf());
            }
        }
    }
    // Release builds must never embed or search the build host's checkout.
    #[cfg(debug_assertions)]
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2)
        && is_cockpit_repo(root)
    {
        return Some(root.to_path_buf());
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = PathBuf::from(home);
        for rel in [
            "Documents/Codes",
            "Documents/Code",
            "Projects",
            "Code",
            "dev",
            "",
        ] {
            let cand = h.join(rel).join("agent-orchestrator");
            if is_cockpit_repo(&cand) {
                return Some(cand);
            }
        }
    }
    None
}
