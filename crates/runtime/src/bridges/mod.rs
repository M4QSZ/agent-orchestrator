//! Puentes MCP ("Bridges"): integraciones 1-clic (bases de datos, Roblox Studio, Blender,
//! navegador, control de escritorio), conexiones personalizadas en `custom-bridges.json` y el
//! servidor MCP integrado `cockpit` (`orchestrator-ui --mcp-bridge`).

mod catalog;
mod hidden_console;
mod hints;
pub mod mcp_gate;
mod oauth;
mod servers;
mod storage;
mod sync;
mod sync_clients;
mod tools;
mod types;

#[cfg(test)]
mod tests;

pub use catalog::CATALOG;
pub use hints::{
    active_bridge_guardrail_hint, cli_anything_prompt_hint, cli_anything_prompt_hint_from_list,
    cockpit_self_config_hint, discover_cli_anything_in_dirs, discover_cli_anything_tools,
    minify_mcp_description, token_saving_bridge_hint,
};
pub use oauth::{
    cli_bridge_auth, has_oauth_token, is_oauth_remote_bridge, oauth_bridge_url, oauth_login_bridge_blocking,
    remove_oauth_token, valid_bearer_token,
};
pub(crate) use servers::route_remote_browser_servers;
pub use servers::{
    active_servers, active_servers_filtered, active_servers_scoped, build_all_servers,
    build_servers, codex_overrides, normalize_bridge_id, servers_to_claude_json,
    servers_to_opencode_json,
};
pub use storage::{
    import_mcp_servers_json, load_custom_bridges, load_state, mcp_config_path,
    parse_mcp_servers_json, record_ai_activated_bridge, regenerate_mcp_file, remove_custom_bridge,
    save_custom_bridges, save_state, save_state_with_pc, slugify_id, take_ai_activated_bridges,
    upsert_custom_bridge,
};
#[cfg(windows)]
pub(crate) use hidden_console::agent_hidden_exec_shim;
pub(crate) use hidden_console::hidden_console_command;
pub use mcp_gate::wrap_stdio_bridge_gated;
pub use sync::{
    run_exec_hidden, sanitize_antigravity_mcp_config, sync_to_antigravity,
    wrap_windows_stdio_hidden,
};
#[cfg(windows)]
pub(crate) use tools::sync_webview_loader;
pub(crate) use tools::find_uvx_exe;
#[cfg(not(target_os = "macos"))]
pub(crate) use tools::stable_cockpit_mcp_target;
#[cfg(windows)]
pub(crate) use tools::{stable_cockpit_exec_target, stable_cockpit_shim_target, sync_stable_binary};
pub use tools::{
    CHROME_WORK_CDP_PORT, ChromeAttachMode, SCARLET_RELEASES_URL, blender_addon_installed,
    browser_work_profile_dir, chrome_cdp_preflight_summary, detect_chrome_attach_mode,
    detect_chrome_attach_mode_cached, detect_cockpit_repo_root, ffmpeg_install_hint,
    find_chrome_executable, find_ffmpeg_exe, find_ffprobe_exe, find_roblox_studio_mcp_exe,
    find_scarlet_app_exe, find_scarlet_mcp_exe, has_configurable_input, install_blender_addon,
    install_blender_mcp_autostart, is_blender_mcp_live, is_chrome_work_cdp_live,
    is_chrome_work_cdp_live_cached, is_roblox_studio_running, is_scarlet_running,
    launch_chrome_work_profile, launch_chrome_work_profile_with_url, launch_per_chat_chrome,
    launch_scarlet_app, live_bridge_status, missing_requirement, browser_chat_profile_dir,
    needs_input, personal_chrome_remote_debugging_port, playwright_work_profile_dir,
    self_heal_helper_binaries, stable_cockpit_exec_exe_path, stable_cockpit_mcp_exe_path,
    test_bridge_command,
};
pub use types::{
    Bridge, BridgeState, CustomBridge, Input, Need, ServerSpec, ServerTransport, State,
};
