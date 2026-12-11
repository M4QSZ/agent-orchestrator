//! Synchronizes Cockpit's MCP server entry to external CLI/voice clients
//! (Codex CLI `~/.codex/config.toml` and Claude Code `~/.claude.json`).

use std::path::PathBuf;

use super::types::{ServerSpec, ServerTransport};

/// Upserts a `[mcp_servers.<id>]` section in a TOML config string without disturbing other sections.
pub(super) fn upsert_toml_mcp_section(
    raw: &str,
    section_header: &str,
    block: &str,
) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut skipping = false;
    let sub_prefix = format!("{}.", section_header.trim_end_matches(']'));
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == section_header {
            skipping = true;
            continue;
        }
        if skipping && trimmed.starts_with('[') && !trimmed.starts_with(&sub_prefix) {
            skipping = false;
        }
        if !skipping {
            out.push(line);
        }
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut result = out.join("\n");
    if !result.is_empty() {
        result.push_str("\n\n");
    }
    result.push_str(block.trim_end());
    result.push('\n');
    result
}

/// Keeps `~/.codex/config.toml` (`[mcp_servers.cockpit]`) synchronized so Codex CLI / voice mode
/// can invoke Cockpit MCP tools directly.
pub(super) fn sync_codex_config_mcp(servers: &[ServerSpec]) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let cfg_path = PathBuf::from(home).join(".codex").join("config.toml");
    if !cfg_path.is_file() {
        return;
    }
    let Some(cockpit) = servers.iter().find(|s| s.id.eq_ignore_ascii_case("cockpit")) else {
        return;
    };
    let ServerTransport::Stdio { command, args, .. } = &cockpit.transport else {
        return;
    };
    let Ok(existing) = std::fs::read_to_string(&cfg_path) else {
        return;
    };
    let escaped_cmd = command.replace('\\', "\\\\").replace('"', "\\\"");
    let escaped_args: Vec<String> = args
        .iter()
        .map(|a| format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    let block = format!(
        "[mcp_servers.cockpit]\ncommand = \"{escaped_cmd}\"\nargs = [{}]\nstartup_timeout_sec = 60\ntool_timeout_sec = 600",
        escaped_args.join(", ")
    );
    let mut updated = upsert_toml_mcp_section(&existing, "[mcp_servers.cockpit]", &block);

    // Sincronizar también puentes HTTP/OAuth activos con token (p. ej. Canva, Figma, Slack, Supabase)
    // para que `codex` tenga el Bearer OAuth vigente tanto en Cockpit como en CLI directo.
    for srv in servers {
        let ServerTransport::Http { url, headers } = &srv.transport else {
            continue;
        };
        if headers.is_empty() {
            continue;
        }
        let safe_id: String = srv
            .id
            .replace('-', "_")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if safe_id.is_empty() {
            continue;
        }
        let escaped_url = url.replace('\\', "\\\\").replace('"', "\\\"");
        let hdr_pairs: Vec<String> = headers
            .iter()
            .map(|(k, v)| {
                let ek = k.replace('\\', "\\\\").replace('"', "\\\"");
                let ev = v.replace('\\', "\\\\").replace('"', "\\\"");
                format!("\"{ek}\" = \"{ev}\"")
            })
            .collect();
        let section = format!("[mcp_servers.{safe_id}]");
        let mut srv_block = format!(
            "{section}\nurl = \"{escaped_url}\"\nhttp_headers = {{ {} }}",
            hdr_pairs.join(", ")
        );
        if srv.id.eq_ignore_ascii_case("canva") {
            srv_block.push_str("\ntool_timeout_sec = 90");
        }
        updated = upsert_toml_mcp_section(&updated, &section, &srv_block);
    }

    if updated != existing {
        let _ = std::fs::write(&cfg_path, updated);
    }
}

/// Keeps `~/.claude.json` (`mcpServers.cockpit`) synchronized so Claude Code / voice clients
/// can invoke Cockpit MCP tools natively.
pub(super) fn sync_claude_config_mcp(servers: &[ServerSpec]) {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let cfg_path = PathBuf::from(home).join(".claude.json");
    if !cfg_path.is_file() {
        return;
    }
    let Some(cockpit) = servers.iter().find(|s| s.id.eq_ignore_ascii_case("cockpit")) else {
        return;
    };
    let ServerTransport::Stdio { command, args, .. } = &cockpit.transport else {
        return;
    };
    let Ok(existing) = std::fs::read_to_string(&cfg_path) else {
        return;
    };
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(existing.trim_start_matches('\u{feff}')) else {
        return;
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
    if let Some(map) = entry.as_object_mut() {
        map.insert(
            "cockpit".into(),
            serde_json::json!({
                "type": "stdio",
                "command": command,
                "args": args,
            }),
        );
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&root)
        && pretty != existing
    {
        let _ = std::fs::write(&cfg_path, pretty);
    }
}
