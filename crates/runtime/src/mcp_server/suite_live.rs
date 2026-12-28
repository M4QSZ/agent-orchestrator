//! Open-source Cockpit sidecar hook for Cockpit Suite native live IPC (`cockpit_suite_live`).
//!
//! This module contains NO private keys or proprietary protocol code. It discovers and invokes
//! the optional `cockpit-suite-bridge` sidecar shipped with official Cockpit Suite builds to
//! communicate natively with live Inertia, Orbit, Tess, and Kepler desktop apps across
//! Windows, Linux, and macOS.

use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use super::{err_text, ok_text};

#[cfg(target_os = "windows")]
const BRIDGE_EXE: &str = "cockpit-suite-bridge.exe";
#[cfg(not(target_os = "windows"))]
const BRIDGE_EXE: &str = "cockpit-suite-bridge";

/// Cross-platform discovery directory for live Cockpit Suite app descriptors.
pub(crate) fn suite_live_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("COCKPIT_SUITE_LIVE_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.trim().is_empty()
        {
            return PathBuf::from(local).join("cockpit-suite").join("live");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("cockpit-suite")
                .join("live");
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("cockpit-suite").join("live");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("cockpit-suite")
                .join("live");
        }
    }
    std::env::temp_dir().join("cockpit-suite-live")
}

/// Locates the private `cockpit-suite-bridge` sidecar binary if installed.
pub(crate) fn bridge_binary_path() -> Option<PathBuf> {
    if let Ok(override_bin) = std::env::var("COCKPIT_SUITE_BRIDGE_BIN") {
        let trimmed = override_bin.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return None;
        }
        let p = PathBuf::from(trimmed);
        return p.is_file().then_some(p);
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(BRIDGE_EXE);
        if sibling.is_file() {
            return Some(sibling);
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA")
            && !local.trim().is_empty()
        {
            let p = PathBuf::from(local)
                .join("agent-orchestrator")
                .join("bin")
                .join(BRIDGE_EXE);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            let p = PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("agent-orchestrator")
                .join("bin")
                .join(BRIDGE_EXE);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            let p1 = PathBuf::from(&home)
                .join(".local")
                .join("share")
                .join("agent-orchestrator")
                .join("bin")
                .join(BRIDGE_EXE);
            if p1.is_file() {
                return Some(p1);
            }
            let p2 = PathBuf::from(home)
                .join(".local")
                .join("bin")
                .join(BRIDGE_EXE);
            if p2.is_file() {
                return Some(p2);
            }
        }
    }

    None
}

pub(crate) fn is_suite_bridge_installed() -> bool {
    bridge_binary_path().is_some()
}

/// Fast non-spawning scan of live Cockpit Suite apps (`inertia`, `orbit`, `tess`, `kepler`).
pub fn discover_live_app_names_fast() -> Vec<String> {
    let dir = suite_live_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut apps = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(app) = val.get("app").and_then(Value::as_str) else {
            continue;
        };
        let Some(port) = val.get("port").and_then(Value::as_u64) else {
            continue;
        };
        if port == 0 || port > u16::MAX as u64 {
            continue;
        }
        let addr: SocketAddr = ([127, 0, 0, 1], port as u16).into();
        if TcpStream::connect_timeout(&addr, Duration::from_millis(45)).is_ok() {
            apps.push(app.to_string());
        }
    }
    apps.sort();
    apps.dedup();
    apps
}

/// Invokes `cockpit-suite-bridge --stdin` to execute a live native IPC request.
pub(super) fn handle_suite_live(args: &Value) -> Value {
    let Some(bin) = bridge_binary_path() else {
        return err_text(
            "Cockpit Suite native IPC bridge (`cockpit-suite-bridge`) is not installed. \
             Install an official Cockpit Suite release for native live IPC with Inertia, Orbit, Tess, and Kepler, \
             or fall back to standard third-party MCP (`inertia --mcp`, `obliterate --mcp`)."
                .into(),
        );
    };

    let mut cmd = Command::new(&bin);
    cmd.arg("--stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return err_text(format!(
                "Failed to spawn cockpit-suite-bridge ({}): {err}",
                bin.display()
            ));
        }
    };

    let effective_args = super::suite_launcher::prepare_live_args(args);
    let payload = serde_json::to_vec(&effective_args).unwrap_or_else(|_| b"{}".to_vec());
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&payload);
    }

    match child.wait_with_output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                ok_text(if stdout.is_empty() {
                    json!({"ok": true}).to_string()
                } else {
                    stdout
                })
            } else if !stdout.is_empty() {
                err_text(stdout)
            } else if !stderr.is_empty() {
                err_text(stderr)
            } else {
                err_text(format!("cockpit-suite-bridge exited with {}", out.status))
            }
        }
        Err(err) => err_text(format!("cockpit-suite-bridge wait failed: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn missing_bridge_returns_clear_fallback_message() {
        let _guard = ENV_LOCK.lock().unwrap();
        unsafe {
            std::env::set_var("COCKPIT_SUITE_BRIDGE_BIN", "none");
        }
        assert!(!is_suite_bridge_installed());
        let res = handle_suite_live(&json!({"app": "discover"}));
        assert_eq!(res["isError"], true);
        let text = res["content"][0]["text"].as_str().unwrap_or("");
        assert!(text.contains("cockpit-suite-bridge"));
        unsafe {
            std::env::remove_var("COCKPIT_SUITE_BRIDGE_BIN");
        }
    }

    #[test]
    fn fast_discovery_ignores_stale_ports() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("cockpit-suite-live-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join("inertia.json"),
            r#"{"app":"inertia","port":1,"pid":999999}"#,
        );
        unsafe {
            std::env::set_var("COCKPIT_SUITE_LIVE_DIR", &dir);
        }
        assert!(discover_live_app_names_fast().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        unsafe {
            std::env::remove_var("COCKPIT_SUITE_LIVE_DIR");
        }
    }

    #[test]
    fn headless_mode_does_not_auto_launch_or_inject_live_view() {
        let _guard = ENV_LOCK.lock().unwrap();
        let mut cfg = crate::suite_prefs::SuiteLiveConfig::default();
        cfg.set_for("inertia", crate::suite_prefs::SuiteAppLivePrefs {
            show_live_window: false,
            ..Default::default()
        });
        let _ = crate::suite_prefs::save_suite_live_config(&cfg);
        let input = json!({"app": "inertia", "op": "dsl", "args": {"script": "scene \"T\" {}"}});
        let prepared = super::super::suite_launcher::prepare_live_args(&input);
        assert_eq!(prepared, input);
        assert!(prepared["args"].get("_live_view").is_none());
    }
}
