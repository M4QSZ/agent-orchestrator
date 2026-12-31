//! Configuración temporal de permisos por sesión para Antigravity (`agy`) en modo headless.
//!
//! Genera archivos `--settings` con listas `allow`/`deny` por perfil (`SafeReadOnly`,
//! `AcceptEdits`, `FullAutoBypass`) y filtrado de puentes MCP (`allowed_bridges`),
//! sin mutar la configuración global del usuario.

mod edit_rules;
mod readonly_rules;

use std::path::{Path, PathBuf};

use orchestrator_core::PermissionProfile;

use self::edit_rules::{append_edit_mode_allow_rules, append_edit_mode_deny_rules};
use self::readonly_rules::append_readonly_rules;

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
        if let Ok(entries) =
            std::fs::read_dir(home.join(".gemini").join("antigravity-cli").join("mcp"))
        {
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

/// Construye el JSON de permisos `--settings` para una sesión headless de Antigravity (`agy`).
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
    let deny_suffix = build_deny_suffix(extra_denied_bridges);
    let lean_prefix = if effective_lean_deny { "lean-" } else { "" };
    let filename = settings_filename(
        profile,
        allowed_bridges.filter(|b| !b.is_empty()),
        lean_prefix,
        &deny_suffix,
        effective_lean_deny,
    )?;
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

fn sorted_bridge_slugs<'a>(bridges: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut slugs: Vec<String> = bridges
        .into_iter()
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
    slugs
}

fn build_deny_suffix(extra_denied_bridges: &[&str]) -> String {
    if extra_denied_bridges.is_empty() {
        return String::new();
    }
    format!("-no-{}", sorted_bridge_slugs(extra_denied_bridges.iter().copied()).join("_"))
}

fn settings_filename(
    profile: PermissionProfile,
    bridges: Option<&[String]>,
    lean_prefix: &str,
    deny_suffix: &str,
    effective_lean_deny: bool,
) -> Option<String> {
    match (profile, bridges) {
        (PermissionProfile::SafeReadOnly, None) => {
            Some(format!("{lean_prefix}agy-readonly{deny_suffix}-settings.json"))
        }
        (PermissionProfile::AcceptEdits, None) => {
            Some(format!("{lean_prefix}agy-edit{deny_suffix}-settings.json"))
        }
        (prof, Some(bridges)) => {
            let slugs = sorted_bridge_slugs(bridges.iter().map(String::as_str));
            let prefix = match prof {
                PermissionProfile::SafeReadOnly => "agy-ro",
                PermissionProfile::AcceptEdits => "agy-edit-bridges",
                PermissionProfile::FullAutoBypass => "agy-bridges",
            };
            Some(format!("{prefix}-{}{deny_suffix}.json", slugs.join("_")))
        }
        (PermissionProfile::FullAutoBypass, None)
            if !deny_suffix.is_empty() || effective_lean_deny =>
        {
            Some(format!("{lean_prefix}agy-turbo{deny_suffix}.json"))
        }
        (PermissionProfile::FullAutoBypass, None) => None,
    }
}
