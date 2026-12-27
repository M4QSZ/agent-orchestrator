//! Sincronización de servidores MCP con Antigravity (`agy`) y OpenCode (`opencode.jsonc`),
//! más saneamiento en Windows para evitar ventanas visibles de `cmd.exe`.

use std::path::PathBuf;

use super::catalog::CATALOG;
use super::servers::{active_servers, opencode_servers};
use super::tools::{
    CHROME_WORK_CDP_PORT, ChromeAttachMode, browser_work_profile_dir, detect_chrome_attach_mode,
    find_chrome_executable, playwright_work_profile_dir,
};
#[cfg(windows)]
use super::tools::{find_roblox_studio_mcp_exe, stable_cockpit_mcp_target};
use super::types::{ServerSpec, ServerTransport, State};

mod browser_args;
mod npx;
mod opencode;
mod sanitize;

pub(in crate::bridges) use browser_args::{reconcile_chrome_devtools_args, reconcile_playwright_args};
#[cfg(all(windows, test))]
pub(in crate::bridges) use npx::find_windows_node_and_npx;
#[cfg(windows)]
pub(in crate::bridges) use npx::resolve_windows_npx_command;
#[cfg(not(windows))]
pub(in crate::bridges) use npx::resolve_unix_npx_command;
pub(in crate::bridges) use opencode::sync_opencode_config_mcp;
pub use sanitize::sanitize_antigravity_mcp_config;

/// Mantiene `~/.gemini/config/mcp_config.json` sincronizado con Cockpit y puentes activos,
/// eliminando cualquier BOM UTF-8 (`\u{feff}`) porque el parser Go de `agy` lo rechaza.
pub(super) fn sync_antigravity_config_mcp(state: &State, servers: &[ServerSpec]) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let cfg_dir = PathBuf::from(home).join(".gemini").join("config");
    let cfg_path = cfg_dir.join("mcp_config.json");

    let mut root = match std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
    {
        Some(serde_json::Value::Object(obj)) => serde_json::Value::Object(obj),
        _ => serde_json::json!({ "mcpServers": {} }),
    };

    let Some(root_obj) = root.as_object_mut() else {
        return;
    };
    let entry = root_obj
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !entry.is_object() {
        *entry = serde_json::json!({});
    }
    let Some(map) = entry.as_object_mut() else {
        return;
    };

    for b in CATALOG {
        let enabled = state.get(b.id).is_some_and(|s| s.enabled);
        if !enabled {
            map.remove(b.id);
        }
    }

    for s in servers {
        let val = match &s.transport {
            ServerTransport::Stdio { command, args, env } => {
                #[cfg(windows)]
                let shim_opt = {
                    let exec_target = super::tools::stable_cockpit_exec_target();
                    if exec_target.is_file() {
                        Some(exec_target)
                    } else {
                        super::tools::stable_cockpit_exec_exe_path()
                            .or_else(|| Some(stable_cockpit_mcp_target()))
                    }
                };
                #[cfg(not(windows))]
                let shim_opt = super::tools::stable_cockpit_exec_exe_path();
                let (eff_cmd, eff_args) = if !s.id.eq_ignore_ascii_case("cockpit")
                    && let Some(shim) = shim_opt.as_deref()
                    && let Some((wrapped_cmd, wrapped_args)) =
                        super::mcp_gate::wrap_stdio_bridge_gated(&s.id, command, args, shim)
                {
                    (wrapped_cmd, wrapped_args)
                } else {
                    (command.clone(), args.clone())
                };

                let mut obj = serde_json::Map::new();
                obj.insert("command".into(), serde_json::json!(eff_cmd));
                obj.insert("args".into(), serde_json::json!(eff_args));
                if !env.is_empty() {
                    let env_map: serde_json::Map<String, serde_json::Value> = env
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("env".into(), serde_json::Value::Object(env_map));
                }
                serde_json::Value::Object(obj)
            }
            ServerTransport::Http { url, headers } => {
                let mut obj = serde_json::Map::new();
                obj.insert("serverUrl".into(), serde_json::json!(url));
                if !headers.is_empty() {
                    let hmap: serde_json::Map<String, serde_json::Value> = headers
                        .iter()
                        .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                        .collect();
                    obj.insert("headers".into(), serde_json::Value::Object(hmap));
                }
                serde_json::Value::Object(obj)
            }
        };
        map.insert(s.id.clone(), val);
    }

    if map.contains_key("roblox-studio") {
        map.remove("Roblox_Studio");
    }

    let _ = std::fs::create_dir_all(&cfg_dir);
    if let Ok(pretty) = serde_json::to_string_pretty(&root) {
        let write_if_changed = |target: &std::path::Path| {
            if std::fs::read_to_string(target).ok().as_deref() != Some(pretty.as_str()) {
                let _ = std::fs::write(target, &pretty);
            }
        };
        write_if_changed(&cfg_path);
        // Also keep ~/.gemini/antigravity/mcp_config.json in sync when Antigravity IDE/App is installed.
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let agy_dir = PathBuf::from(home).join(".gemini").join("antigravity");
            if agy_dir.is_dir() {
                write_if_changed(&agy_dir.join("mcp_config.json"));
            }
        }
    }
}

/// Envuelve un binario stdio MCP de consola Windows (`uvx.exe`, `StudioMCP.exe`, `node.exe`, …)
/// a través del shim GUI `cockpit-mcp.exe --exec-hidden <exe> [args...]` para evitar parpadeos de consola.
pub fn wrap_windows_stdio_hidden(
    command: &str,
    args: &[String],
    shim_exe: &std::path::Path,
) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    if trimmed.is_empty() || !shim_exe.is_file() {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("cockpit-exec")
        || low.contains("cockpit-mcp")
        || low.contains("orchestrator-ui")
        || args.first().map(String::as_str) == Some("--exec-hidden")
    {
        return None;
    }
    let mut wrapped = Vec::with_capacity(args.len() + 2);
    wrapped.push("--exec-hidden".to_string());
    wrapped.push(trimmed.to_string());
    wrapped.extend(args.iter().cloned());
    Some((shim_exe.to_string_lossy().to_string(), wrapped))
}

/// Lanzador stdio sin consola (`cockpit-mcp.exe --exec-hidden <program> [args...]`) con consola
/// privada oculta desde el frame 0 (`CREATE_NEW_CONSOLE` + `SW_HIDE`, heredada a nietos sin flash)
/// y Job Object `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` en Windows para evitar procesos MCP huérfanos.
pub fn run_exec_hidden(args: &[String]) -> i32 {
    let (explicit_bridge_id, inner_args) = super::mcp_gate::parse_exec_hidden_args(args);
    let Some(program) = inner_args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return 2;
    };
    let effective_bridge = explicit_bridge_id
        .map(str::to_string)
        .or_else(|| {
            super::mcp_gate::infer_mcp_bridge_id(program, &inner_args[1..]).map(str::to_string)
        });
    if let Some(bridge_id) = effective_bridge
        && super::mcp_gate::should_gate_bridge(&bridge_id)
    {
        return super::mcp_gate::run_gated_mcp_stub(&bridge_id);
    }
    #[cfg(windows)]
    if let Some(child) = super::hidden_console::spawn_with_hidden_console(program, &inner_args[1..]) {
        use std::os::windows::io::AsRawHandle;
        use std::sync::{Arc, Mutex};

        let child_pid = child.pid;
        let job_guard = run_exec_hidden::attach_kill_on_close_job_raw_handle(
            child.handle.as_raw_handle(),
        );
        if !run_exec_hidden::has_cockpit_gui_ancestor() {
            crate::pc_control::start_windows_console_suppressor();
        }
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        run_exec_hidden::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                let _ = crate::resource_guard::kill_pid_tree(child_pid);
            }
            std::process::exit(0);
        });
        let code = child.wait().unwrap_or(1);
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            let _ = crate::resource_guard::kill_pid_tree(child_pid);
        }
        drop(guard);
        return code;
    }

    let mut cmd = std::process::Command::new(program);
    cmd.args(&inner_args[1..])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return 127;
    };
    #[cfg(windows)]
    let job = {
        use std::sync::{Arc, Mutex};

        let child_pid = child.id();
        let job_guard = run_exec_hidden::attach_kill_on_close_job(&child);
        if !run_exec_hidden::has_cockpit_gui_ancestor() {
            crate::pc_control::start_windows_console_suppressor();
        }
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        run_exec_hidden::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                let _ = crate::resource_guard::kill_pid_tree(child_pid);
            }
            std::process::exit(0);
        });
        job
    };
    let status = child.wait();
    #[cfg(windows)]
    {
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            let _ = crate::resource_guard::kill_pid_tree(child.id());
        }
        drop(guard);
    }
    match status {
        Ok(status) => status.code().unwrap_or(0),
        Err(_) => 1,
    }
}

/// Windows process lifetime helpers shared by the stdio launcher and agent runners.
#[cfg(windows)]
pub mod run_exec_hidden;

/// Registra los puentes activos en Antigravity CLI ejecutando `agy mcp add`.
pub fn sync_to_antigravity(allow_pc_control: bool) -> Result<String, String> {
    sanitize_antigravity_mcp_config();
    let servers = active_servers(true, allow_pc_control);
    let mut count = 0usize;
    for s in servers {
        let mut agy_args = vec!["mcp".into(), "add".into()];
        match s.transport {
            ServerTransport::Stdio { command, args, env } => {
                agy_args.push("--type".to_string());
                agy_args.push("stdio".to_string());
                for (k, v) in env {
                    agy_args.push("--env".to_string());
                    agy_args.push(format!("{k}={v}"));
                }
                agy_args.push(s.id.clone());
                agy_args.push(command);
                agy_args.extend(args);
            }
            ServerTransport::Http { url, headers } => {
                agy_args.push("--type".to_string());
                agy_args.push("http".to_string());
                for (k, v) in headers {
                    agy_args.push("--header".to_string());
                    agy_args.push(format!("{k}: {v}"));
                }
                agy_args.push(s.id.clone());
                agy_args.push(url);
            }
        }
        let (program, args) = crate::agent_runner::resolve_executable_for_pty("agy", &agy_args);
        let mut cmd = std::process::Command::new(program);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(o) if o.status.success() => count += 1,
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                if !err.is_empty() {
                    return Err(format!("agy mcp add `{}` failed: {err}", s.id));
                }
            }
            Err(e) => return Err(format!("Failed running `agy mcp add`: {e}")),
        }
    }
    Ok(format!("Sincronizados {count} puentes con Antigravity"))
}
