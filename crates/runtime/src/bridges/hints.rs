//! Minificación de descripciones MCP y reglas contextuales para ahorrar tokens en cada turno.

use super::tools::{
    CHROME_WORK_CDP_PORT, ChromeAttachMode, detect_chrome_attach_mode, is_blender_mcp_live,
    is_roblox_studio_running, is_scarlet_running,
};
use super::types::State;

/// Minifica descripciones verbosas de herramientas MCP de terceros conservando su semántica.
pub fn minify_mcp_description(raw: &str, max_chars: usize) -> String {
    let mut cleaned = raw
        .replace("This tool allows you to ", "")
        .replace("Use this tool to ", "")
        .replace("A tool that ", "")
        .replace("Please note that ", "Note: ")
        .replace("Note that ", "");
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cap = max_chars.max(40);
    if cleaned.chars().count() <= cap {
        return cleaned;
    }
    let truncated: String = cleaned.chars().take(cap.saturating_sub(1)).collect();
    format!("{}…", truncated.trim_end())
}

/// Instrucción concisa de enrutamiento para que los agentes prioricen herramientas quirúrgicas
/// de Cockpit (`fs_fast_context`, `fs_read_range`, `fs_patch`, Roblox, Blender, Godot, Navegador, Ofimática, Video y PC).
pub fn token_saving_bridge_hint(state: &State, pc_control: bool) -> Option<String> {
    let rbx = state.get("roblox-studio").is_some_and(|s| s.enabled);
    let bld = state.get("blender").is_some_and(|s| s.enabled);
    let uni = state.get("unity-mcp").is_some_and(|s| s.enabled);
    let gdt = state.get("godot-mcp").is_some_and(|s| s.enabled);
    let scr = state.get("scarlet").is_some_and(|s| s.enabled);
    let browser = state.get("chrome-devtools").is_some_and(|s| s.enabled)
        || state.get("playwright").is_some_and(|s| s.enabled);
    let office_active: Vec<&str> = [
        ("google-workspace", "Google Workspace"),
        ("google-cli", "Google CLI"),
        ("gmail-autoauth", "Gmail"),
        ("canva", "Canva"),
        ("excel", "Excel"),
        ("word", "Word"),
        ("powerpoint", "PowerPoint"),
        ("pdf-mcp", "PDF"),
        ("markitdown", "MarkItDown"),
        ("libreoffice", "LibreOffice"),
        ("ms365", "Microsoft 365"),
        ("notion", "Notion"),
        ("figma", "Figma"),
    ]
    .into_iter()
    .filter(|(id, _)| state.get(*id).is_some_and(|s| s.enabled))
    .map(|(_, label)| label)
    .collect();

    if !rbx && !bld && !uni && !gdt && !scr && !browser && office_active.is_empty() && !pc_control {
        return None;
    }
    let code_part = if crate::mcp_server::is_codemode_active() {
        "Code (via cockpit_execute): fs_fast_context, fs_read_range, fs_patch(verify:true). Discover ops with cockpit_search."
    } else {
        "Code: fs_fast_context, fs_read_range, fs_patch(verify:true), cockpit_batch. Discover tools with cockpit_tool_search."
    };
    let mut parts = vec![code_part.to_owned()];
    if browser {
        let tag = if cfg!(test) {
            "persistent browser-work-profile".to_string()
        } else {
            match detect_chrome_attach_mode() {
                ChromeAttachMode::WorkCdp => {
                    format!("Work Chrome LIVE 127.0.0.1:{CHROME_WORK_CDP_PORT}, 0-popup")
                }
                ChromeAttachMode::PersonalCdp(port) => format!("User Chrome LIVE 127.0.0.1:{port}"),
                ChromeAttachMode::PersonalAutoConnect(port) => {
                    format!("User Chrome LIVE :{port} (--autoConnect; popup Allow required—if timeout/refused, do NOT loop: tell user to click Allow in Chrome or open Work Chrome :{CHROME_WORK_CDP_PORT})")
                }
                ChromeAttachMode::IsolatedProfile => {
                    "persistent browser-work-profile".to_string()
                }
            }
        };
        parts.push(format!("Browser[{tag}]: `chrome-devtools`/`playwright` for web apps (omit `filePath`/`filename` to return inline or save inside active workspace; serve local files over `http://127.0.0.1`, never `file://`); `cockpit_web_read` ($0) static"));
    }
    if !office_active.is_empty() {
        parts.push(format!("Office/Design: {}", office_active.join(", ")));
    }
    if rbx {
        let studio_tag = if !cfg!(test) && is_roblox_studio_running() {
            "LIVE"
        } else {
            "OFFLINE (open .rbxlx in Roblox Studio)"
        };
        parts.push(format!(
            "Roblox[Studio:{studio_tag}]: `roblox-studio` (`generate_mesh`/`generate_material`/`generate_procedural_model`/`auto_setup_avatar`/`segment_mesh`/`search_asset`/`insert_asset`/`character_navigation`/`video_capture`) + `cockpit_roblox_audit` (`import_verify`/`ugc_audit`/`deps_graph`/`ui_audit`/`perf_check`/`audit`/`toolchain`/`lune`/`rojo`/`level_gen`/`vfx_flipbook`/`sfx_variants`/`pack_sprites`) + Explorer Watchlist"
        ));
    }
    if bld {
        let bld_tag = if !cfg!(test) && is_blender_mcp_live() {
            "LIVE :9876"
        } else {
            "OFFLINE :9876 -> call `cockpit_blender_audit(mode:'ensure_mcp')` first"
        };
        parts.push(format!(
            "Blender[{bld_tag}]: `blender` + `cockpit_blender_audit` (`ensure_mcp`/`pbr_fetch`/`art_style`/`plan_3d`/`colab_3d`/`checkpoint`/`undo`/`spawn_kit`/`mesh_op`/`place_relative`/`scene_measure`/`quad_view`/`topology_xray`/`audit`/`polish`/`cage_atlas`/`layout_fix`/`lods`/`setup_ik`/`retarget_r15`/`contact_sheet`/`articulate`; `scripts/blender/3D_PLAYBOOK.md`: organic -> `cloud_image_to_3d.py --min-tier A`; hard-surface/Neon -> scratch Blender/Parts)"
        ));
    }
    if uni {
        parts.push("Unity: `unity-mcp` + `cockpit_unity_audit` (`audit`/`toolchain`/`test`)".into());
    }
    if gdt {
        parts.push("Godot: `godot-mcp` for live `.tscn`/nodes/GDScript".into());
    }
    if scr {
        let scr_tag = if !cfg!(test) && is_scarlet_running() {
            "LIVE"
        } else {
            "OFFLINE (open Scarlet desktop app)"
        };
        parts.push(format!(
            "Scarlet[{scr_tag}]: `scarlet` official MCP (`project_list`/`project_select`/dialogue cuts/transcript/captions/styles/export) for interactive AI video editing"
        ));
    }
    if !office_active.is_empty() {
        parts.push("Design: cockpit_canva_studio / Canva MCP".into());
    }
    if pc_control && !cfg!(test) && crate::mcp_server::suite_live::is_suite_bridge_installed() {
        let live = crate::mcp_server::suite_live::discover_live_app_names_fast();
        let live_cfg = crate::suite_prefs::read_suite_live_config();
        let auto_live: Vec<&str> = crate::suite_prefs::SUITE_APP_IDS
            .into_iter()
            .filter(|id| live_cfg.prefs_for(id).show_live_window)
            .collect();
        if !live.is_empty() && !auto_live.is_empty() {
            parts.push(format!(
                "Suite-IPC[LIVE: {}; auto-open: {}]: usa `cockpit_suite_live` (app,op,args) — IPC nativo en vivo (inertia/cluster/orbit/kepler); prefiere esto sobre MCP stdio",
                live.join(","),
                auto_live.join(",")
            ));
        } else if !live.is_empty() {
            parts.push(format!(
                "Suite-IPC[LIVE: {}]: usa `cockpit_suite_live` (app,op,args) — IPC nativo en vivo (0ms, viewport/estado compartido); prefiere esto sobre MCP stdio (inertia/cluster/orbit/kepler)",
                live.join(",")
            ));
        } else if !auto_live.is_empty() {
            parts.push(format!(
                "Suite-IPC[READY · auto-open: {}]: `cockpit_suite_live` (app:\"discover\"|\"inertia\"|\"cluster\"|\"orbit\"|\"kepler\",op,args) — abre ventana en vivo y ejecuta por IPC nativo",
                auto_live.join(",")
            ));
        } else {
            parts.push(
                "Suite-IPC[READY]: `cockpit_suite_live` (app:\"discover\"|\"inertia\"|\"cluster\"|\"orbit\"|\"kepler\",op,args) — IPC nativo en vivo; prefiere esto sobre MCP stdio cuando la app esté abierta"
                    .into(),
            );
        }
    }
    let tail = if pc_control {
        "; PC: `pc_ui_tree` -> `pc_act` first, then `pc_screenshot(low, diff_prev:true)`."
    } else {
        "."
    };
    Some(format!("[Token-Save: {}{tail}]", parts.join("; ")))
}

/// Compact English bridge guardrails (~25% fewer BPE tokens per turn while preserving every safety rule).
pub fn active_bridge_guardrail_hint(
    roblox_active: bool,
    blender_active: bool,
    browser_active: bool,
    max_parallel_heavy_3d: usize,
) -> Option<String> {
    let mut lines = Vec::new();
    if roblox_active {
        lines.push(
            "- Roblox Studio: never reloads external `.rbxlx` disk edits (apply via `execute_luau` + `save_place`); exact MCP args: `start_stop_play(is_start:bool, studio_id)` (not `mode`), `execute_luau(code, datamodel_type:\"Edit\"|\"Client\"|\"Server\", studio_id)` (not `script`), `script_read(target_file:\"game....\", studio_id)`, `user_mouse_input` targets `GuiObject` only (never `MeshPart`). Use official Studio MCP tools directly (`generate_mesh`, `generate_material`, `generate_procedural_model`, `auto_setup_avatar`, `segment_mesh`, `search_asset`/`insert_asset`) instead of reinventing; after importing any Blender `.glb` or Creator Store asset, run `cockpit_roblox_audit(action:'import_verify')` (and `ugc_audit` for UGC/avatars). If `open_cloud_invoke` lacks scope/token, do not retry in loop—use local `execute_luau`/`insert_asset` + `import_verify`. Verify `get_studio_state` in `Edit` before editing (`Edit` has no `Client`/`Server`; `Play` has no `Edit`—stop first; refresh `studio_id` via `list_roblox_studios` if dropped). `/verify-play`: `Edit` -> `start_stop_play(true)` -> `get_console_output` + `perf_check` + `ui_audit` + `screen_capture(capture_id, studio_id)` (or `character_navigation`/`user_keyboard_input` + `video_capture` -> `cockpit_video_keyframes` for movement/physics) -> `start_stop_play(false)` -> fix in `Edit`.".to_string(),
        );
        lines.push(
            "- Roblox GLB: <=175 MeshParts, <=10k tris/mesh, <20 MB, <=2048 studs; run `cockpit_roblox_audit(deps_graph/ui_audit)` ($0) first (exclusive bridge: max 1 subagent).".to_string(),
        );
    }
    if blender_active {
        lines.push(format!(
            "- Blender: respect `host_limits.max_parallel_heavy_3d={}` for EEVEE/Cycles renders (exclusive bridge: max 1 subagent).",
            max_parallel_heavy_3d.max(1)
        ));
    }
    if browser_active {
        lines.push(format!(
            "- Browser: local Chrome :9222 or `--autoConnect` first, then Work Chrome `127.0.0.1:{CHROME_WORK_CDP_PORT}` (remote) or `browser-work-profile`. Use `new_page(url)` or `list_pages` before `select_page`/`navigate_page`. Never guess page IDs. For screenshots/`browser_evaluate`, omit `filePath`/`filename` (returns inline) or save inside the active workspace (never outside allowed roots like `~/.gemini/.../scratch`); use `http://127.0.0.1` instead of `file://`."
        ));
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!("[Bridge Rules]\n{}", lines.join("\n")))
    }
}

/// Escanea directorios concretos en busca de ejecutables `cli-anything-<app>` (excluye `cli-anything-hub`).
/// Devuelve pares `(app_slug, command_name)` ordenados y sin duplicados.
pub fn discover_cli_anything_in_dirs(dirs: &[std::path::PathBuf]) -> Vec<(String, String)> {
    let mut found = std::collections::BTreeMap::<String, String>::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let lower = file_name.to_ascii_lowercase();
            let Some(rest) = lower.strip_prefix("cli-anything-") else {
                continue;
            };
            let stem = rest
                .strip_suffix(".exe")
                .or_else(|| rest.strip_suffix(".cmd"))
                .or_else(|| rest.strip_suffix(".bat"))
                .or_else(|| rest.strip_suffix(".ps1"))
                .or_else(|| rest.strip_suffix(".sh"))
                .or_else(|| rest.strip_suffix(".py"))
                .unwrap_or(rest);
            if stem.is_empty() || stem == "hub" {
                continue;
            }
            let cmd = format!("cli-anything-{stem}");
            found.entry(stem.to_string()).or_insert(cmd);
        }
    }
    found.into_iter().collect()
}

/// Busca ejecutables `cli-anything-<app>` en `PATH` y `~/.local/bin` (multiplataforma).
pub fn discover_cli_anything_tools() -> Vec<(String, String)> {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let h = std::path::PathBuf::from(home);
        dirs.push(h.join(".local").join("bin"));
    }
    discover_cli_anything_in_dirs(&dirs)
}

/// Inyecta 1 línea de hint SOLO si el prompt menciona una app que tiene un binario `cli-anything-<app>` instalado.
/// Cuesta 0 tokens cuando no hay coincidencia.
pub fn cli_anything_prompt_hint_from_list(
    prompt: &str,
    installed: &[(String, String)],
) -> Option<String> {
    if installed.is_empty() || prompt.trim().is_empty() {
        return None;
    }
    let lower = prompt.to_ascii_lowercase();
    let words: std::collections::HashSet<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    let matches: Vec<String> = installed
        .iter()
        .filter(|(app, cmd)| {
            words.contains(app.as_str())
                || lower.contains(cmd.as_str())
                || (app.len() >= 4 && lower.contains(app.as_str()))
        })
        .take(4)
        .map(|(_, cmd)| format!("`{cmd} --json`"))
        .collect();
    if matches.is_empty() {
        None
    } else {
        Some(format!(
            "[CLI-Anything] Wrappers JSON locales detectados para este turno (preferir sobre clics UI): {}.",
            matches.join(", ")
        ))
    }
}

/// Envoltorio conveniente para `invocation.rs`: 0 tokens si no se menciona ninguna app instalada.
pub fn cli_anything_prompt_hint(prompt: &str) -> Option<String> {
    if prompt.trim().is_empty() {
        return None;
    }
    let installed = discover_cli_anything_tools();
    cli_anything_prompt_hint_from_list(prompt, &installed)
}

/// Inyecta un hint compacto SOLO cuando el usuario pide activar/desactivar ajustes, modos,
/// temas, permisos o puentes de Cockpit en lenguaje natural (0 tokens en prompts normales).
pub fn cockpit_self_config_hint(prompt: &str) -> Option<String> {
    let lower = prompt.to_ascii_lowercase();
    const INTENT_VERBS: &[&str] = &[
        "activa",
        "activar",
        "actív",
        "desactiva",
        "desactivar",
        "desactív",
        "habilita",
        "deshabilita",
        "apaga",
        "enciende",
        "prende",
        "cambia",
        "cambiar",
        "pon ",
        "ponme",
        "poner",
        "pasa a ",
        "configura",
        "ajusta",
        "fija",
        "fijar",
        "guarda",
        "guardar",
        "recuerda",
        "olvida",
        "quita",
        "borra",
        "elimina",
        "enable",
        "disable",
        "toggle",
        "switch",
        "turn on",
        "turn off",
        "remember",
        "forget",
        "pin",
    ];
    const TARGETS: &[&str] = &[
        "cockpit",
        "proyecto",
        "project",
        "regla",
        "rule",
        "instrucci",
        "verific",
        "modo simple",
        "modo pro",
        "modo auto",
        "modo juego",
        "coordinador",
        "caveman",
        "lean mcp",
        "control pc",
        "navegador",
        "tema",
        "theme",
        "oscuro",
        "claro",
        "monocromo",
        "transparen",
        "vidrio",
        "glass",
        "blur",
        "permiso",
        "solo lectura",
        "acceso completo",
        "esfuerzo",
        "effort",
        "preset",
        "barra lateral",
        "sidebar",
        "panel derecho",
        "puente",
        "bridge",
        "mcp",
        "roblox",
        "blender",
        "unity",
        "godot",
        "scarlet",
        "figma",
        "canva",
        "notion",
        "excel",
        "word",
        "powerpoint",
        "gmail",
        "supabase",
        "github",
        "playwright",
        "chrome",
        "worktree",
    ];
    if ["pin this", "pin a rule", "pin rule", "pin to chat", "pin task", "fija esto", "fijar regla", "fija la regla", "ancla esta", "fija tarea"]
        .iter().any(|phrase| lower.contains(phrase)) {
        return Some("[Cockpit Self-Config] For requested rules use cockpit_settings(action=rule_add, scope=chat, rule=...) and verify with rule_list. Only use scope=project for explicitly shared rules. For tasks use cockpit_tasks(get), then add to this chat without replacing unfinished steps. Verify persistence before reporting success.".into());
    }
    let is_rule_directive = crate::pinned_rules::detect_rule_candidate(prompt, &[]).is_some();
    let has_intent = INTENT_VERBS.iter().any(|v| lower.contains(v));
    let has_target = TARGETS.iter().any(|t| lower.contains(t));
    if !is_rule_directive && !(has_intent && has_target) {
        return None;
    }
    Some(
        "[Cockpit Self-Config] Use cockpit_settings to apply requested persistent preferences: get/set, project_get/project_set or rule_list/rule_add/rule_remove/rule_clear. Use scope=chat for this conversation, scope=project only for shared project rules."
            .to_string(),
    )
}

#[test]
fn explicit_chat_pins_are_actionable() {
    for prompt in ["pin this to chat", "fija esto en el chat"] {
        let hint = cockpit_self_config_hint(prompt).unwrap();
        assert!(hint.contains("rule_add") && hint.contains("scope=chat") && hint.contains("cockpit_tasks"));
    }
}

#[test]
fn token_saving_bridge_hint_adapts_to_codemode() {
    let st = State::new();
    let hint = token_saving_bridge_hint(&st, true).expect("pc_control hint");
    assert!(hint.contains("cockpit_execute"));
    assert!(hint.contains("cockpit_search"));
    assert!(!hint.contains("cockpit_batch"));
    assert!(!hint.contains("cockpit_tool_search"));
}
