//! Synchronizes Cockpit's MCP server entry to external CLI/voice clients
//! (Codex CLI `~/.codex/config.toml` and Claude Code `~/.claude.json`).

use std::path::PathBuf;

use super::types::{ServerSpec, ServerTransport};

/// Genera el mismo cuerpo que las versiones sin marca para reconocer entradas heredadas.
fn codex_http_bodies(servers: &[ServerSpec]) -> std::collections::BTreeMap<String, String> {
    let mut bodies = std::collections::BTreeMap::new();
    for srv in servers {
        let ServerTransport::Http { url, headers } = &srv.transport else {
            continue;
        };
        let id = super::servers::codex_server_id(&srv.id);
        if headers.is_empty() || id.is_empty() || id.eq_ignore_ascii_case("cockpit") {
            continue;
        }
        let pairs = headers
            .iter()
            .map(|(k, v)| format!("{} = {}", serde_json::json!(k), serde_json::json!(v)))
            .collect::<Vec<_>>()
            .join(", ");
        let mut body = format!("url = {}\nhttp_headers = {{ {pairs} }}", serde_json::json!(url));
        if srv.id.eq_ignore_ascii_case("canva") {
            body.push_str("\ntool_timeout_sec = 90");
        }
        bodies.insert(id, body);
    }
    bodies
}

/// La marca deja de coincidir si el usuario reutiliza la sección o cambia sus credenciales.
fn managed_header(id: &str, body: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("{id}\n{body}"));
    format!("[mcp_servers.{id}] # cockpit-managed-http {hash:x}")
}

fn cockpit_body(servers: &[ServerSpec]) -> Option<String> {
    let cockpit = servers.iter().find(|s| s.id.eq_ignore_ascii_case("cockpit"))?;
    let ServerTransport::Stdio { command, args, .. } = &cockpit.transport else {
        return None;
    };
    let args = args.iter().map(|a| serde_json::json!(a).to_string()).collect::<Vec<_>>().join(", ");
    Some(format!(
        "command = {}\nargs = [{args}]\nstartup_timeout_sec = 60\ntool_timeout_sec = 600",
        serde_json::json!(command)
    ))
}

/// Busca tablas sin confundir el texto de instrucciones multilínea con configuración.
fn toml_tables(raw: &str) -> Vec<usize> {
    let mut offsets = vec![0];
    let mut multiline: Option<&str> = None;
    let mut offset = 0;
    for line in raw.split_inclusive('\n') {
        let trimmed = line.trim_start_matches('\u{feff}').trim_start();
        if multiline.is_none() && trimmed.starts_with('[') && offset != 0 {
            offsets.push(offset);
        }
        let mut rest = line;
        while !rest.is_empty() {
            if let Some(delimiter) = multiline {
                let Some((_, tail)) = rest.split_once(delimiter) else { break };
                rest = tail;
                multiline = None;
            } else if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                multiline = Some(&rest[..3]);
                rest = &rest[3..];
            } else if rest.starts_with('#') {
                break;
            } else if rest.starts_with(['"', '\'']) {
                let quote = rest.as_bytes()[0];
                let mut i = 1;
                while i < rest.len() && rest.as_bytes()[i] != quote {
                    i += if quote == b'"' && rest.as_bytes()[i] == b'\\' { 2 } else { 1 };
                }
                rest = rest.get(i + 1..).unwrap_or_default();
            } else {
                rest = rest.trim_start_matches(|c| !matches!(c, '"' | '\'' | '#'));
            }
        }
        offset += line.len();
    }
    offsets.push(raw.len());
    offsets
}

fn toml_key(key: &str) -> &str {
    key.trim().trim_matches(['"', '\''])
}

/// Sólo se sustituyen bloques propios. Una sección manual, incluso con el mismo
/// identificador normalizado, reserva el nombre y se copia literalmente.
fn update_codex_toml(raw: &str, servers: &[ServerSpec], previous: &[ServerSpec]) -> String {
    let mut active = codex_http_bodies(servers);
    let legacy = codex_http_bodies(previous);
    let mut cockpit = cockpit_body(servers);
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(raw.len());
    let raw = if let Some(text) = raw.strip_prefix('\u{feff}') {
        out.push('\u{feff}');
        text
    } else {
        raw
    };

    for bounds in toml_tables(raw).windows(2) {
        let section = &raw[bounds[0]..bounds[1]];
        let header = section.lines().next().unwrap_or_default();
        let table = header.split('#').next().unwrap_or_default().trim();
        let name = table.strip_prefix('[').and_then(|s| s.strip_suffix(']'));
        let mut parts = name.unwrap_or_default().split('.').map(toml_key);
        let mcp = parts.next() == Some("mcp_servers");
        let id = parts.next();
        if name.is_none() || (mcp && id.is_none()) {
            // También se admiten mcp_servers.id.url y [mcp_servers] con tablas en línea.
            for line in section.lines() {
                let Some((key, _)) = line.split_once('=') else { continue };
                let mut keys = key.split('.').map(toml_key);
                if !mcp && keys.next() != Some("mcp_servers") {
                    continue;
                }
                match keys.next() {
                    Some("cockpit") => cockpit = None,
                    Some(key) => {
                        active.remove(key);
                    }
                    None => {
                        active.clear();
                        cockpit = None;
                    }
                }
            }
        }
        let Some(id) = id.filter(|_| mcp && parts.next().is_none()) else {
            out.push_str(section);
            continue;
        };
        let is_cockpit = id == "cockpit";
        let next = if is_cockpit { cockpit.take() } else { active.remove(id) };
        let count = if is_cockpit {
            4
        } else if id.eq_ignore_ascii_case("canva") {
            3
        } else {
            2
        };
        let body = section.lines().skip(1).take(count).collect::<Vec<_>>().join("\n");
        let used = section.split_inclusive('\n').take(count + 1).map(str::len).sum::<usize>();
        let tail = &section[used..];
        let owned = if is_cockpit {
            next.is_some()
                && body.starts_with("command = ")
                && body.contains("\nargs = [\"--mcp-bridge\"")
                && body.ends_with("\nstartup_timeout_sec = 60\ntool_timeout_sec = 600")
        } else {
            (header == managed_header(id, &body)
                || (header == format!("[mcp_servers.{id}]") && legacy.get(id) == Some(&body)))
                && tail.lines().all(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
        };
        if !owned {
            out.push_str(section);
            continue;
        }
        if let Some(body) = next {
            let title = if is_cockpit { header.to_string() } else { managed_header(id, &body) };
            out.push_str(&format!("{title}\n{body}\n").replace('\n', eol));
        }
        out.push_str(tail);
    }

    let mut append = |title: &str, body: &str| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!("{title}\n{body}\n").replace('\n', eol));
    };
    if let Some(body) = cockpit {
        append("[mcp_servers.cockpit]", &body);
    }
    for (id, body) in active {
        append(&managed_header(&id, &body), &body);
    }
    out
}

pub(super) fn sync_codex_config_mcp(servers: &[ServerSpec], previous: &[ServerSpec]) {
    let codex_dir = std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".codex"))
        });
    let Some(codex_dir) = codex_dir else {
        return;
    };
    let cfg_path = codex_dir.join("config.toml");
    let Ok(existing) = std::fs::read_to_string(&cfg_path) else {
        return;
    };
    let updated = update_codex_toml(&existing, servers, previous);
    if updated != existing {
        let _ = crate::workspace_state::atomic_write_bytes(&cfg_path, updated.as_bytes());
    }
}

#[cfg(test)]
mod codex_tests {
    use super::super::servers::{previous_servers, servers_to_claude_json};
    use super::*;

    fn http(id: &str, token: &str) -> ServerSpec {
        ServerSpec {
            id: id.into(),
            transport: ServerTransport::Http {
                url: "https://example.org/mcp".into(),
                headers: vec![("Authorization".into(), format!("Bearer {token}"))],
            },
        }
    }

    #[test]
    fn codex_removes_only_managed_http_even_without_local_cockpit() {
        let user = concat!(
            "\u{feff}model = \"test\"\r\n",
            "[mcp_servers.user]\r\nurl = \"https://example.org/mcp\"\r\n",
            "[mcp_servers.user.http_headers]\r\nAuthorization = \"Bearer user\"\r\n",
        );
        let active = [http("my-api", "first"), http("canva", "second")];
        let initial = update_codex_toml(user, &active, &[]);
        assert!(initial.contains("[mcp_servers.my_api]"));
        assert!(initial.contains("tool_timeout_sec = 90\r\n"));
        assert_eq!(update_codex_toml(&initial, &active, &active), initial);
        let tail = "# keep\r\n[mcp_servers.my_api_other]\r\ncommand = 'other'\r\n";
        let rotated = update_codex_toml(&(initial + tail), &[http("canva", "third")], &[]);
        assert!(!rotated.contains("Bearer first"));
        assert!(!rotated.contains("Bearer second"));
        assert!(rotated.contains("Bearer third"));
        assert_eq!(update_codex_toml(&rotated, &[], &[]), format!("{user}{tail}"));
    }

    #[test]
    fn codex_preserves_manual_collisions_and_modified_blocks() {
        let active = [http("my-api", "generated")];
        for user in [
            "mcp_servers.my_api.url = 'mine'\n",
            "[mcp_servers]\nmy_api = { url = 'mine' }\n",
            "[mcp_servers.my_api]\nurl = 'mine'\nhttp_headers = { A = 'keep' }\n",
            "[mcp_servers.\"my_api\"] # manual\ncommand = 'mine'\n",
            "[mcp_servers.my_api]\nurl = 'mine'\n[mcp_servers.my_api.http_headers]\nA = 'keep'\n",
        ] {
            assert_eq!(update_codex_toml(user, &active, &[]), user);
            assert_eq!(update_codex_toml(user, &[], &active), user);
        }
        let generated = update_codex_toml("", &active, &[]);
        let edited = generated.replace("Bearer generated", "Bearer mine");
        assert_eq!(update_codex_toml(&edited, &[], &active), edited);
        let instructions = format!("instructions = \"\"\"\n{generated}\"\"\"\n");
        assert_eq!(update_codex_toml(&instructions, &[], &active), instructions);
    }

    #[test]
    fn codex_legacy_http_requires_exact_previous_config() {
        let active = [http("canva", "old")];
        let prior = previous_servers(&servers_to_claude_json(&active));
        assert_eq!(prior, active);
        let legacy = concat!(
            "[mcp_servers.canva]\nurl = \"https://example.org/mcp\"\n",
            "http_headers = { \"Authorization\" = \"Bearer old\" }\ntool_timeout_sec = 90\n"
        );
        assert_eq!(update_codex_toml(legacy, &[], &[]), legacy);
        assert_eq!(update_codex_toml(legacy, &[], &prior), "");
        let refreshed = update_codex_toml(legacy, &[http("canva", "rotated")], &prior);
        assert!(refreshed.contains("Bearer rotated"));
        assert_eq!(update_codex_toml(&refreshed, &[], &[]), "");
    }

    #[test]
    fn codex_updates_pc_permission_without_removing_user_subtables() {
        let cockpit = ServerSpec {
            id: "cockpit".into(),
            transport: ServerTransport::Stdio {
                command: "cockpit".into(),
                args: vec!["--mcp-bridge".into()],
                env: vec![],
            },
        };
        let active = [cockpit, http("canva", "test")];
        let user = "[mcp_servers.cockpit.env]\nMY_KEY = 'keep'\n";
        let raw = update_codex_toml("", &active[..1], &[])
            .replace("\"--mcp-bridge\"", "\"--mcp-bridge\", \"--pc-control\"")
            + user;
        let updated = update_codex_toml(&raw, &active, &[]);
        assert!(!updated.contains("--pc-control"));
        assert!(updated.contains(user));
        let mut no_token = active.clone();
        if let ServerTransport::Http { headers, .. } = &mut no_token[1].transport {
            headers.clear();
        }
        let result = update_codex_toml(&updated, &no_token, &active);
        assert!(!result.contains("canva"));
        assert!(result.ends_with(user));
    }
}

/// Updates `mcpServers.cockpit` inside `cfg_path` atomically ONLY when that entry differs.
/// Returns `true` if the file was rewritten, or `false` on a no-op / skip.
pub(super) fn sync_claude_config_mcp_at(cfg_path: &std::path::Path, servers: &[ServerSpec]) -> bool {
    if !cfg_path.is_file() {
        return false;
    }
    let Some(cockpit) = servers.iter().find(|s| s.id.eq_ignore_ascii_case("cockpit")) else {
        return false;
    };
    let ServerTransport::Stdio { command, args, .. } = &cockpit.transport else {
        return false;
    };
    let Ok(existing) = std::fs::read_to_string(cfg_path) else {
        return false;
    };
    let Ok(mut root) =
        serde_json::from_str::<serde_json::Value>(existing.trim_start_matches('\u{feff}'))
    else {
        return false;
    };
    let Some(root_obj) = root.as_object_mut() else {
        return false;
    };
    let desired = serde_json::json!({
        "type": "stdio",
        "command": command,
        "args": args,
    });
    if root_obj
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .and_then(|m| m.get("cockpit"))
        == Some(&desired)
    {
        return false;
    }
    let entry = root_obj
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !entry.is_object() {
        *entry = serde_json::json!({});
    }
    if let Some(map) = entry.as_object_mut() {
        map.insert("cockpit".into(), desired);
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&root) {
        return crate::workspace_state::atomic_write_bytes(cfg_path, pretty.as_bytes()).is_ok();
    }
    false
}

/// Keeps `~/.claude.json` (`mcpServers.cockpit`) synchronized so Claude Code / voice clients
/// can invoke Cockpit MCP tools natively without truncating or rewriting when unchanged.
pub(super) fn sync_claude_config_mcp(servers: &[ServerSpec]) {
    let cfg_path = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(|dir| PathBuf::from(dir).join(".claude.json"))
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".claude.json"))
        });
    let Some(cfg_path) = cfg_path else {
        return;
    };
    let _ = sync_claude_config_mcp_at(&cfg_path, servers);
}

#[cfg(test)]
mod claude_tests {
    use super::*;

    fn cockpit_spec(cmd: &str, args: &[&str]) -> ServerSpec {
        ServerSpec {
            id: "cockpit".into(),
            transport: ServerTransport::Stdio {
                command: cmd.into(),
                args: args.iter().map(|s| (*s).to_string()).collect(),
                env: vec![],
            },
        }
    }

    #[test]
    fn sync_claude_config_is_noop_when_cockpit_entry_matches_regardless_of_key_order() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join(".claude.json");
        // Deliberately non-alphabetical key order and compact formatting to verify no rewrite occurs.
        let original = r#"{"zKeepOrder":true,"oauthAccount":{"emailAddress":"dev@example.com"},"mcpServers":{"other":{"command":"x"},"cockpit":{"args":["--mcp-bridge"],"command":"cockpit-mcp","type":"stdio"}}}"#;
        std::fs::write(&cfg_path, original).unwrap();

        let servers = [cockpit_spec("cockpit-mcp", &["--mcp-bridge"])];
        let rewritten = sync_claude_config_mcp_at(&cfg_path, &servers);
        assert!(!rewritten, "must NOT rewrite ~/.claude.json when mcpServers.cockpit matches");
        assert_eq!(std::fs::read_to_string(&cfg_path).unwrap(), original);
    }

    #[test]
    fn sync_claude_config_updates_atomically_and_preserves_oauth_account() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join(".claude.json");
        let original = r#"{"oauthAccount":{"emailAddress":"dev@example.com","organizationType":"claude_pro"},"mcpServers":{"other":{"command":"keep"},"cockpit":{"type":"stdio","command":"old-bin","args":["--mcp-bridge"]}}}"#;
        std::fs::write(&cfg_path, original).unwrap();

        let servers = [cockpit_spec("new-bin", &["--mcp-bridge", "--pc-control"])];
        let rewritten = sync_claude_config_mcp_at(&cfg_path, &servers);
        assert!(rewritten);

        let updated: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
        assert_eq!(
            updated["oauthAccount"]["emailAddress"].as_str(),
            Some("dev@example.com")
        );
        assert_eq!(
            updated["mcpServers"]["other"]["command"].as_str(),
            Some("keep")
        );
        assert_eq!(
            updated["mcpServers"]["cockpit"]["command"].as_str(),
            Some("new-bin")
        );
        assert_eq!(
            updated["mcpServers"]["cockpit"]["args"],
            serde_json::json!(["--mcp-bridge", "--pc-control"])
        );
        // Second call with identical servers is a strict no-op.
        assert!(!sync_claude_config_mcp_at(&cfg_path, &servers));
    }
}
