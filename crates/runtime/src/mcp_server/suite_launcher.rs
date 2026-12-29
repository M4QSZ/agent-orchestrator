//! Auto-launch multiplataforma (Windows/macOS/Linux) y handshake IPC para apps de Cockpit Suite.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::bridges::detect_cockpit_repo_root;
use crate::suite_prefs::{SUITE_APP_IDS, normalize_suite_app_id, read_suite_live_config};

use super::suite_live::discover_live_app_names_fast;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuiteAppStatus {
    Live,
    Installed(PathBuf),
    NotDetected,
}

fn bin_name(app_id: &str) -> String {
    if cfg!(target_os = "windows") { format!("{app_id}.exe") } else { app_id.to_string() }
}

/// Resuelve el binario desktop de `inertia`, `cluster`, `orbit` o `kepler` en Windows, macOS y Linux.
pub fn suite_app_binary(app_id: &str) -> Option<PathBuf> {
    let id = normalize_suite_app_id(app_id);
    if id.is_empty() {
        return None;
    }
    let env_key = format!("COCKPIT_SUITE_BIN_{}", id.to_ascii_uppercase());
    if let Ok(raw) = std::env::var(&env_key) {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return None;
        }
        let p = PathBuf::from(trimmed);
        return p.is_file().then_some(p);
    }

    let exe_name = bin_name(&id);
    let mut candidates = Vec::new();
    if let Ok(cur) = std::env::current_exe()
        && let Some(dir) = cur.parent()
    {
        candidates.push(dir.join(&exe_name));
    }
    if let Some(root) = detect_cockpit_repo_root() {
        for sub in ["Agenda-Equipo", ".."] {
            let base = root.join(sub);
            for rel in [
                format!("{id}/target/release-fast/{exe_name}"),
                format!("{id}/target/release/{exe_name}"),
                format!("target/release-fast/{exe_name}"),
                format!("target/release/{exe_name}"),
                #[cfg(target_os = "windows")]
                format!("target/x86_64-pc-windows-msvc/release/{exe_name}"),
            ] {
                candidates.push(base.join(rel));
            }
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("agent-orchestrator/bin").join(&exe_name));
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        let app_cap = format!("{}{}", id[..1].to_ascii_uppercase(), &id[1..]);
        candidates.push(PathBuf::from(format!("/Applications/{app_cap}.app/Contents/MacOS/{id}")));
        candidates.push(PathBuf::from(&home).join("Applications").join(format!("{app_cap}.app/Contents/MacOS/{id}")));
        candidates.push(PathBuf::from(home).join("Library/Application Support/agent-orchestrator/bin").join(&exe_name));
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(&home).join(".local/bin").join(&exe_name));
        candidates.push(PathBuf::from(home).join(".local/share/agent-orchestrator/bin").join(&exe_name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn detect_app_status(app_id: &str, live_apps: &[String]) -> SuiteAppStatus {
    let key = normalize_suite_app_id(app_id);
    if live_apps.iter().any(|a| normalize_suite_app_id(a) == key) {
        SuiteAppStatus::Live
    } else if let Some(bin) = suite_app_binary(&key) {
        SuiteAppStatus::Installed(bin)
    } else {
        SuiteAppStatus::NotDetected
    }
}

fn launch_suite_app(app_id: &str) -> Result<PathBuf, String> {
    let bin = suite_app_binary(app_id)
        .ok_or_else(|| format!("Suite app binary '{app_id}' not found"))?;
    let mut cmd = Command::new(&bin);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", bin.display()))?;
    Ok(bin)
}

/// Si la app no está viva en `suite_live_dir()`, la lanza y espera handshake `SuiteIpcServer`.
pub fn ensure_live_app_ready(app_id: &str, timeout: Duration) -> Result<bool, String> {
    let key = normalize_suite_app_id(app_id);
    if discover_live_app_names_fast().iter().any(|a| normalize_suite_app_id(a) == key) {
        return Ok(false);
    }
    let _ = launch_suite_app(&key)?;
    let start = Instant::now();
    while start.elapsed() < timeout {
        if discover_live_app_names_fast().iter().any(|a| normalize_suite_app_id(a) == key) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Err(format!("Timed out waiting for '{key}' SuiteIpcServer handshake"))
}

/// Aplica `suite_prefs`: con `show_live_window == true` siempre asegura la ventana en vivo e inyecta `_live_view`;
/// con `false` nunca abre ventana ni permite vista/animación en vivo.
pub fn prepare_live_args(args: &Value) -> Value {
    let Some(app) = args.get("app").and_then(Value::as_str) else { return args.clone(); };
    let app_key = normalize_suite_app_id(app);
    if !SUITE_APP_IDS.contains(&app_key.as_str()) {
        return args.clone();
    }
    let prefs = read_suite_live_config().prefs_for(&app_key);
    let mut out = args.clone();
    let Some(root) = out.as_object_mut() else { return out; };
    if app_key != app.trim().to_ascii_lowercase() {
        root.insert("app".into(), json!(app_key));
    }
    if !prefs.show_live_window {
        if let Some(map) = root.get_mut("args").and_then(Value::as_object_mut) {
            map.remove("_live_view");
            if map.get("wow").and_then(Value::as_bool) == Some(true) {
                map.insert("wow".into(), json!(false));
            }
        }
        return out;
    }
    let _ = ensure_live_app_ready(&app_key, Duration::from_secs(8));
    if let Some(map) = root.entry("args").or_insert_with(|| json!({})).as_object_mut() {
        if map.get("headless").and_then(Value::as_bool) == Some(true) {
            map.remove("headless");
        }
        map.insert("_live_view".into(), prefs.to_live_view_json());
    }
    out
}
