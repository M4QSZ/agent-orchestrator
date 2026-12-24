//! Gestión de perfiles multi-cuenta en disco y utilidades de comandos ocultos por plataforma.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use orchestrator_core::AgentKind;

use crate::skills::app_data_dir;

use super::claude::claude_home_dir;

/// Indica si el motor admite perfiles independientes por variable de entorno.
pub fn supports_profiles(kind: AgentKind) -> bool {
    matches!(kind, AgentKind::ClaudeCode | AgentKind::CodexCli)
}

fn slug(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "claude",
        AgentKind::CodexCli => "codex",
        AgentKind::Antigravity => "agy",
        AgentKind::OpenCode => "opencode",
    }
}

fn env_var(kind: AgentKind) -> Option<&'static str> {
    match kind {
        AgentKind::ClaudeCode => Some("CLAUDE_CONFIG_DIR"),
        AgentKind::CodexCli => Some("CODEX_HOME"),
        AgentKind::Antigravity | AgentKind::OpenCode => None,
    }
}

fn kind_root(kind: AgentKind) -> PathBuf {
    app_data_dir().join("accounts").join(slug(kind))
}

fn is_valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// Devuelve el directorio de configuración de un perfil concreto.
pub fn profile_dir(kind: AgentKind, name: &str) -> PathBuf {
    if is_valid_profile_name(name) {
        kind_root(kind).join(name)
    } else {
        kind_root(kind).join("_invalid")
    }
}

/// Lista los perfiles guardados ordenados alfabéticamente.
pub fn list_profiles(kind: AgentKind) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(kind_root(kind)) else {
        return Vec::new();
    };
    let mut v: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    v.sort();
    v
}

/// Crea el siguiente perfil disponible (`account-N`) y devuelve su nombre.
pub fn create_profile(kind: AgentKind) -> Result<String, String> {
    if !supports_profiles(kind) {
        return Err(format!("{} has no per-account switch", kind.display_name()));
    }
    let existing = list_profiles(kind);
    let mut n = existing.len() + 1;
    let name = loop {
        let candidate = format!("account-{n}");
        if !existing.contains(&candidate) {
            break candidate;
        }
        n += 1;
    };
    std::fs::create_dir_all(profile_dir(kind, &name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Elimina un perfil local validando que no escape del directorio raíz.
pub fn delete_profile(kind: AgentKind, name: &str) -> Result<(), String> {
    if !is_valid_profile_name(name) {
        return Err("Invalid account name".into());
    }
    let root = kind_root(kind);
    let dir = root.join(name);
    if dir.parent() != Some(root.as_path()) || !dir.starts_with(&root) {
        return Err("Invalid account name".into());
    }
    if let Ok(meta) = std::fs::symlink_metadata(&dir)
        && meta.file_type().is_symlink()
    {
        return Err("Invalid account symlink".into());
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

/// Variables de entorno necesarias para activar el perfil (vacío para cuenta por defecto).
pub fn env_for(kind: AgentKind, profile: Option<&str>) -> Vec<(String, String)> {
    match (profile, env_var(kind)) {
        (Some(name), Some(var)) if is_valid_profile_name(name) => vec![(
            var.to_string(),
            profile_dir(kind, name).to_string_lossy().to_string(),
        )],
        _ => Vec::new(),
    }
}

/// Devuelve el proxy efectivo para un motor respetando `uses_cockpit_proxy(kind)`.
pub fn effective_proxy_for(kind: AgentKind, proxy: Option<&str>) -> Option<&str> {
    if !crate::agent_runner::uses_cockpit_proxy(kind) {
        return None;
    }
    proxy.map(str::trim).filter(|p| !p.is_empty())
}

/// Aplica el proxy efectivo a un `Command` o elimina variables de proxy interno de Cockpit
/// heredadas del entorno cuando el motor no debe usar el proxy.
pub(crate) fn apply_proxy_env(cmd: &mut Command, kind: AgentKind, proxy: Option<&str>) {
    if let Some(p) = effective_proxy_for(kind, proxy) {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
        cmd.env("no_proxy", "localhost,127.0.0.1,::1");
    } else {
        for k in crate::agent_runner::cockpit_proxy_keys(|name| std::env::var(name).ok()) {
            cmd.env_remove(k);
        }
    }
}

/// Variante de [`apply_proxy_env`] para procesos lanzados mediante `portable_pty::CommandBuilder`.
pub(super) fn apply_proxy_env_pty(
    cmd: &mut portable_pty::CommandBuilder,
    kind: AgentKind,
    proxy: Option<&str>,
) {
    if let Some(p) = effective_proxy_for(kind, proxy) {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
        cmd.env("no_proxy", "localhost,127.0.0.1,::1");
    } else {
        for k in crate::agent_runner::cockpit_proxy_keys(|name| std::env::var(name).ok()) {
            cmd.env_remove(k);
        }
    }
}

// El login y la consulta de estado deben ver los CLI recién instalados sin reiniciar.
pub(super) fn configure_account_command(
    cmd: &mut Command,
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) {
    let path = std::env::var_os("PATH");
    if let Some(path) =
        crate::agent_runner::augment_child_path(path.as_deref(), kind.executable_name())
    {
        cmd.env("PATH", path);
    }
    for (k, v) in env_for(kind, profile) {
        cmd.env(k, v);
    }
    apply_proxy_env(cmd, kind, proxy);
}

pub(super) fn status_line(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "claude auth status",
        AgentKind::CodexCli => "codex login status",
        AgentKind::Antigravity => "agy models",
        AgentKind::OpenCode => "opencode auth list",
    }
}

/// Limpia claves gestionadas antiguas (`primaryApiKey`) en `.claude.json` al cerrar o cambiar sesión.
pub(super) fn clear_claude_managed_key(profile: Option<&str>) {
    let Some(base) = claude_home_dir(profile) else {
        return;
    };
    for path in [
        base.join(".claude.json"),
        base.join(".claude").join(".claude.json"),
    ] {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if let Some(obj) = v.as_object_mut() {
            let removed = obj.remove("primaryApiKey").is_some();
            if removed && let Ok(out) = serde_json::to_string_pretty(&v) {
                let _ = crate::workspace_state::atomic_write_bytes(&path, out.as_bytes());
            }
        }
    }
}

/// Ejecuta un comando con timeout acotado drenando stdout/stderr en paralelo (multiplataforma).
pub(crate) fn run_command_output_timeout(
    cmd: &mut Command,
    timeout: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read as _;

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    crate::resource_guard::kill_process_tree(&mut child);
                    let _ = child.wait();
                    break Err(format!("Status probe timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => {
                crate::resource_guard::kill_process_tree(&mut child);
                break Err(e.to_string());
            }
        }
    };

    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    match status {
        Ok(st) => Ok(std::process::Output {
            status: st,
            stdout,
            stderr,
        }),
        Err(e) => Err(e),
    }
}

pub(super) fn run_hidden_status(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    let parts: Vec<String> = status_line(kind)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let (exe_name, raw_args) = match parts.split_first() {
        Some((first, rest)) => (first.as_str(), rest),
        None => return Err("Empty status command".into()),
    };
    let (program, args) = crate::agent_runner::resolve_executable_for_pty(exe_name, raw_args);
    let mut cmd = crate::bridges::hidden_console_command(&program, &args);
    configure_account_command(&mut cmd, kind, profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = run_command_output_timeout(&mut cmd, std::time::Duration::from_secs(8))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// `claude -p "/usage"`: comando local del CLI, sin llamada al modelo, sin levantar MCPs ni sesión en disco.
pub(super) fn run_hidden_claude_usage(
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    let raw_args = [
        "-p",
        "/usage",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
    ]
    .map(str::to_string);
    let (program, args) = crate::agent_runner::resolve_executable_for_pty("claude", &raw_args);
    let mut cmd = crate::bridges::hidden_console_command(&program, &args);
    configure_account_command(&mut cmd, AgentKind::ClaudeCode, profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = run_command_output_timeout(&mut cmd, std::time::Duration::from_secs(30))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() && stdout.trim().is_empty() {
        let snippet = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Claude /usage devolvió un error");
        return Err(snippet.to_string());
    }
    Ok(if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    })
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_invalid_profile_names() {
        assert!(is_valid_profile_name("account-1"));
        assert!(is_valid_profile_name("work_profile_2"));
        for bad in ["", ".", "..", "../claude", "a/b", r"a\b", ".hidden", "acc.1", "a b"] {
            assert!(!is_valid_profile_name(bad), "expected invalid: {bad:?}");
            assert!(
                delete_profile(AgentKind::ClaudeCode, bad).is_err(),
                "delete_profile must reject {bad:?}"
            );
            assert!(
                env_for(AgentKind::ClaudeCode, Some(bad)).is_empty(),
                "env_for must reject {bad:?}"
            );
        }
    }
}
