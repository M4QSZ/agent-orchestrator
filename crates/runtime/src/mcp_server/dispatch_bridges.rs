//! Despacho de herramientas de gestión de puentes MCP, habilidades `/skills` y modelos custom.
// cockpit-size: Bridge, skill, custom-model, and settings MCP handlers share common validation and state synchronization helpers.

use super::*;

pub(super) fn dispatch_bridge_tool(name: &str, args: &Value, allow_pc_control: bool) -> Value {
    match name {
        "cockpit_list_connections" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let category = args
                .get("category")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let has_filter = query.is_some() || category.is_some();
            let enabled_only = args
                .get("enabled_only")
                .and_then(Value::as_bool)
                .unwrap_or(!has_filter);
            let include_skills = args
                .get("include_skills")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let state = bridges::load_state();
            let mut disabled_builtin = 0usize;
            let mut bridge_rows: Vec<Vec<String>> = Vec::new();
            for b in bridges::CATALOG {
                let st = state.get(b.id);
                let enabled = st.is_some_and(|s| s.enabled);
                if !enabled {
                    disabled_builtin += 1;
                }
                if enabled_only && !enabled {
                    continue;
                }
                if let Some(cat) = category.as_deref()
                    && !b.category.to_ascii_lowercase().contains(cat)
                {
                    continue;
                }
                if let Some(q) = query.as_deref() {
                    let matched = b.id.to_ascii_lowercase().contains(q)
                        || b.name.to_ascii_lowercase().contains(q)
                        || b.category.to_ascii_lowercase().contains(q)
                        || b.description.to_ascii_lowercase().contains(q);
                    if !matched {
                        continue;
                    }
                }
                let configured = st.is_some_and(|s| !s.value.trim().is_empty());
                let missing = missing_requirement(b).unwrap_or_default();
                let live = bridges::live_bridge_status(b.id, enabled);
                bridge_rows.push(vec![
                    b.id.to_string(),
                    b.category.to_string(),
                    if enabled { "on" } else { "off" }.to_string(),
                    live,
                    if configured { "cfg" } else { "-" }.to_string(),
                    missing,
                ]);
            }

            let all_custom = bridges::load_custom_bridges();
            let mut disabled_custom = 0usize;
            let mut custom_rows: Vec<Vec<String>> = Vec::new();
            for c in all_custom {
                if !c.enabled {
                    disabled_custom += 1;
                }
                if enabled_only && !c.enabled {
                    continue;
                }
                if let Some(cat) = category.as_deref()
                    && cat != "custom"
                {
                    continue;
                }
                if let Some(q) = query.as_deref() {
                    let matched = c.id.to_ascii_lowercase().contains(q)
                        || c.name.to_ascii_lowercase().contains(q)
                        || c.kind.to_ascii_lowercase().contains(q)
                        || c.description.to_ascii_lowercase().contains(q);
                    if !matched {
                        continue;
                    }
                }
                custom_rows.push(vec![
                    c.name,
                    if c.enabled { "on" } else { "off" }.to_string(),
                    c.kind,
                ]);
            }

            let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
            let all_skills = skills::discover_skills(&cwd);
            let total_skills = all_skills.len();
            let skill_rows: Vec<Vec<String>> = if include_skills {
                all_skills
                    .into_iter()
                    .filter(|s| {
                        query.as_deref().is_none_or(|q| {
                            s.name.to_ascii_lowercase().contains(q)
                                || s.source.to_ascii_lowercase().contains(q)
                                || s.description.to_ascii_lowercase().contains(q)
                        })
                    })
                    .map(|s| vec![s.name, s.source.to_string(), s.description.chars().take(64).collect()])
                    .collect()
            } else {
                Vec::new()
            };

            let mut out = format!("pc_control: {}\n", if allow_pc_control { "on" } else { "off" });
            if !bridge_rows.is_empty() {
                out.push_str(&to_toon_table(
                    "bridges",
                    &["id", "cat", "st", "live", "cfg", "missing"],
                    &bridge_rows,
                ));
                out.push('\n');
            } else {
                out.push_str("bridges: none\n");
            }
            if enabled_only && (disabled_builtin > 0 || disabled_custom > 0) {
                out.push_str(&format!(
                    "disabled_bridges: {} built-in, {} custom (pass enabled_only:false, query, or category to list)\n",
                    disabled_builtin, disabled_custom
                ));
            }
            let mut picker = crate::cli_catalog::Picker::default();
            picker.refresh();
            out.push_str(&format!(
                "cli_installed: {}\ncli_pinned: {}\n",
                picker.installed.join(","),
                picker.pins.join(",")
            ));
            if !custom_rows.is_empty() {
                out.push('\n');
                out.push_str(&to_toon_table("custom", &["name", "st", "transport"], &custom_rows));
                out.push('\n');
            }
            if include_skills {
                if !skill_rows.is_empty() {
                    out.push('\n');
                    out.push_str(&to_toon_table("skills", &["name", "src", "desc"], &skill_rows));
                } else {
                    out.push_str("skills: none\n");
                }
            } else {
                out.push_str(&format!(
                    "skills_available: {total_skills} (pass include_skills:true or cockpit_use_skill(name:\"list\") to inspect)\n"
                ));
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
            // Approval is handled once by dispatch for Edit. Never wait on the UI in Turbo.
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
                Ok(()) => {
                    let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                    bridges::record_ai_activated_bridge(&tid, &id);
                    ok_text(format!(
                        "Connection `{conn_name}` (id `{id}`) added and enabled in the app. Note: active new MCP servers take effect on the next turn in Claude/Codex (or run `cockpit_sync_antigravity` for Antigravity)."
                    ))
                }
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
                    Ok(()) => {
                        if enabled {
                            let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                            bridges::record_ai_activated_bridge(&tid, b.id);
                        }
                        ok_text(format!(
                            "Bridge `{}` (`{}`) {} cleanly. Takes effect on the next turn.",
                            b.name,
                            b.id,
                            if enabled { "enabled" } else { "disabled" }
                        ))
                    }
                    Err(e) => err_text(e),
                }
            } else {
                let mut custom = bridges::load_custom_bridges();
                if let Some(c) = custom.iter_mut().find(|c| c.id == raw_id || c.id == norm_id) {
                    let cid = c.id.clone();
                    c.enabled = enabled;
                    match bridges::save_custom_bridges(&custom) {
                        Ok(()) => {
                            if enabled {
                                let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                                bridges::record_ai_activated_bridge(&tid, &cid);
                            }
                            ok_text(format!("Custom connection `{raw_id}` updated."))
                        }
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
            let cwd = args
                .get("cwd")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("COCKPIT_PROJECT_ROOT")
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from)
                })
                .or_else(|| {
                    std::env::var_os("COCKPIT_COORD_PROJECT")
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from)
                })
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()));
            if matches!(clean.to_ascii_lowercase().as_str(), "list" | "catalog" | "?") {
                let cat = skills::skills_tier1_catalog(&cwd, &[]);
                return ok_text(format!(
                    "Skills disponibles (llama `cockpit_use_skill(name)` para cargar cualquiera):\n{cat}"
                ));
            }
            if let Some(body) = skills::expand_named_skill(clean, &cwd) {
                ok_text(body)
            } else {
                let avail = skills::skills_tier1_catalog(&cwd, &[]);
                err_text(format!(
                    "Skill `{clean}` not found. Available skills:\n{}",
                    if avail.is_empty() { "(none)".into() } else { avail }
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
            let category = args
                .get("category")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let triggers: Vec<String> = args
                .get("triggers")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .map(|s| s.trim().replace('"', "'"))
                        .filter(|s| s.len() >= 2)
                        .collect()
                })
                .unwrap_or_default();
            let dir = skills::skills_dir().join(&slug);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return err_text(e.to_string());
            }
            let mut fm = format!("---\nname: {slug}\ndescription: \"{desc}\"\n");
            if let Some(cat) = category {
                fm.push_str(&format!("category: \"{}\"\n", cat.replace('"', "'")));
            }
            if !triggers.is_empty() {
                let joined = triggers
                    .iter()
                    .map(|t| format!("\"{t}\""))
                    .collect::<Vec<_>>()
                    .join(", ");
                fm.push_str(&format!("triggers: [{joined}]\n"));
            }
            fm.push_str("---\n\n");
            let content = format!("{fm}{instructions}\n");
            match std::fs::write(dir.join("SKILL.md"), content) {
                Ok(()) => {
                    skills::sync_skill_to_all_engines(&slug);
                    ok_text(format!("Saved skill `/{slug}` cleanly and synced to all AI engines."))
                }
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
        "cockpit_settings" => handle_cockpit_settings(args, allow_pc_control),
        _ => err_text(format!("Unknown bridge tool `{name}`")),
    }
}

fn handle_cockpit_settings(args: &Value, allow_pc_control: bool) -> Value {
    use crate::app_settings;

    let has_setter = [
        "simple_mode",
        "simple_fast_mode",
        "auto_mode",
        "coordinator_mode",
        "auto_include_go",
        "game_mode",
        "caveman_mode",
        "lean_mcp",
        "mcp_profile",
        "browser",
        "pc_control",
        "sidebar_open",
        "right_panel_open",
        "isolate_next_chat_worktree",
        "theme_preset",
        "theme_monochrome_accent",
        "theme_high_contrast",
        "theme_glass",
        "theme_glass_opacity",
        "sound_enabled",
        "sound_pack",
        "sound_volume_pct",
        "sound_only_unfocused",
        "sound_micro_ui",
        "sound_nav_ui",
        "sound_pet_sfx",
        "ui_language",
        "permission_profile",
        "effort",
        "subagent_effort_policy",
        "model",
        "preset",
        "bridges",
    ]
    .iter()
    .any(|k| args.get(*k).is_some());

    let action = args
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(if has_setter { "set" } else { "get" });

    let chat_scope = match args.get("scope") {
        None => true,
        Some(v) if v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("chat")) => true,
        Some(v) if v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("project")) => false,
        _ if matches!(action, "rule_add" | "rule_remove" | "rule_clear") =>
            return err_text("Invalid rule scope. Use chat or project.".into()),
        _ => false,
    };

    match action {
        "list_themes" => {
            let rows: Vec<Vec<String>> = app_settings::THEME_PRESETS
                .iter()
                .map(|(id, name, cat)| vec![(*id).into(), (*name).into(), (*cat).into()])
                .collect();
            ok_text(to_toon_table("themes", &["id", "name", "category"], &rows))
        }
        "get" => {
            let mut snap = app_settings::load_snapshot();
            if let Ok(tid) = std::env::var("COCKPIT_THREAD_ID")
                && let Some(pin) = crate::workspace_state::load_workspace_state()
                    .and_then(|ws| ws.threads.into_iter().find(|th| th.id == tid))
                    .and_then(|th| th.model_selection)
            {
                snap.coordinator_mode = pin.coordinator;
                snap.auto_mode = pin.coordinator && pin.automatic;
                snap.effort = pin.effort.unwrap_or_else(|| "auto".into());
                snap.model_id = pin.id;
                snap.model_label = pin.label;
            }
            let state = bridges::load_state();
            let mut enabled: Vec<String> = bridges::CATALOG
                .iter()
                .filter(|b| state.get(b.id).is_some_and(|s| s.enabled))
                .map(|b| b.id.to_string())
                .collect();
            for c in bridges::load_custom_bridges() {
                if c.enabled {
                    enabled.push(format!("custom:{}", c.id));
                }
            }
            ok_text(app_settings::format_settings_summary(&snap, &enabled))
        }
        "set" => {
            let mut patch = app_settings::AppSettingsPatch::default();
            let mut applied: Vec<String> = Vec::new();
            let mut errors: Vec<String> = Vec::new();

            macro_rules! bool_field {
                ($key:literal, $field:ident) => {
                    if let Some(v) = args.get($key).and_then(Value::as_bool) {
                        patch.$field = Some(v);
                        applied.push(format!("{}={}", $key, v));
                    }
                };
            }
            bool_field!("simple_mode", simple_mode);
            bool_field!("simple_fast_mode", simple_fast_mode);
            bool_field!("auto_mode", auto_mode);
            bool_field!("coordinator_mode", coordinator_mode);
            bool_field!("auto_include_go", auto_include_go);
            bool_field!("game_mode", game_mode);
            bool_field!("caveman_mode", caveman_mode);
            bool_field!("lean_mcp", lean_mcp);
            bool_field!("browser", browser);
            if let Some(pc_val) = args.get("pc_control").and_then(Value::as_bool) {
                if pc_val {
                    errors.push(
                        "Security policy: enabling `pc_control: true` via MCP is blocked. Toggle PC Control directly in the Cockpit UI."
                            .into(),
                    );
                } else {
                    patch.pc_control = Some(false);
                    applied.push("pc_control=false".into());
                }
            }
            bool_field!("sidebar_open", sidebar_open);
            bool_field!("right_panel_open", right_panel_open);
            bool_field!("isolate_next_chat_worktree", isolate_next_chat_worktree);
            bool_field!("theme_monochrome_accent", theme_monochrome_accent);
            bool_field!("theme_high_contrast", theme_high_contrast);
            bool_field!("theme_glass", theme_glass);
            if let Some(raw_op) = args.get("theme_glass_opacity").and_then(Value::as_f64) {
                let raw_pct = if raw_op <= 1.0 {
                    (raw_op * 100.0).round()
                } else {
                    raw_op.round()
                }
                .clamp(0.0, 100.0) as u8;
                let pct = app_settings::clamp_glass_opacity_pct(raw_pct);
                patch.theme_glass_opacity_pct = Some(pct);
                applied.push(format!("theme_glass_opacity={pct}%"));
            }
            bool_field!("theme_warm_filter", theme_warm_filter);
            if let Some(raw_warm) = args.get("theme_warm_filter_pct").and_then(Value::as_u64) {
                let pct = app_settings::clamp_warm_filter_pct(raw_warm.min(255) as u8);
                patch.theme_warm_filter_pct = Some(pct);
                applied.push(format!("theme_warm_filter_pct={pct}%"));
            }
            if let Some(v) = args.get("sound_enabled").and_then(Value::as_bool) {
                patch.sound_enabled = Some(v);
                applied.push(format!("sound_enabled={v}"));
            }
            if let Some(raw_pack) = args.get("sound_pack").and_then(Value::as_str) {
                if let Some(norm) = crate::ui_sounds::normalize_pack_id(raw_pack) {
                    patch.sound_pack = Some(norm.to_string());
                    applied.push(format!("sound_pack={norm}"));
                } else {
                    errors.push(format!(
                        "Unknown sound_pack `{raw_pack}` (use subtle | tactile | synth)"
                    ));
                }
            }
            if let Some(raw_vol) = args.get("sound_volume_pct").and_then(Value::as_u64) {
                let pct = crate::ui_sounds::clamp_volume_pct(raw_vol.min(255) as u8);
                patch.sound_volume_pct = Some(pct);
                applied.push(format!("sound_volume_pct={pct}%"));
            }
            if let Some(v) = args.get("sound_only_unfocused").and_then(Value::as_bool) {
                patch.sound_only_unfocused = Some(v);
                applied.push(format!("sound_only_unfocused={v}"));
            }
            if let Some(v) = args.get("sound_micro_ui").and_then(Value::as_bool) {
                patch.sound_micro_ui = Some(v);
                applied.push(format!("sound_micro_ui={v}"));
            }
            if let Some(v) = args.get("sound_nav_ui").and_then(Value::as_bool) {
                patch.sound_nav_ui = Some(v);
                applied.push(format!("sound_nav_ui={v}"));
            }
            if let Some(v) = args.get("sound_pet_sfx").and_then(Value::as_bool) {
                patch.sound_pet_sfx = Some(v);
                applied.push(format!("sound_pet_sfx={v}"));
            }

            if let Some(raw_theme) = args.get("theme_preset").and_then(Value::as_str) {
                if let Some(id) = app_settings::resolve_theme_id(raw_theme) {
                    patch.theme_preset = Some(id.to_string());
                    applied.push(format!("theme_preset={id}"));
                } else {
                    errors.push(format!(
                        "Unknown theme `{raw_theme}` (call action:`list_themes` to see all 18 ids)"
                    ));
                }
            }
            if let Some(raw_lang) = args.get("ui_language").and_then(Value::as_str) {
                if let Some(norm) = app_settings::normalize_ui_language(raw_lang) {
                    patch.ui_language = Some(norm.to_string());
                    applied.push(format!("ui_language={norm}"));
                } else {
                    errors.push(format!("Unknown ui_language `{raw_lang}` (use en | es)"));
                }
            }
            if let Some(raw_prof) = args.get("permission_profile").and_then(Value::as_str) {
                if let Some(norm) = app_settings::normalize_permission_profile(raw_prof) {
                    if is_permission_escalation(norm) {
                        errors.push(format!(
                            "Security policy: raising `permission_profile` to `{norm}` via MCP is blocked. Change Chat Permissions directly in the Cockpit UI."
                        ));
                    } else {
                        patch.permission_profile = Some(norm.to_string());
                        applied.push(format!("permission_profile={norm}"));
                    }
                } else {
                    errors.push(format!(
                        "Unknown permission_profile `{raw_prof}` (use read_only | accept_edits | full_access)"
                    ));
                }
            }
            if let Some(raw_eff) = args.get("effort").and_then(Value::as_str) {
                if let Some(norm) = app_settings::normalize_effort(raw_eff) {
                    patch.effort = Some(norm.to_string());
                    applied.push(format!("effort={norm}"));
                } else {
                    errors.push(format!(
                        "Unknown effort `{raw_eff}` (use auto | low | medium | high | xhigh | max | ultra)"
                    ));
                }
            }
            if let Some(raw_policy) = args.get("subagent_effort_policy").and_then(Value::as_str) {
                if let Some(norm) = app_settings::normalize_subagent_effort_policy(raw_policy) {
                    patch.subagent_effort_policy = Some(norm.to_string());
                    applied.push(format!("subagent_effort_policy={norm}"));
                } else {
                    errors.push(format!(
                        "Unknown subagent_effort_policy `{raw_policy}` (use auto | inherit | low | medium | high | xhigh | max | ultra)"
                    ));
                }
            }
            if let Some(model) = args.get("model").and_then(Value::as_str).map(str::trim)
                && !model.is_empty()
            {
                patch.model = Some(model.to_string());
                applied.push(format!("model={model}"));
            }
            if let Some(preset) = args.get("preset").and_then(Value::as_str).map(str::trim) {
                patch.preset = Some(preset.to_string());
                applied.push(format!("preset={preset}"));
            }
            if let Some(raw_prof) = args.get("mcp_profile").and_then(Value::as_str) {
                if let Some(norm) = app_settings::normalize_mcp_profile(raw_prof) {
                    patch.mcp_profile = Some(norm.to_string());
                    applied.push(format!("mcp_profile={norm}"));
                } else {
                    errors.push(format!(
                        "Unknown mcp_profile `{raw_prof}` (use codemode | full | lazy | code)"
                    ));
                }
            }

            if let Some(bridge_map) = args.get("bridges").and_then(Value::as_object)
                && !bridge_map.is_empty()
            {
                let mut st = bridges::load_state();
                let mut custom = bridges::load_custom_bridges();
                let mut touched_builtin = false;
                let mut touched_custom = false;
                let eff_pc = patch.pc_control.unwrap_or(allow_pc_control);
                for (raw_id, val) in bridge_map {
                    let Some(enabled) = val.as_bool() else {
                        errors.push(format!("bridges.{raw_id} must be boolean"));
                        continue;
                    };
                    let norm_id = bridges::normalize_bridge_id(raw_id);
                    if let Some(b) = bridges::CATALOG
                        .iter()
                        .find(|b| b.id == raw_id || b.id == norm_id)
                    {
                        if enabled && let Some(why) = missing_requirement(b) {
                            errors.push(format!("Cannot enable `{}`: {why}", b.id));
                            continue;
                        }
                        let entry = st.entry(b.id.to_string()).or_default();
                        if enabled && bridges::needs_input(b) && entry.value.trim().is_empty() {
                            errors.push(format!(
                                "`{}` requires a configured value (use `cockpit_toggle_bridge` with `value`)",
                                b.id
                            ));
                            continue;
                        }
                        entry.enabled = enabled;
                        touched_builtin = true;
                        applied.push(format!("bridge:{}={}", b.id, if enabled { "on" } else { "off" }));
                    } else if let Some(c) =
                        custom.iter_mut().find(|c| c.id == *raw_id || c.id == norm_id)
                    {
                        c.enabled = enabled;
                        touched_custom = true;
                        applied.push(format!("bridge:custom:{}={}", c.id, if enabled { "on" } else { "off" }));
                    } else {
                        errors.push(format!("Unknown bridge `{raw_id}`"));
                    }
                }
                if touched_builtin {
                    if let Err(e) = bridges::save_state_with_pc(&st, eff_pc) {
                        errors.push(e);
                    } else {
                        patch.reload_bridges = Some(true);
                    }
                }
                if touched_custom {
                    if let Err(e) = bridges::save_custom_bridges(&custom) {
                        errors.push(e);
                    } else {
                        patch.reload_bridges = Some(true);
                    }
                }
            }

            if patch.coordinator_mode.is_some() || patch.auto_mode.is_some()
                || patch.model.is_some() || patch.effort.is_some()
            {
                patch.model_thread_id = std::env::var("COCKPIT_THREAD_ID").ok().filter(|id| !id.is_empty());
            }
            if !patch.is_empty() {
                if let Err(e) = app_settings::enqueue_patch(&patch) {
                    return err_text(e);
                }
            }
            if applied.is_empty() && !errors.is_empty() {
                return err_text(errors.join("; "));
            }
            if applied.is_empty() {
                return err_text("No recognized settings provided. Call with `action:\"get\"` to inspect current settings.".into());
            }
            let mut msg = format!("Applied live in Cockpit: {}.", applied.join(", "));
            if !errors.is_empty() {
                msg.push_str(&format!(" Warnings: {}.", errors.join("; ")));
            }
            ok_text(msg)
        }
        "project_get" => {
            let dir = resolve_project_dir(args);
            let cfg = crate::project_config::load_project_config(&dir);
            let proj_rules = crate::pinned_rules::load_project_learned_rules(&dir);
            let thread_rules = std::env::var("COCKPIT_THREAD_ID")
                .ok()
                .map(|tid| crate::pinned_rules::load_thread_rules(&tid))
                .unwrap_or_default();
            ok_text(crate::project_config::format_project_summary(
                &dir,
                &cfg,
                &proj_rules,
                &thread_rules,
            ))
        }
        "project_set" => {
            let dir = resolve_project_dir(args);
            let mut cfg = crate::project_config::load_project_config(&dir);
            let mut applied = Vec::new();
            let mut errors = Vec::new();

            if let Some(v) = args.get("default_model").and_then(Value::as_str) {
                let clean = v.trim();
                cfg.default_model = if clean.is_empty() || clean.eq_ignore_ascii_case("inherit") {
                    applied.push("default_model=(inherit)".into());
                    None
                } else {
                    applied.push(format!("default_model={clean}"));
                    Some(clean.to_string())
                };
            }
            if let Some(v) = args.get("default_effort").and_then(Value::as_str) {
                let clean = v.trim();
                if clean.is_empty() || clean.eq_ignore_ascii_case("inherit") {
                    cfg.default_effort = None;
                    applied.push("default_effort=(inherit)".into());
                } else if let Some(norm) = app_settings::normalize_effort(clean) {
                    cfg.default_effort = Some(norm.to_string());
                    applied.push(format!("default_effort={norm}"));
                } else {
                    errors.push(format!("Unknown default_effort `{clean}`"));
                }
            }
            if let Some(v) = args.get("permission_profile").and_then(Value::as_str) {
                let clean = v.trim();
                if clean.is_empty() || clean.eq_ignore_ascii_case("inherit") {
                    cfg.permission_profile = None;
                    applied.push("permission_profile=(inherit)".into());
                } else if let Some(norm) = app_settings::normalize_permission_profile(clean) {
                    if is_permission_escalation(norm) {
                        errors.push(format!(
                            "Security policy: raising project `permission_profile` to `{norm}` via MCP is blocked. Change Chat Permissions directly in the Cockpit UI."
                        ));
                    } else {
                        cfg.permission_profile = Some(norm.to_string());
                        applied.push(format!("permission_profile={norm}"));
                    }
                } else {
                    errors.push(format!("Unknown permission_profile `{clean}`"));
                }
            }
            if let Some(v) = args.get("caveman_mode") {
                if v.is_null() {
                    cfg.caveman_mode = None;
                    applied.push("caveman_mode=(inherit)".into());
                } else if let Some(b) = v.as_bool() {
                    cfg.caveman_mode = Some(b);
                    applied.push(format!("caveman_mode={b}"));
                }
            }
            if let Some(v) = args.get("lean_mcp") {
                if v.is_null() {
                    cfg.lean_mcp = None;
                    applied.push("lean_mcp=(inherit)".into());
                } else if let Some(b) = v.as_bool() {
                    cfg.lean_mcp = Some(b);
                    applied.push(format!("lean_mcp={b}"));
                }
            }
            if let Some(arr) = args.get("enabled_bridges").and_then(Value::as_array) {
                let list: Vec<String> = arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                applied.push(if list.is_empty() {
                    "enabled_bridges=(inherit global)".into()
                } else {
                    format!("enabled_bridges=[{}]", list.join(", "))
                });
                cfg.enabled_bridges = list;
            }
            if let Some(v) = args.get("verify_command").and_then(Value::as_str) {
                let clean = v.trim();
                cfg.verify_command = if clean.is_empty() {
                    applied.push("verify_command=(cleared)".into());
                    None
                } else {
                    applied.push(format!("verify_command=`{clean}`"));
                    Some(clean.to_string())
                };
            }
            if let Some(v) = args.get("custom_instructions").and_then(Value::as_str) {
                let clean = v.trim();
                cfg.custom_instructions = if clean.is_empty() {
                    applied.push("custom_instructions=(cleared)".into());
                    None
                } else {
                    applied.push("custom_instructions=(updated)".into());
                    Some(clean.to_string())
                };
            }
            if applied.is_empty() && !errors.is_empty() {
                return err_text(errors.join("; "));
            }
            if let Err(e) = crate::project_config::save_project_config(&dir, &cfg) {
                return err_text(e);
            }
            let _ = app_settings::enqueue_patch(&app_settings::AppSettingsPatch {
                reload_rules: Some(true),
                ..Default::default()
            });
            let mut msg = format!(
                "Project config saved in `{}`: {}.",
                crate::project_config::project_config_path(&dir).display(),
                if applied.is_empty() { "unchanged".into() } else { applied.join(", ") }
            );
            if !errors.is_empty() {
                msg.push_str(&format!(" Warnings: {}.", errors.join("; ")));
            }
            ok_text(msg)
        }
        "rule_list" => {
            let dir = resolve_project_dir(args);
            let proj_rules = crate::pinned_rules::load_project_learned_rules(&dir);
            let thread_rules = std::env::var("COCKPIT_THREAD_ID")
                .ok()
                .map(|tid| crate::pinned_rules::load_thread_rules(&tid))
                .unwrap_or_default();
            let mut lines = Vec::new();
            lines.push(format!("project ({}):", dir.display()));
            if proj_rules.is_empty() {
                lines.push("  (none)".into());
            } else {
                for (i, r) in proj_rules.iter().enumerate() {
                    lines.push(format!("  {}. {}", i + 1, r));
                }
            }
            lines.push("chat (current thread):".into());
            if thread_rules.is_empty() {
                lines.push("  (none)".into());
            } else {
                for (i, r) in thread_rules.iter().enumerate() {
                    lines.push(format!("  {}. {}", i + 1, r));
                }
            }
            ok_text(lines.join("\n"))
        }
        "rule_add" => {
            let Some(rule) = ["rule", "text", "content", "value", "instruction"]
                .iter()
                .find_map(|k| {
                    args.get(*k)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
            else {
                return err_text("Missing required `rule` text.".into());
            };
            let res = if chat_scope {
                let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                crate::pinned_rules::add_thread_rule(&tid, rule).map(|added| (added, "chat"))
            } else {
                let dir = resolve_project_dir(args);
                crate::pinned_rules::add_project_learned_rule(&dir, rule).map(|added| (added, "project"))
            };
            match res {
                Ok((true, sc)) => {
                    let _ = app_settings::enqueue_patch(&app_settings::AppSettingsPatch {
                        reload_rules: Some(true),
                        ..Default::default()
                    });
                    ok_text(format!("Added persistent {sc} rule: {rule}"))
                }
                Ok((false, sc)) => ok_text(format!("Rule already active in {sc}: {rule}")),
                Err(e) => err_text(e),
            }
        }
        "rule_remove" => {
            let sel_owned = ["rule", "text", "selector", "query", "content", "value", "index", "id"]
                .iter()
                .find_map(|k| {
                    let v = args.get(*k)?;
                    if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        Some(s.to_string())
                    } else if let Some(n) = v.as_u64() {
                        Some(n.to_string())
                    } else {
                        None
                    }
                });
            let Some(sel) = sel_owned.as_deref() else {
                return err_text("Missing required `rule` selector (index or text).".into());
            };
            let removed = if chat_scope {
                let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                crate::pinned_rules::remove_thread_rule(&tid, sel).map(|r| (r, "chat"))
            } else {
                crate::pinned_rules::remove_project_learned_rule(&resolve_project_dir(args), sel)
                    .map(|r| (r, "project"))
            };
            match removed {
                Ok((Some(text), sc)) => {
                    let _ = app_settings::enqueue_patch(&app_settings::AppSettingsPatch {
                        reload_rules: Some(true),
                        ..Default::default()
                    });
                    ok_text(format!("Removed {sc} rule: {text}"))
                }
                Ok((None, _)) => err_text(format!("No matching rule found for `{sel}`.")),
                Err(e) => err_text(e),
            }
        }
        "rule_clear" => {
            let (scope, count) = if chat_scope {
                let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
                ("chat", crate::pinned_rules::clear_thread_rules(&tid))
            } else {
                ("project", crate::pinned_rules::clear_project_rules(&resolve_project_dir(args)))
            };
            let count = match count {
                Ok(count) => count,
                Err(e) => return err_text(e),
            };
            let _ = app_settings::enqueue_patch(&app_settings::AppSettingsPatch {
                reload_rules: Some(true),
                ..Default::default()
            });
            ok_text(format!("Cleared {count} {scope} rules."))
        }
        other => err_text(format!(
            "Unknown action `{other}` (use get | set | list_themes | project_get | project_set | rule_list | rule_add | rule_remove | rule_clear)"
        )),
    }
}

fn permission_profile_rank(norm: &str) -> u8 {
    match norm {
        "read_only" => 0,
        "accept_edits" => 1,
        "full_access" => 2,
        _ => 2,
    }
}

fn current_permission_rank() -> u8 {
    match current_permission_profile() {
        orchestrator_core::PermissionProfile::SafeReadOnly => 0,
        orchestrator_core::PermissionProfile::AcceptEdits => 1,
        orchestrator_core::PermissionProfile::FullAutoBypass => 2,
    }
}

fn is_permission_escalation(target_norm: &str) -> bool {
    permission_profile_rank(target_norm) > current_permission_rank()
}

fn resolve_project_dir(args: &Value) -> std::path::PathBuf {
    if let Some(p) = args
        .get("project_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return std::path::PathBuf::from(p);
    }
    std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
}
