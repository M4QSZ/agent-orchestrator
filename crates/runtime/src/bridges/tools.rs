//! Detección multiplataforma de ejecutables, estado en vivo de programas y binario MCP estable.

use std::path::{Path, PathBuf};

use super::types::{Bridge, Input, Need};

mod blender;
mod chrome;
mod helpers;
mod media;
mod roblox;
mod scarlet;

pub use blender::{
    blender_addon_installed,
    install_blender_addon,
    install_blender_mcp_autostart,
    is_blender_mcp_live,
};
#[cfg(test)]
pub(in crate::bridges) use blender::BLENDER_AUTOSTART_SCRIPT;
pub use chrome::{
    CHROME_WORK_CDP_PORT,
    ChromeAttachMode,
    browser_chat_profile_dir,
    browser_work_profile_dir,
    chrome_cdp_preflight_summary,
    detect_chrome_attach_mode,
    detect_chrome_attach_mode_cached,
    find_chrome_executable,
    is_chrome_work_cdp_live,
    is_chrome_work_cdp_live_cached,
    launch_chrome_work_profile,
    launch_chrome_work_profile_with_url,
    launch_per_chat_chrome,
    personal_chrome_remote_debugging_port,
    playwright_work_profile_dir,
};
pub(crate) use chrome::playwright_attach_mode;
#[cfg(test)]
pub(in crate::bridges) use chrome::{
    is_cdp_http_live_on_port, parse_devtools_active_port, personal_chrome_remote_debugging_port_from,
    select_chrome_mode, valid_cdp_version,
};
pub(crate) use helpers::{
    stable_cockpit_exec_target,
    stable_cockpit_mcp_target,
    stable_cockpit_shim_target,
    sync_stable_binary,
};
#[cfg(any(windows, test))]
pub(crate) use helpers::sync_webview_loader;
#[cfg(test)]
pub(in crate::bridges) use helpers::sync_stable_mcp_binary;
pub use helpers::{
    self_heal_helper_binaries,
    stable_cockpit_exec_exe_path,
    stable_cockpit_mcp_exe_path,
};
pub use media::{ffmpeg_install_hint, find_ffmpeg_exe, find_ffprobe_exe};
pub use roblox::{find_roblox_studio_mcp_exe, is_roblox_studio_running};
pub use scarlet::{
    SCARLET_RELEASES_URL,
    find_scarlet_app_exe,
    find_scarlet_mcp_exe,
    is_scarlet_running,
    launch_scarlet_app,
};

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
        "obliterate" | "orbit" | "inertia" | "cluster" | "kepler"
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

pub(super) fn cockpit_exe_path() -> Option<PathBuf> {
    stable_cockpit_mcp_exe_path()
}

/// Localiza la raíz del repositorio `agent-orchestrator` para auto-edición e inspección.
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
