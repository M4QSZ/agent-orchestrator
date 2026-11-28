//! Despacho de herramientas de gestión de puentes MCP, habilidades `/skills` y modelos custom.

use super::*;

pub(super) fn dispatch_bridge_tool(name: &str, args: &Value, allow_pc_control: bool) -> Value {
    match name {
        "cockpit_list_connections" => {
            let state = bridges::load_state();
            let bridge_rows: Vec<Vec<String>> = bridges::CATALOG
                .iter()
                .map(|b| {
                    let st = state.get(b.id);
                    let enabled = st.is_some_and(|s| s.enabled);
                    let configured = st.is_some_and(|s| !s.value.trim().is_empty());
                    let missing = missing_requirement(b).unwrap_or_default();
                    let live = bridges::live_bridge_status(b.id, enabled);
                    vec![
                        b.id.to_string(),
                        b.category.to_string(),
                        if enabled { "on" } else { "off" }.to_string(),
                        live,
                        if configured { "cfg" } else { "-" }.to_string(),
                        missing,
                    ]
                })
                .collect();
            let custom_rows: Vec<Vec<String>> = bridges::load_custom_bridges()
                .into_iter()
                .map(|c| {
                    vec![
                        c.name,
                        if c.enabled { "on" } else { "off" }.to_string(),
                        c.kind,
                    ]
                })
                .collect();
            let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
            let skill_rows: Vec<Vec<String>> = skills::discover_skills(&cwd)
                .into_iter()
                .map(|s| vec![s.name, s.source.to_string(), s.description.chars().take(64).collect()])
                .collect();
            let mut out = format!(
                "pc_control: {}\n{}\n",
                if allow_pc_control { "on" } else { "off" },
                to_toon_table("bridges", &["id", "cat", "st", "live", "cfg", "missing"], &bridge_rows),
            );
            if !custom_rows.is_empty() {
                out.push('\n');
                out.push_str(&to_toon_table("custom", &["name", "st", "transport"], &custom_rows));
                out.push('\n');
            }
            if !skill_rows.is_empty() {
                out.push('\n');
                out.push_str(&to_toon_table("skills", &["name", "src", "desc"], &skill_rows));
            }
            ok_text(out.trim_end().to_string())
        }
        "cockpit_add_connection" => {
            let Some(conn_name) = args.get("name").and_then(|v| v.as_str()) else {
                return err_text("Missing `name`".into());
            };
            let Some(target) = args.get("command_or_url").and_then(|v| v.as_str()) else {
                return err_text("Missing `command_or_url`".into());
            };
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| if target.starts_with("http") { "http" } else { "stdio" })
                .to_string();
            let cmd_args: Vec<String> = args
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let mut env_map = BTreeMap::new();
            if let Some(obj) = args.get("env").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if let Some(val) = v.as_str() {
                        env_map.insert(k.clone(), val.to_string());
                    }
                }
            }
            let id = slugify_id(conn_name);
            let bridge = CustomBridge {
                id: id.clone(),
                name: conn_name.to_string(),
                description: args
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                kind,
                command_or_url: target.to_string(),
                args: cmd_args,
                env: env_map,
                enabled: true,
            };
            match bridges::upsert_custom_bridge(bridge) {
                Ok(()) => ok_text(format!(
                    "Connection `{conn_name}` (id `{id}`) added and enabled in the app. Note: active new MCP servers take effect on the next turn in Claude/Codex (or run `cockpit_sync_antigravity` for Antigravity)."
                )),
                Err(e) => err_text(e),
            }
        }
        "cockpit_toggle_bridge" => {
            let Some(raw_id) = args.get("id").and_then(|v| v.as_str()) else {
                return err_text("Missing `id`".into());
            };
            let Some(enabled) = args.get("enabled").and_then(|v| v.as_bool()) else {
                return err_text("Missing `enabled`".into());
            };
            let val = args.get("value").and_then(|v| v.as_str());
            let norm_id = bridges::normalize_bridge_id(raw_id);

            if let Some(b) = bridges::CATALOG
                .iter()
                .find(|b| b.id == raw_id || b.id == norm_id)
            {
                if enabled && let Some(why) = missing_requirement(b) {
                    return err_text(format!("Cannot enable `{}`: {why}", b.name));
                }
                let mut st = bridges::load_state();
                let entry = st.entry(b.id.to_string()).or_insert_with(BridgeState::default);
                if let Some(v) = val {
                    entry.value = v.to_string();
                }
                if enabled && bridges::needs_input(b) && entry.value.trim().is_empty() {
                    return err_text(format!("`{}` requires a `value` parameter", b.name));
                }
                entry.enabled = enabled;
                match bridges::save_state_with_pc(&st, allow_pc_control) {
                    Ok(()) => ok_text(format!(
                        "Bridge `{}` (`{}`) {} cleanly. Takes effect on the next turn.",
                        b.name,
                        b.id,
                        if enabled { "enabled" } else { "disabled" }
                    )),
                    Err(e) => err_text(e),
                }
            } else {
                let mut custom = bridges::load_custom_bridges();
                if let Some(c) = custom.iter_mut().find(|c| c.id == raw_id || c.id == norm_id) {
                    c.enabled = enabled;
                    match bridges::save_custom_bridges(&custom) {
                        Ok(()) => ok_text(format!("Custom connection `{raw_id}` updated.")),
                        Err(e) => err_text(e),
                    }
                } else {
                    err_text(format!("Unknown bridge id `{raw_id}`"))
                }
            }
        }
        "cockpit_use_skill" => {
            let Some(raw_name) = args.get("name").and_then(|v| v.as_str()) else {
                return err_text("Missing `name`".into());
            };
            let clean = raw_name.trim().trim_start_matches('/');
            let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
            if let Some(body) = skills::expand_named_skill(clean, &cwd) {
                ok_text(body)
            } else {
                let avail: Vec<String> = skills::discover_skills(&cwd)
                    .into_iter()
                    .map(|s| s.name)
                    .collect();
                err_text(format!(
                    "Skill `{clean}` not found. Available skills: {}",
                    if avail.is_empty() { "(none)".into() } else { avail.join(", ") }
                ))
            }
        }
        "cockpit_remove_connection" => {
            let Some(id) = args.get("id").and_then(|v| v.as_str()) else {
                return err_text("Missing `id`".into());
            };
            match bridges::remove_custom_bridge(id) {
                Ok(true) => ok_text(format!("Removed custom connection `{id}`.")),
                Ok(false) => err_text(format!("Custom connection `{id}` not found.")),
                Err(e) => err_text(e),
            }
        }
        "cockpit_save_skill" => {
            let Some(raw_name) = args.get("name").and_then(|v| v.as_str()) else {
                return err_text("Missing `name`".into());
            };
            let Some(instructions) = args.get("instructions").and_then(|v| v.as_str()) else {
                return err_text("Missing `instructions`".into());
            };
            let slug = slugify_id(raw_name);
            let desc = args
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("Saved by AI inside Orchestrator")
                .replace('"', "'");
            let dir = skills::skills_dir().join(&slug);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return err_text(e.to_string());
            }
            let content = format!("---\nname: {slug}\ndescription: \"{desc}\"\n---\n\n{instructions}\n");
            match std::fs::write(dir.join("SKILL.md"), content) {
                Ok(()) => ok_text(format!("Saved skill `/{slug}` cleanly.")),
                Err(e) => err_text(e.to_string()),
            }
        }
        "cockpit_sync_antigravity" => match bridges::sync_to_antigravity(allow_pc_control) {
            Ok(msg) => ok_text(msg),
            Err(e) => err_text(e),
        },
        "cockpit_add_model" => {
            let engine = args.get("engine").and_then(|v| v.as_str()).unwrap_or("");
            let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let label = args.get("label").and_then(|v| v.as_str()).unwrap_or(id).trim();
            let hint = args.get("hint").and_then(|v| v.as_str()).unwrap_or("Personalizado").trim();
            let kind = match engine {
                "claude" => orchestrator_core::AgentKind::ClaudeCode,
                "codex" => orchestrator_core::AgentKind::CodexCli,
                "antigravity" | "agy" => orchestrator_core::AgentKind::Antigravity,
                "opencode" => orchestrator_core::AgentKind::OpenCode,
                _ => return err_text(format!("Unknown engine `{engine}`")),
            };
            if id.is_empty() {
                return err_text("Missing `id`".into());
            }
            match models::upsert_custom_model(CustomModel {
                id: id.to_string(),
                label: label.to_string(),
                kind,
                hint: hint.to_string(),
            }) {
                Ok(()) => ok_text(format!("Model `{label}` (`{id}`) added to {engine}.")),
                Err(e) => err_text(e),
            }
        }
        _ => err_text(format!("Unknown bridge tool `{name}`")),
    }
}
