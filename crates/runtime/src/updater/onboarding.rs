//! Detección e instalación automática multiplataforma de motores CLI (`agy`, `claude`, `codex`, `opencode`) y `uv`.

use std::path::PathBuf;
use std::process::Command;

use orchestrator_core::AgentKind;
use serde::Serialize;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Estado de instalación inicial de los motores compatibles con Cockpit.
#[derive(Debug, Clone, Serialize)]
pub struct OnboardingStatus {
    pub agy_installed: bool,
    pub claude_installed: bool,
    pub codex_installed: bool,
    pub opencode_installed: bool,
    pub any_engine_ready: bool,
    pub recommended_action: String,
}

fn cli_exists(name: &str) -> bool {
    #[cfg(unix)]
    {
        if crate::agent_runner::find_unix_cli_path(name).is_some() {
            return true;
        }
        if let Some(path) = std::env::var_os("PATH")
            && std::env::split_paths(&path).any(|dir| dir.join(name).is_file())
        {
            return true;
        }
    }
    #[cfg(windows)]
    {
        if name == "agy"
            && let Ok(local) = std::env::var("LOCALAPPDATA")
            && PathBuf::from(&local).join("agy").join("bin").join("agy.exe").is_file()
        {
            return true;
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            let npm_dir = PathBuf::from(appdata).join("npm");
            if npm_dir.join(format!("{name}.cmd")).is_file()
                || npm_dir.join(format!("{name}.exe")).is_file()
            {
                return true;
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let local_bin = PathBuf::from(home).join(".local").join("bin");
            if local_bin.join(format!("{name}.exe")).is_file()
                || local_bin.join(format!("{name}.cmd")).is_file()
            {
                return true;
            }
        }
        if name == "npm" && PathBuf::from(r"C:\Program Files\nodejs\npm.cmd").is_file() {
            return true;
        }
    }
    let mut cmd = Command::new(if cfg!(windows) { "where" } else { "which" });
    cmd.arg(name);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

/// Comprueba si el binario CLI de un motor concreto está instalado en este equipo.
pub fn is_engine_cli_installed(kind: AgentKind) -> bool {
    match kind {
        AgentKind::Antigravity => resolve_agy_bin().is_some(),
        AgentKind::ClaudeCode => cli_exists("claude"),
        AgentKind::CodexCli => cli_exists("codex"),
        AgentKind::OpenCode => cli_exists("opencode"),
    }
}

/// Comprueba qué motores CLI están disponibles en el sistema actual.
pub fn inspect_onboarding_status() -> OnboardingStatus {
    let agy = cli_exists("agy");
    let claude = cli_exists("claude");
    let codex = cli_exists("codex");
    let opencode = cli_exists("opencode");
    let any = agy || claude || codex || opencode;
    let recommended_action = if agy {
        "Listo: usa el botón 'Iniciar sesión con Google' para conectar Antigravity.".to_string()
    } else if any {
        "Motores detectados y listos para chatear.".to_string()
    } else {
        "Instala Antigravity (agy) con 1 clic y conecta tu cuenta de Google.".to_string()
    };
    OnboardingStatus {
        agy_installed: agy,
        claude_installed: claude,
        codex_installed: codex,
        opencode_installed: opencode,
        any_engine_ready: any,
        recommended_action,
    }
}

fn run_winget_silent(package_id: &str) -> Result<(), String> {
    if !cli_exists("winget") {
        return Err(format!(
            "No se encontró `winget` para instalar `{package_id}` automáticamente."
        ));
    }
    let mut cmd = Command::new("winget");
    cmd.args([
        "install",
        "--id",
        package_id,
        "-e",
        "--accept-source-agreements",
        "--accept-package-agreements",
        "--silent",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Error ejecutando winget para `{package_id}`: {e}"))?;
    if !out.status.success() {
        let txt = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        // winget devuelve código distinto de cero cuando el paquete ya está actualizado
        if !txt.to_ascii_lowercase().contains("already installed")
            && !txt.contains("ya está instalado")
        {
            let snippet = txt
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("falló winget");
            return Err(format!("No se pudo instalar `{package_id}`: {snippet}"));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn resolve_brew_bin() -> Option<PathBuf> {
    for cand in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        let p = PathBuf::from(cand);
        if p.is_file() {
            return Some(p);
        }
    }
    cli_exists("brew").then(|| PathBuf::from("brew"))
}

#[cfg(target_os = "macos")]
fn run_brew_install(formula: &str) -> Result<(), String> {
    let Some(brew) = resolve_brew_bin() else {
        return Err(format!(
            "No se encontró Homebrew (`brew`) para instalar `{formula}` automáticamente."
        ));
    };
    let out = Command::new(brew)
        .args(["install", formula])
        .output()
        .map_err(|e| format!("Error ejecutando brew para `{formula}`: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let snippet = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("falló brew");
        return Err(format!("No se pudo instalar `{formula}` vía Homebrew: {snippet}"));
    }
    Ok(())
}

// Usar el mismo PATH para buscar npm y ejecutar su intérprete (#!/usr/bin/env node).
// Las apps abiertas desde Finder no suelen heredar las rutas de Homebrew.
fn npm_command() -> Option<Command> {
    let path = crate::agent_runner::augment_child_path(std::env::var_os("PATH").as_deref(), "npm")?;
    let name = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let npm = std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())?;
    let mut cmd = Command::new(npm);
    cmd.env("PATH", path);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    Some(cmd)
}

fn resolve_agy_bin() -> Option<PathBuf> {
    if cli_exists("agy") {
        return Some(PathBuf::from("agy"));
    }
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("agy").join("bin").join("agy.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME") {
        for rel in [".local/bin/agy", ".agy/bin/agy", ".gemini/bin/agy"] {
            let p = PathBuf::from(&home).join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Garantiza que `npm` (Node.js LTS) esté disponible usando `winget` (Windows) o `brew` (macOS).
fn ensure_npm_ready() -> Result<Command, String> {
    if let Some(npm) = npm_command() {
        return Ok(npm);
    }
    if cfg!(windows) {
        run_winget_silent("OpenJS.NodeJS.LTS")?;
    }
    #[cfg(target_os = "macos")]
    run_brew_install("node")?;
    npm_command().ok_or_else(|| {
        "No se encontró `npm`. Instala Node.js LTS en tu sistema y vuelve a intentar.".into()
    })
}

/// Asegura que `uv` esté instalado para herramientas Python y puentes MCP.
pub fn ensure_uv_installed() -> Result<(), String> {
    if crate::bridges::find_uvx_exe().is_some() {
        return Ok(());
    }
    if cfg!(windows) {
        run_winget_silent("astral-sh.uv")?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = run_brew_install("uv");
    }
    Ok(())
}

/// Instala el CLI del motor `kind` si falta. Devuelve `Ok(true)` si se instaló ahora.
pub fn ensure_engine_installed(kind: AgentKind) -> Result<bool, String> {
    let bin = match kind {
        AgentKind::Antigravity => "agy",
        AgentKind::ClaudeCode => "claude",
        AgentKind::CodexCli => "codex",
        AgentKind::OpenCode => "opencode",
    };
    if kind == AgentKind::Antigravity {
        if resolve_agy_bin().is_some() {
            return Ok(false);
        }
        if cfg!(windows) {
            run_winget_silent("Google.AntigravityCLI")?;
            return Ok(true);
        }
        return Err(
            "Instala Antigravity CLI (`agy`) siguiendo la guía de tu sistema (Linux/macOS) y reintenta."
                .into(),
        );
    }
    if cli_exists(bin) {
        return Ok(false);
    }
    let mut npm = ensure_npm_ready()?;
    let pkg = match kind {
        AgentKind::ClaudeCode => "@anthropic-ai/claude-code",
        AgentKind::CodexCli => "@openai/codex",
        AgentKind::OpenCode => "opencode-ai",
        AgentKind::Antigravity => unreachable!(),
    };
    let out = npm
        .args(["install", "-g", pkg])
        .output()
        .map_err(|e| format!("Error instalando `{bin}` automáticamente: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let snippet = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("falló la instalación");
        return Err(format!("No se pudo instalar `{bin}` automáticamente: {snippet}"));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ejecutar en otro proceso para simular el PATH de una app gráfica sin alterar
    // el entorno del resto de las pruebas ni usar una instalación real de npm.
    #[test]
    fn npm_runs_with_node_outside_gui_path() {
        const CHILD: &str = "COCKPIT_TEST_NPM_BIN";
        if let Some(bin) = std::env::var_os(CHILD) {
            let mut cmd = npm_command().unwrap();
            let name = if cfg!(windows) { "npm.cmd" } else { "npm" };
            assert_eq!(
                PathBuf::from(cmd.get_program()),
                PathBuf::from(bin).join(name)
            );
            let out = cmd
                .args(["install", "-g", "@anthropic-ai/claude-code"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "install -g @anthropic-ai/claude-code"
            );
            return;
        }

        let home = tempfile::Builder::new()
            .prefix("npm test ")
            .tempdir()
            .unwrap();
        let bin = home
            .path()
            .join(if cfg!(windows) { "npm" } else { ".local/bin" });
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for (name, body) in [
                ("npm", "#!/usr/bin/env node\n"),
                ("node", "#!/bin/sh\nshift\necho \"$@\"\n"),
            ] {
                let path = bin.join(name);
                std::fs::write(&path, body).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        #[cfg(windows)]
        {
            std::fs::write(bin.join("npm.cmd"), "@call node.cmd %*\r\n").unwrap();
            std::fs::write(bin.join("node.cmd"), "@echo %*\r\n").unwrap();
        }
        let mut test = Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        test.creation_flags(CREATE_NO_WINDOW);
        let status = test
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(CHILD, &bin)
            .env("PATH", home.path())
            .env("HOME", home.path())
            .env("APPDATA", home.path())
            .status()
            .unwrap();
        assert!(status.success());
    }
}

/// Instala `agy` y `uv` si faltan, registra el puente MCP de Cockpit y lanza el acceso con Google.
pub fn launch_agy_google_login() -> Result<String, String> {
    crate::accounts::open_login(AgentKind::Antigravity, None, None)
}
