//! Configuración temporal de permisos por sesión para Antigravity (`agy`) en modo headless.
//!
//! Genera archivos `--settings` con listas `allow`/`deny` para el perfil `SafeReadOnly`
//! y para el filtrado selectivo de puentes MCP (`allowed_bridges`), sin mutar la
//! configuración global del usuario.

use std::path::{Path, PathBuf};

use orchestrator_core::PermissionProfile;

/// Normaliza una ruta del sistema al formato POSIX sin unidad usado por las reglas de `agy`.
pub(super) fn normalize_agy_permission_path(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let raw = raw.strip_prefix("//?/").unwrap_or(&raw);
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        raw[2..].to_string()
    } else {
        raw.to_string()
    }
}

/// Descubre los nombres de servidores MCP configurados en los archivos locales de Antigravity.
pub(super) fn configured_antigravity_mcp_servers(home_dir: Option<&Path>) -> Vec<String> {
    let mut names = vec![
        "blender".to_string(),
        "chrome-devtools".to_string(),
        "cockpit".to_string(),
        "playwright".to_string(),
        "roblox-studio".to_string(),
        "unity-mcp".to_string(),
        // Common HTTP/plugin MCP servers that bypass stdio `mcp_gate` in `agy`.
        "github".to_string(),
        "supabase".to_string(),
        "canva".to_string(),
        "figma".to_string(),
        "notion".to_string(),
        "linear".to_string(),
        "slack".to_string(),
        "atlassian".to_string(),
        "context7".to_string(),
        "firecrawl".to_string(),
        "perplexity".to_string(),
        "posthog".to_string(),
        "composio".to_string(),
        "sentry".to_string(),
        "vercel".to_string(),
        "cloudflare".to_string(),
        "stripe".to_string(),
    ];
    if let Some(home) = home_dir {
        for rel in [
            home.join(".gemini").join("config").join("mcp_config.json"),
            home.join(".gemini")
                .join("antigravity")
                .join("mcp_config.json"),
        ] {
            if let Ok(raw) = std::fs::read_to_string(rel)
                && let Ok(doc) =
                    serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}'))
                && let Some(map) = doc.get("mcpServers").and_then(|v| v.as_object())
            {
                for k in map.keys() {
                    if !names.iter().any(|n| n.eq_ignore_ascii_case(k)) {
                        names.push(k.clone());
                    }
                }
            }
        }
        // Discover plugin/HTTP MCP servers materialized under ~/.gemini/antigravity-cli/mcp/<server>
        if let Ok(entries) = std::fs::read_dir(
            home.join(".gemini").join("antigravity-cli").join("mcp"),
        ) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|ft| ft.is_dir()) {
                    let srv = entry.file_name().to_string_lossy().to_string();
                    if !srv.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(&srv)) {
                        names.push(srv);
                    }
                }
            }
        }
    }
    names
}

/// Construye el JSON de permisos `--settings` para una sesión headless de Antigravity (`agy`).
///
/// - En `SafeReadOnly` permite herramientas MCP de solo lectura y lectura de esquemas MCP,
///   bloqueando escrituras de archivo y herramientas destructivas.
/// - Cuando `allowed_bridges` está definido, restringe el acceso MCP a los puentes solicitados.
#[cfg(test)]
pub(super) fn antigravity_session_settings_payload(
    home_dir: Option<&Path>,
    read_only: bool,
    allowed_bridges: Option<&[String]>,
) -> Option<serde_json::Value> {
    antigravity_session_settings_payload_with_denies(home_dir, read_only, allowed_bridges, &[])
}

#[cfg(test)]
pub(super) fn antigravity_session_settings_payload_with_denies(
    home_dir: Option<&Path>,
    read_only: bool,
    allowed_bridges: Option<&[String]>,
    extra_denied_bridges: &[&str],
) -> Option<serde_json::Value> {
    let profile = if read_only {
        PermissionProfile::SafeReadOnly
    } else {
        PermissionProfile::FullAutoBypass
    };
    antigravity_session_settings_payload_for_profile(
        home_dir,
        profile,
        allowed_bridges,
        extra_denied_bridges,
        false,
    )
}

pub(super) fn antigravity_session_settings_payload_for_profile(
    home_dir: Option<&Path>,
    profile: PermissionProfile,
    allowed_bridges: Option<&[String]>,
    extra_denied_bridges: &[&str],
    lean_deny_external: bool,
) -> Option<serde_json::Value> {
    let read_only = profile == PermissionProfile::SafeReadOnly;
    let edit_mode = profile == PermissionProfile::AcceptEdits;
    let normalized_bridges: Vec<String> = allowed_bridges
        .unwrap_or(&[])
        .iter()
        .map(|s| crate::bridges::normalize_bridge_id(s))
        .filter(|s| !s.is_empty())
        .collect();
    if !read_only
        && !edit_mode
        && normalized_bridges.is_empty()
        && extra_denied_bridges.is_empty()
        && !lean_deny_external
    {
        return None;
    }

    let mut allow = Vec::<String>::new();
    let mut deny = Vec::<String>::new();

    if read_only {
        append_readonly_rules(home_dir, &normalized_bridges, &mut allow, &mut deny);
    } else if edit_mode {
        append_edit_mode_allow_rules(home_dir, &mut allow);
        append_edit_mode_deny_rules(home_dir, &mut deny);
    }

    if !normalized_bridges.is_empty() || lean_deny_external {
        for srv in configured_antigravity_mcp_servers(home_dir) {
            let norm = crate::bridges::normalize_bridge_id(&srv);
            // En `SafeReadOnly`, mantener `cockpit` disponible para `fs_tree`/`fs_search`/`fs_read_range`.
            if norm == "cockpit" {
                continue;
            }
            if !normalized_bridges
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&norm) || w.eq_ignore_ascii_case(&srv))
            {
                let rule = format!("mcp({srv}/*)");
                if !deny.contains(&rule) {
                    deny.push(rule);
                }
            }
        }
    }

    for denied in extra_denied_bridges {
        let norm = crate::bridges::normalize_bridge_id(denied);
        if !norm.is_empty() {
            let rule = format!("mcp({norm}/*)");
            if !deny.contains(&rule) {
                deny.push(rule);
            }
        }
    }

    let mut perms = serde_json::Map::new();
    if !allow.is_empty() {
        perms.insert("allow".into(), serde_json::json!(allow));
    }
    if !deny.is_empty() {
        perms.insert("deny".into(), serde_json::json!(deny));
    }
    Some(serde_json::json!({ "permissions": perms }))
}

fn append_readonly_rules(
    home_dir: Option<&Path>,
    normalized_bridges: &[String],
    allow: &mut Vec<String>,
    deny: &mut Vec<String>,
) {
    if normalized_bridges.is_empty() {
        allow.push("mcp(*)".to_string());
    } else {
        for b in normalized_bridges {
            allow.push(format!("mcp({b}/*)"));
        }
        // Mantener herramientas FS de solo lectura de Cockpit disponibles porque `agy` no tiene
        // `list_dir`/`grep` nativos en modo plan.
        for fs_tool in [
            "mcp(cockpit/fs_tree)",
            "mcp(cockpit/fs_search)",
            "mcp(cockpit/fs_fast_context)",
            "mcp(cockpit/fs_read_range)",
            "mcp(cockpit/fs_skeleton)",
            "mcp(cockpit/cockpit_tasks)",
            "mcp(cockpit/cluster)",
            "mcp(cockpit/cockpit_search)",
            "mcp(cockpit/cockpit_execute)",
            "mcp(cockpit/cockpit_use_skill)",
        ] {
            if !allow.iter().any(|a| a == fs_tool) {
                allow.push(fs_tool.to_string());
            }
        }
    }
    if let Some(home) = home_dir {
        let mcp_dir = normalize_agy_permission_path(
            &home.join(".gemini").join("antigravity-cli").join("mcp"),
        );
        if !mcp_dir.is_empty() {
            allow.push(format!("read_file({mcp_dir})"));
        }
    }

    const RO_CMD_PREFIXES: &[&str] = &[
        "Get-ChildItem", "gci", "dir", "Get-Content", "gc", "Select-String", "sls",
        "Test-Path", "Get-Item", "Resolve-Path", "findstr", "where", "ls", "rg", "grep",
        "find", "cat", "head", "tail", "wc", "tree", "pwd", "which", "stat", "file",
        "git status", "git diff", "git log", "git show", "git branch", "git rev-parse",
        "git ls-files", "git grep",
    ];
    for cmd in RO_CMD_PREFIXES {
        allow.push(format!("command({cmd})"));
        allow.push(format!("unsandboxed({cmd})"));
    }

    const RO_CMD_REGEXES: &[&str] = &[
        "regex:(?i)(Get-ChildItem|gci|dir|Get-Content|gc|Select-String|sls|Test-Path|Get-Item|Resolve-Path|findstr|where|ls|rg|grep|find|cat|head|tail|wc|tree|pwd|which|stat|file)(\\s.*)?",
        "regex:(?i)git\\s+(status|diff|log|show|branch|rev-parse|ls-files|grep)(\\s.*)?",
    ];
    for rx in RO_CMD_REGEXES {
        allow.push(format!("command({rx})"));
        allow.push(format!("unsandboxed({rx})"));
    }

    const RO_DENY: &[&str] = &[
        "write_file(*)",
        "command(rm)",
        "command(del)",
        "command(Remove-Item)",
        "command(Set-Content)",
        "command(Add-Content)",
        "command(Out-File)",
        "command(Move-Item)",
        "command(Copy-Item)",
        "command(git reset)",
        "command(git checkout)",
        "command(git push)",
        "command(git commit)",
        "command(git add)",
        "command(git clean)",
        "command(git stash)",
        "command(git merge)",
        "command(git rebase)",
        "command(mv)",
        "command(cp)",
        "command(mkdir)",
        "command(touch)",
        "command(tee)",
        "command(chmod)",
        "command(chown)",
        "command(sudo)",
        "command(curl)",
        "command(wget)",
        "command(npm install)",
        "command(pip install)",
        "command(regex:.*>.*)",
        "unsandboxed(regex:.*>.*)",
        "command(regex:(?i).*(Remove-Item|Set-Content|Add-Content|Out-File|Move-Item|Copy-Item|\\brm\\b|\\bdel\\b|\\bmv\\b|\\bcp\\b|\\bmkdir\\b|\\btouch\\b|\\btee\\b|\\bchmod\\b|\\bchown\\b|\\bsudo\\b|git\\s+(reset|checkout|push|commit|clean|add|stash|merge|rebase)).*)",
        "unsandboxed(regex:(?i).*(Remove-Item|Set-Content|Add-Content|Out-File|Move-Item|Copy-Item|\\brm\\b|\\bdel\\b|\\bmv\\b|\\bcp\\b|\\bmkdir\\b|\\btouch\\b|\\btee\\b|\\bchmod\\b|\\bchown\\b|\\bsudo\\b|git\\s+(reset|checkout|push|commit|clean|add|stash|merge|rebase)).*)",
        // Herramientas mutantes de Cockpit MCP
        "mcp(cockpit/fs_patch)",
        "mcp(cockpit/cockpit_self_rebuild)",
        "mcp(cockpit/cockpit_add_connection)",
        "mcp(cockpit/cockpit_toggle_bridge)",
        "mcp(cockpit/cockpit_remove_connection)",
        "mcp(cockpit/cockpit_settings)",
        "mcp(cockpit/cockpit_add_model)",
        "mcp(cockpit/cockpit_save_skill)",
        "mcp(cockpit/cockpit_sync_antigravity)",
        "mcp(cockpit/cockpit_video_edit)",
        "mcp(cockpit/cockpit_debug_probes)",
        "mcp(cockpit/cockpit_skills_sync)",
        "mcp(cockpit/cockpit_compiled_flow)",
        "mcp(cockpit/cockpit_media_studio)",
        "mcp(cockpit/cockpit_generate_image)",
        "mcp(cockpit/cockpit_git_bisect)",
        "mcp(cockpit/cockpit_colab)",
        "mcp(cockpit/cockpit_open_chat)",
        "mcp(cockpit/cockpit_canva_studio)",
        "mcp(cockpit/cockpit_whatsapp)",
        "mcp(cockpit/cockpit_preset)",
        "mcp(cockpit/cockpit_offload)",
        "mcp(cockpit/cockpit_delegate_agent)",
        "mcp(cockpit/pc_act)",
        "mcp(cockpit/pc_ui_tree)",
        "mcp(cockpit/pc_screenshot)",
        "mcp(cockpit/pc_list_windows)",
        "mcp(cockpit/pc_focus_window)",
        "mcp(cockpit/pc_mouse)",
        "mcp(cockpit/pc_keyboard)",
        "mcp(cockpit/pc_launch_app)",
        "mcp(cockpit/pc_run_command_queued)",
        // Herramientas destructivas de Roblox Studio MCP (`execute_luau` permanece para inspección)
        "mcp(roblox-studio/multi_edit)",
        "mcp(roblox-studio/save_place)",
        "mcp(roblox-studio/insert_asset)",
        "mcp(roblox-studio/start_stop_play)",
        "mcp(roblox-studio/upload_image)",
        "mcp(roblox-studio/store_image)",
        "mcp(roblox-studio/open_cloud_invoke)",
        "mcp(roblox-studio/generate_scene)",
        "mcp(roblox-studio/generate_mesh)",
        "mcp(roblox-studio/generate_procedural_model)",
        "mcp(roblox-studio/generate_material)",
        "mcp(roblox-studio/generate_texture)",
        "mcp(roblox-studio/generate_animation)",
        "mcp(roblox-studio/generate_avatar)",
        "mcp(roblox-studio/auto_setup_avatar)",
        "mcp(roblox-studio/segment_mesh)",
        "mcp(roblox-studio/user_mouse_input)",
        "mcp(roblox-studio/user_keyboard_input)",
        "mcp(roblox-studio/character_navigation)",
        "mcp(roblox-studio/open_plugin)",
        "mcp(roblox-studio/create_skill)",
        "mcp(roblox-studio/edit_skill)",
        // Herramientas destructivas de Blender MCP (`execute_blender_code` permanece para inspección)
        "mcp(blender/import_asset)",
        "mcp(blender/generate_3d)",
        "mcp(blender/generate_gaussian_world)",
        // Herramientas mutantes de Chrome DevTools MCP
        "mcp(chrome-devtools/click)",
        "mcp(chrome-devtools/fill)",
        "mcp(chrome-devtools/fill_form)",
        "mcp(chrome-devtools/drag)",
        "mcp(chrome-devtools/type_text)",
        "mcp(chrome-devtools/press_key)",
        "mcp(chrome-devtools/upload_file)",
        "mcp(chrome-devtools/evaluate_script)",
        "mcp(chrome-devtools/navigate_page)",
        "mcp(chrome-devtools/new_page)",
        "mcp(chrome-devtools/close_page)",
        "mcp(chrome-devtools/handle_dialog)",
        // Herramientas mutantes de Playwright MCP
        "mcp(playwright/browser_click)",
        "mcp(playwright/browser_type)",
        "mcp(playwright/browser_fill_form)",
        "mcp(playwright/browser_drag)",
        "mcp(playwright/browser_press_key)",
        "mcp(playwright/browser_file_upload)",
        "mcp(playwright/browser_navigate)",
        "mcp(playwright/browser_evaluate)",
        "mcp(playwright/browser_run_code_unsafe)",
        "mcp(playwright/browser_handle_dialog)",
        "mcp(playwright/browser_close)",
    ];
    deny.extend(RO_DENY.iter().map(|s| (*s).to_string()));
}

/// Allow project edits and safe local inspection/dev commands in headless `AcceptEdits` mode
/// so Antigravity does not abort on non-destructive `Bash`/`run_command` steps; high-risk
/// destructive commands and sensitive paths remain blocked by `append_edit_mode_deny_rules`.
fn append_edit_mode_allow_rules(home_dir: Option<&Path>, allow: &mut Vec<String>) {
    allow.push("mcp(cockpit/*)".into());
    allow.push("read_file(*)".into());
    allow.push("write_file(*)".into());
    if let Some(home) = home_dir {
        let mcp_dir = normalize_agy_permission_path(
            &home.join(".gemini").join("antigravity-cli").join("mcp"),
        );
        if !mcp_dir.is_empty() {
            allow.push(format!("read_file({mcp_dir})"));
        }
    }
    const EDIT_SAFE_CMD_PREFIXES: &[&str] = &[
        "Get-ChildItem", "gci", "dir", "Get-Content", "gc", "Select-String", "sls",
        "Test-Path", "Get-Item", "Resolve-Path", "findstr", "where", "ls", "rg", "grep",
        "find", "cat", "head", "tail", "wc", "tree", "pwd", "which", "stat", "file",
        "git", "cargo", "rustc", "rustfmt", "npm", "npx", "pnpm", "yarn", "node",
        "python", "python3", "pytest", "uv", "go", "dotnet", "cmake", "make",
        "echo", "mkdir", "cp", "mv", "touch",
    ];
    for cmd in EDIT_SAFE_CMD_PREFIXES {
        allow.push(format!("command({cmd})"));
        allow.push(format!("unsandboxed({cmd})"));
    }
    const EDIT_SAFE_CMD_REGEXES: &[&str] = &[
        "regex:(?i)(Get-ChildItem|gci|dir|Get-Content|gc|Select-String|sls|Test-Path|Get-Item|Resolve-Path|findstr|where|ls|rg|grep|find|cat|head|tail|wc|tree|pwd|which|stat|file|git|cargo|rustc|rustfmt|npm|npx|pnpm|yarn|node|python3?|pytest|uv|go|dotnet|cmake|make|echo|mkdir|cp|mv|touch)(\\s.*)?",
    ];
    for rx in EDIT_SAFE_CMD_REGEXES {
        allow.push(format!("command({rx})"));
        allow.push(format!("unsandboxed({rx})"));
    }
}

/// Allow project edits while denying destructive operations and sensitive paths.
fn append_edit_mode_deny_rules(home_dir: Option<&Path>, deny: &mut Vec<String>) {
    const EDIT_HIGH_RISK_DENY: &[&str] = &[
        "command(rm -rf)",
        "command(rm -fr)",
        "command(sudo)",
        "command(git push --force)",
        "command(git push -f)",
        "command(git reset --hard)",
        "command(git clean -f)",
        "command(chmod 777)",
        "command(chown -R)",
        "command(dd)",
        "command(mkfs)",
        "command(shutdown)",
        "command(reboot)",
        "command(format-volume)",
        "command(reg delete)",
        "command(regex:(?i).*(rm\\s+-[a-z]*r[a-z]*f|rm\\s+-[a-z]*f[a-z]*r|\\bsudo\\s+|git\\s+push\\s+(--force|-f\\b)|git\\s+reset\\s+--hard|git\\s+clean\\s+-[a-z]*f|chmod\\s+777|chown\\s+-R|\\|\\s*(sh|bash|iex)\\b|Invoke-Expression|DROP\\s+(TABLE|DATABASE)|TRUNCATE\\s+TABLE|dd\\s+if=|mkfs\\.|\\bshutdown\\b|del\\s+/f|rmdir\\s+/s).*)",
        "unsandboxed(regex:(?i).*(rm\\s+-[a-z]*r[a-z]*f|rm\\s+-[a-z]*f[a-z]*r|\\bsudo\\s+|git\\s+push\\s+(--force|-f\\b)|git\\s+reset\\s+--hard|git\\s+clean\\s+-[a-z]*f|chmod\\s+777|chown\\s+-R|\\|\\s*(sh|bash|iex)\\b|Invoke-Expression|DROP\\s+(TABLE|DATABASE)|TRUNCATE\\s+TABLE|dd\\s+if=|mkfs\\.|\\bshutdown\\b|del\\s+/f|rmdir\\s+/s).*)",
        "write_file(/etc)",
        "write_file(/System)",
        "write_file(/usr)",
    ];
    deny.extend(EDIT_HIGH_RISK_DENY.iter().map(|s| (*s).to_string()));
    if let Some(home) = home_dir {
        for sensitive in [".ssh", ".aws", ".gnupg"] {
            let p = normalize_agy_permission_path(&home.join(sensitive));
            if !p.is_empty() {
                deny.push(format!("read_file({p})"));
                deny.push(format!("write_file({p})"));
            }
        }
    }
}

/// Garantiza que exista en disco el archivo `--settings` correspondiente y devuelve su ruta.
pub(super) fn ensure_antigravity_session_settings_for_profile(
    profile: PermissionProfile,
    allowed_bridges: Option<&[String]>,
    extra_denied_bridges: &[&str],
    coordinator: bool,
    lean_deny_external: bool,
) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let effective_lean_deny = lean_deny_external && !allowed_bridges.is_some_and(|b| !b.is_empty());
    let mut payload = antigravity_session_settings_payload_for_profile(
        home.as_deref(),
        profile,
        allowed_bridges,
        extra_denied_bridges,
        effective_lean_deny,
    )?;
    let dir = crate::skills::app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let deny_suffix = if extra_denied_bridges.is_empty() {
        String::new()
    } else {
        let mut d: Vec<String> = extra_denied_bridges
            .iter()
            .map(|b| {
                crate::bridges::normalize_bridge_id(b)
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .collect();
        d.sort();
        d.dedup();
        format!("-no-{}", d.join("_"))
    };
    let lean_prefix = if effective_lean_deny { "lean-" } else { "" };
    let filename = match (profile, allowed_bridges.filter(|b| !b.is_empty())) {
        (PermissionProfile::SafeReadOnly, None) => {
            format!("{lean_prefix}agy-readonly{deny_suffix}-settings.json")
        }
        (PermissionProfile::AcceptEdits, None) => {
            format!("{lean_prefix}agy-edit{deny_suffix}-settings.json")
        }
        (prof, Some(bridges)) => {
            let mut slugs: Vec<String> = bridges
                .iter()
                .map(|b| {
                    crate::bridges::normalize_bridge_id(b)
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect::<String>()
                })
                .filter(|s| !s.is_empty())
                .collect();
            slugs.sort();
            slugs.dedup();
            let prefix = match prof {
                PermissionProfile::SafeReadOnly => "agy-ro",
                PermissionProfile::AcceptEdits => "agy-edit-bridges",
                PermissionProfile::FullAutoBypass => "agy-bridges",
            };
            format!("{prefix}-{}{deny_suffix}.json", slugs.join("_"))
        }
        (PermissionProfile::FullAutoBypass, None) if !deny_suffix.is_empty() || effective_lean_deny => {
            format!("{lean_prefix}agy-turbo{deny_suffix}.json")
        }
        (PermissionProfile::FullAutoBypass, None) => return None,
    };
    let filename = if coordinator && profile == PermissionProfile::SafeReadOnly {
        // MCP still enforces read_only and forbids verify_cmd. Never rewrite
        // the settings used by other concurrent read-only sessions.
        if let Some(deny) = payload["permissions"]["deny"].as_array_mut() {
            deny.retain(|rule| rule.as_str() != Some("mcp(cockpit/cockpit_delegate_agent)"));
        }
        format!("coord-{filename}")
    } else {
        filename
    };
    let path = dir.join(filename);
    let bytes = serde_json::to_vec_pretty(&payload).ok()?;
    if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
        crate::workspace_state::atomic_write_bytes(&path, &bytes).ok()?;
    }
    Some(path)
}
