use super::*;

/// Sanea los `mcp_config.json` de Antigravity: mantiene `chrome-devtools`/`playwright` sincronizados
/// con Chrome Trabajo (`:9223`), el Chrome abierto del usuario (`DevToolsActivePort`) o perfil aislado,
/// y en Windows reescribe `npx.cmd`/`cmd.exe` para evitar ventanas de consola visibles.
pub fn sanitize_antigravity_mcp_config() {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static LAST_RUN: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    if !cfg!(test)
        && let Ok(guard) = LAST_RUN.get_or_init(|| Mutex::new(None)).lock()
        && guard.is_some_and(|at| at.elapsed() < Duration::from_secs(30))
    {
        return;
    }
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    if let Ok(mut guard) = LAST_RUN.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(Instant::now());
    }
    let home = PathBuf::from(home);
    let paths = [
        home.join(".gemini").join("config").join("mcp_config.json"),
        home.join(".gemini").join("antigravity").join("mcp_config.json"),
    ];
    let chrome_mode = if cfg!(test) {
        ChromeAttachMode::IsolatedProfile
    } else {
        detect_chrome_attach_mode()
    };
    let work_dir = browser_work_profile_dir();
    let pw_dir = playwright_work_profile_dir();
    let has_chrome = !cfg!(test) && find_chrome_executable().is_some();

    for cfg_path in paths {
        let Ok(raw) = std::fs::read_to_string(&cfg_path) else {
            continue;
        };
        let had_bom = raw.starts_with('\u{feff}');
        let clean = raw.trim_start_matches('\u{feff}');
        let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(clean) else {
            continue;
        };
        let Some(servers) = doc.get_mut("mcpServers").and_then(|v| v.as_object_mut()) else {
            continue;
        };
        let mut changed = had_bom;
        for (name, entry) in servers.iter_mut() {
            let Some(obj) = entry.as_object_mut() else {
                continue;
            };
            let cmd = obj.get("command").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mut args: Vec<String> = obj
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();

            let is_wrapped_hidden = (cmd.to_ascii_lowercase().contains("cockpit-mcp")
                || cmd.to_ascii_lowercase().contains("orchestrator-ui"))
                && args.first().map(String::as_str) == Some("--exec-hidden")
                && args.len() >= 2;
            let (wrapped_bridge_id, inner_after_hidden) = if is_wrapped_hidden {
                crate::bridges::mcp_gate::parse_exec_hidden_args(&args[1..])
            } else {
                (None, &[][..])
            };
            let was_exec_hidden = is_wrapped_hidden && !inner_after_hidden.is_empty();

            #[cfg(not(windows))]
            {
                let (eff_cmd, eff_args) = if was_exec_hidden {
                    (inner_after_hidden[0].clone(), inner_after_hidden[1..].to_vec())
                } else {
                    (cmd.clone(), args.clone())
                };
                if let Some((node_cmd, new_args)) = resolve_unix_npx_command(&eff_cmd, &eff_args) {
                    if was_exec_hidden {
                        let mut rewrapped = Vec::with_capacity(new_args.len() + 4);
                        rewrapped.push("--exec-hidden".to_string());
                        if let Some(bid) = wrapped_bridge_id {
                            rewrapped.push("--bridge-id".to_string());
                            rewrapped.push(bid.to_string());
                        }
                        rewrapped.push(node_cmd);
                        rewrapped.extend(new_args);
                        if rewrapped != args {
                            args = rewrapped;
                            obj.insert("args".into(), serde_json::json!(&args));
                            changed = true;
                        }
                    } else if node_cmd != cmd || new_args != args {
                        obj.insert("command".into(), serde_json::json!(node_cmd));
                        args = new_args;
                        obj.insert("args".into(), serde_json::json!(&args));
                        changed = true;
                    }
                }
            }

            #[cfg(windows)]
            {
                // Si ya estaba envuelto con `cockpit-mcp.exe --exec-hidden [--bridge-id <id>] <inner_cmd> <inner_args...>`,
                // desempaquetar para que la resolución de `npx-cli.js` / caché JS también actualice entradas previas.
                let (eff_cmd, eff_args) = if was_exec_hidden {
                    (inner_after_hidden[0].clone(), inner_after_hidden[1..].to_vec())
                } else {
                    (cmd.clone(), args.clone())
                };

                if let Some((node_cmd, new_args)) = resolve_windows_npx_command(&eff_cmd, &eff_args) {
                    if was_exec_hidden {
                        let mut rewrapped = Vec::with_capacity(new_args.len() + 4);
                        rewrapped.push("--exec-hidden".to_string());
                        if let Some(bid) = wrapped_bridge_id {
                            rewrapped.push("--bridge-id".to_string());
                            rewrapped.push(bid.to_string());
                        }
                        rewrapped.push(node_cmd);
                        rewrapped.extend(new_args);
                        if rewrapped != args {
                            args = rewrapped;
                            obj.insert("args".into(), serde_json::json!(&args));
                            changed = true;
                        }
                    } else if node_cmd != cmd || new_args != args {
                        obj.insert("command".into(), serde_json::json!(node_cmd));
                        args = new_args;
                        obj.insert("args".into(), serde_json::json!(&args));
                        changed = true;
                    }
                }
                let is_roblox_bat = (name.eq_ignore_ascii_case("roblox-studio")
                    || args.iter().any(|a| a.to_ascii_lowercase().contains("roblox\\mcp.bat"))
                    || cmd.to_ascii_lowercase().contains("roblox\\mcp.bat"))
                    && (cmd.eq_ignore_ascii_case("cmd")
                        || cmd.eq_ignore_ascii_case("cmd.exe")
                        || cmd.to_ascii_lowercase().ends_with(".bat"));
                if is_roblox_bat
                    && let Some(studio_exe) = find_roblox_studio_mcp_exe()
                {
                    obj.insert("command".into(), serde_json::json!(studio_exe.to_string_lossy()));
                    args = vec!["--stdio".to_string()];
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
            }

            let is_chrome_devtools = name.eq_ignore_ascii_case("chrome-devtools")
                || args.iter().any(|a| a.to_ascii_lowercase().contains("chrome-devtools-mcp"));
            if is_chrome_devtools {
                if chrome_mode == ChromeAttachMode::IsolatedProfile {
                    let _ = std::fs::create_dir_all(&work_dir);
                }
                if reconcile_chrome_devtools_args(&mut args, chrome_mode, &work_dir) {
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
                let env_obj = obj.entry("env").or_insert_with(|| serde_json::json!({}));
                if let Some(env_map) = env_obj.as_object_mut()
                    && env_map
                        .get("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS")
                        .and_then(|v| v.as_str())
                        != Some("1")
                {
                    env_map.insert(
                        "CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS".into(),
                        serde_json::json!("1"),
                    );
                    changed = true;
                }
            }

            let is_playwright = name.eq_ignore_ascii_case("playwright")
                || args.iter().any(|a| {
                    let low = a.to_ascii_lowercase();
                    low.contains("@playwright/mcp") || low.contains("@playwright\\mcp")
                });
            if is_playwright {
                let pw_mode = crate::bridges::tools::playwright_attach_mode(chrome_mode);
                if pw_mode == ChromeAttachMode::IsolatedProfile {
                    let _ = std::fs::create_dir_all(&pw_dir);
                }
                if reconcile_playwright_args(&mut args, pw_mode, &pw_dir, has_chrome) {
                    obj.insert("args".into(), serde_json::json!(&args));
                    changed = true;
                }
            }

            #[cfg(windows)]
            if name.eq_ignore_ascii_case("cockpit") {
                let stable = stable_cockpit_mcp_target();
                let cmd_low = cmd.to_ascii_lowercase();
                if stable.is_file()
                    && cmd_low.contains("orchestrator-ui")
                    && !cmd_low.contains("cockpit-mcp")
                {
                    obj.insert("command".into(), serde_json::json!(stable.to_string_lossy()));
                    changed = true;
                }
                let current_timeout = obj.get("timeoutSeconds").and_then(|v| v.as_i64()).unwrap_or(0);
                if (current_timeout > 0 && current_timeout < 600) || current_timeout == 0 {
                    obj.insert("timeoutSeconds".into(), serde_json::json!(600));
                    changed = true;
                }
            } else {
                let exec_target = crate::bridges::tools::stable_cockpit_exec_target();
                let stable = if exec_target.is_file() {
                    exec_target.clone()
                } else {
                    stable_cockpit_mcp_target()
                };
                let cur_cmd = obj
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cur_low = cur_cmd.to_ascii_lowercase();
                if let Some((wrapped_cmd, wrapped_args)) =
                    crate::bridges::mcp_gate::wrap_stdio_bridge_gated(name, &cur_cmd, &args, &stable)
                {
                    obj.insert("command".into(), serde_json::json!(wrapped_cmd));
                    obj.insert("args".into(), serde_json::json!(&wrapped_args));
                    changed = true;
                } else if (cur_low.contains("cockpit-mcp") || cur_low.contains("cockpit-exec"))
                    && args.first().map(String::as_str) == Some("--exec-hidden")
                {
                    // Migrate heavy `cockpit-mcp.exe --exec-hidden` wrappers to lightweight `cockpit-exec.exe`
                    // whenever available, and upgrade legacy `--exec-hidden <cmd>` to include `--bridge-id`.
                    if cur_low.contains("cockpit-mcp") && exec_target.is_file() {
                        obj.insert("command".into(), serde_json::json!(exec_target.to_string_lossy()));
                        changed = true;
                    }
                    if args.get(1).map(String::as_str) != Some("--bridge-id") && args.len() >= 2 {
                        let mut upgraded = Vec::with_capacity(args.len() + 2);
                        upgraded.push("--exec-hidden".to_string());
                        upgraded.push("--bridge-id".to_string());
                        upgraded.push(name.to_string());
                        upgraded.extend(args[1..].iter().cloned());
                        obj.insert("args".into(), serde_json::json!(&upgraded));
                        changed = true;
                    }
                }
            }
            #[cfg(not(windows))]
            if name.eq_ignore_ascii_case("cockpit") {
                let cmd_low = cmd.to_ascii_lowercase();
                if cmd_low.contains("cockpit-mcp")
                    && let Some(direct_exe) = crate::bridges::tools::stable_cockpit_mcp_exe_path()
                    && direct_exe.to_string_lossy().as_ref() != cmd.as_str()
                {
                    obj.insert("command".into(), serde_json::json!(direct_exe.to_string_lossy()));
                    changed = true;
                }
                let current_timeout = obj.get("timeoutSeconds").and_then(|v| v.as_i64()).unwrap_or(0);
                if (current_timeout > 0 && current_timeout < 600) || current_timeout == 0 {
                    obj.insert("timeoutSeconds".into(), serde_json::json!(600));
                    changed = true;
                }
            } else if let Some(direct_exe) = crate::bridges::tools::stable_cockpit_exec_exe_path() {
                let cur_cmd = obj
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let cur_low = cur_cmd.to_ascii_lowercase();
                if let Some((wrapped_cmd, wrapped_args)) =
                    crate::bridges::mcp_gate::wrap_stdio_bridge_gated(name, &cur_cmd, &args, &direct_exe)
                {
                    obj.insert("command".into(), serde_json::json!(wrapped_cmd));
                    obj.insert("args".into(), serde_json::json!(&wrapped_args));
                    changed = true;
                } else if cur_low.contains("cockpit-mcp")
                    && direct_exe.to_string_lossy().to_ascii_lowercase().contains("cockpit-exec")
                    && args.first().map(String::as_str) == Some("--exec-hidden")
                {
                    obj.insert("command".into(), serde_json::json!(direct_exe.to_string_lossy()));
                    changed = true;
                }
            }
        }
        if servers.contains_key("roblox-studio") && servers.remove("Roblox_Studio").is_some() {
            changed = true;
        }
        if changed && let Ok(pretty) = serde_json::to_string_pretty(&doc) {
            let _ = std::fs::write(&cfg_path, pretty);
        }
    }
}
