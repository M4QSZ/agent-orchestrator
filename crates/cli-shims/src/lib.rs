//! Ultra-lightweight, zero-runtime-bloat shims for Cockpit:
//! - [`exec_hidden`]: Windows hidden-console + JobObject launcher & zero-spawn `COCKPIT_MCP_GATE`
//!   stub (`cockpit-exec`, ~400 KB instead of linking 24–88 MB `orchestrator-runtime`/GPUI).
//! - [`filter`]: Deterministic CLI output filter + Drain-lite + `@spill` (`cockpit-shim`, ~300 KB
//!   instead of 2.4 MB).

use std::path::PathBuf;

pub mod exec_hidden;
pub mod filter;

/// Resolves Cockpit's local app-data directory across Windows, macOS, and Linux using pure `std`.
pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("agent-orchestrator");
    }

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }
    if let Some(base) = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
    {
        return base.join("agent-orchestrator");
    }
    std::env::temp_dir().join("agent-orchestrator")
}
