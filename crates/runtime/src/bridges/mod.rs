//! Puentes MCP ("Bridges"): integraciones 1-clic (bases de datos, Roblox Studio, Blender,
//! navegador, control de escritorio), conexiones personalizadas en `custom-bridges.json` y el
//! servidor MCP integrado `cockpit` (`orchestrator-ui --mcp-bridge`).

mod catalog;
mod hints;
mod servers;
mod storage;
mod sync;
mod tools;
mod types;

#[cfg(test)]
mod tests;

pub use catalog::CATALOG;
pub use hints::{
    active_bridge_guardrail_hint, minify_mcp_description, token_saving_bridge_hint,
};
pub use servers::{
    active_servers, active_servers_filtered, active_servers_scoped, build_all_servers,
    build_servers, codex_overrides, normalize_bridge_id, servers_to_claude_json,
    servers_to_opencode_json,
};
pub use storage::{
    import_mcp_servers_json, load_custom_bridges, load_state, mcp_config_path,
    parse_mcp_servers_json, regenerate_mcp_file, remove_custom_bridge, save_custom_bridges,
    save_state, save_state_with_pc, slugify_id, upsert_custom_bridge,
};
pub use sync::{
    run_exec_hidden, sanitize_antigravity_mcp_config, sync_to_antigravity,
    wrap_windows_stdio_hidden,
};
pub(crate) use tools::find_uvx_exe;
pub use tools::{
    CHROME_WORK_CDP_PORT, blender_addon_installed, browser_work_profile_dir,
    detect_cockpit_repo_root, find_chrome_executable, find_roblox_studio_mcp_exe,
    has_configurable_input, install_blender_addon, install_blender_mcp_autostart,
    is_blender_mcp_live, is_chrome_work_cdp_live, is_roblox_studio_running,
    launch_chrome_work_profile, live_bridge_status, missing_requirement, needs_input,
    playwright_work_profile_dir, stable_cockpit_mcp_exe_path, test_bridge_command,
};
pub use types::{
    Bridge, BridgeState, CustomBridge, Input, Need, ServerSpec, ServerTransport, State,
};
