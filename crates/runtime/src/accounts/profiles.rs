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

pub(super) fn platform_shell() -> &'static str {
    if cfg!(windows) { "cmd.exe" } else { "sh" }
}

pub(super) fn shell_flag() -> &'static str {
    if cfg!(windows) { "/C" } else { "-c" }
}

pub(super) fn base_command(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Command {
    let mut cmd = Command::new(platform_shell());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
        // Asegura que los CLIs recién instalados en esta misma sesión (`npm -g`, `winget` Node/agy)
        // sean visibles de inmediato sin reiniciar Cockpit ni Windows.
        let mut extra_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            extra_dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            extra_dirs.push(PathBuf::from(local).join("agy").join("bin"));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            extra_dirs.push(PathBuf::from(home).join(".local").join("bin"));
        }
        extra_dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));
        let cur_path = std::env::var("PATH").unwrap_or_default();
        let cur_low = cur_path.to_ascii_lowercase();
        let mut prepends: Vec<String> = Vec::new();
        for dir in extra_dirs {
            if dir.is_dir() {
                let s = dir.to_string_lossy().to_string();
                if !cur_low.contains(&s.to_ascii_lowercase()) {
                    prepends.push(s);
                }
            }
        }
        if !prepends.is_empty() {
            cmd.env("PATH", format!("{};{cur_path}", prepends.join(";")));
        }
    }
    for (k, v) in env_for(kind, profile) {
        cmd.env(k, v);
    }
    if let Some(p) = proxy {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
    }
    cmd
}

pub(super) fn login_line(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "claude auth login --claudeai",
        AgentKind::CodexCli => "codex login",
        AgentKind::Antigravity => "agy",
        AgentKind::OpenCode => "opencode auth login",
    }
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
                let _ = std::fs::write(&path, out);
            }
        }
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
    #[cfg(windows)]
    {
        let mut extra_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            extra_dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            extra_dirs.push(PathBuf::from(local).join("agy").join("bin"));
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            extra_dirs.push(PathBuf::from(home).join(".local").join("bin"));
        }
        extra_dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));
        let cur_path = std::env::var("PATH").unwrap_or_default();
        let cur_low = cur_path.to_ascii_lowercase();
        let mut prepends: Vec<String> = Vec::new();
        for dir in extra_dirs {
            if dir.is_dir() {
                let s = dir.to_string_lossy().to_string();
                if !cur_low.contains(&s.to_ascii_lowercase()) {
                    prepends.push(s);
                }
            }
        }
        if !prepends.is_empty() {
            cmd.env("PATH", format!("{};{cur_path}", prepends.join(";")));
        }
    }
    for (k, v) in env_for(kind, profile) {
        cmd.env(k, v);
    }
    if let Some(p) = proxy {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = cmd.output().map_err(|e| e.to_string())?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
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
