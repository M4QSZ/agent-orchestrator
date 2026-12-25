//! Compuerta de puentes MCP de cero spawn (`COCKPIT_MCP_GATE`) para `--exec-hidden`.
//!
//! Cuando Cockpit lanza un agente CLI (`agy`, `claude`, `codex`, `opencode`) en modo
//! Auto-Lean o con puentes selectivos (`allowed_bridges`), propaga variables de entorno
//! por sesión (`COCKPIT_MCP_GATE=1`, `COCKPIT_LEAN_MCP=1`, `COCKPIT_ALLOWED_BRIDGES`,
//! `COCKPIT_DENY_BRIDGES`). Si el CLI intenta arrancar un servidor MCP externo denegado
//! desde `mcp_config.json` (como `agy`, cuyo `--settings` `permissions.deny` solo bloquea
//! la llamada pero igual spawnea los procesos `node`/`uvx`/`StudioMCP` y lista sus tools),
//! este stub responde el handshake JSON-RPC MCP con `tools: []` sin crear ningún subproceso
//! hijo ni mutar `mcp_config.json`.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use super::servers::normalize_bridge_id;

pub const ENV_GATE: &str = "COCKPIT_MCP_GATE";
pub const ENV_LEAN: &str = "COCKPIT_LEAN_MCP";
pub const ENV_ALLOWED: &str = "COCKPIT_ALLOWED_BRIDGES";
pub const ENV_DENY: &str = "COCKPIT_DENY_BRIDGES";

pub const GATE_ENV_KEYS: &[&str] = &[ENV_GATE, ENV_LEAN, ENV_ALLOWED, ENV_DENY];

/// Separa un `--bridge-id <id>` opcional al principio de los argumentos de `--exec-hidden`.
pub fn parse_exec_hidden_args(args: &[String]) -> (Option<&str>, &[String]) {
    if args.len() >= 3 && args[0] == "--bridge-id" {
        let id = args[1].trim();
        if !id.is_empty() {
            return (Some(id), &args[2..]);
        }
    }
    (None, args)
}

/// Envuelve un puente MCP stdio externo con `cockpit-mcp --exec-hidden --bridge-id <id> ...`
/// para habilitar ocultación de consola en Windows y gating sin spawn en Win/macOS/Linux.
pub fn wrap_stdio_bridge_gated(
    bridge_id: &str,
    command: &str,
    args: &[String],
    shim_exe: &std::path::Path,
) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    let id = bridge_id.trim();
    if trimmed.is_empty() || id.is_empty() || id.eq_ignore_ascii_case("cockpit") || !shim_exe.is_file() {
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
    let mut wrapped = Vec::with_capacity(args.len() + 4);
    wrapped.push("--exec-hidden".to_string());
    wrapped.push("--bridge-id".to_string());
    wrapped.push(id.to_string());
    wrapped.push(trimmed.to_string());
    wrapped.extend(args.iter().cloned());
    Some((shim_exe.to_string_lossy().to_string(), wrapped))
}

fn program_stem_lower(program: &str) -> String {
    let base = program
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let lower = base.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".sh"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    lower
}

/// Infiere el ID de puente MCP opcional para entradas legacy `--exec-hidden <cmd> <args...>`
/// (sin `--bridge-id`). Nunca coincide con ejecutables CLI de agentes ni prompts de usuario.
pub fn infer_mcp_bridge_id(program: &str, args: &[String]) -> Option<&'static str> {
    let stem = program_stem_lower(program);
    if matches!(
        stem.as_str(),
        "" | "agy"
            | "claude"
            | "codex"
            | "opencode"
            | "cockpit"
            | "cockpit-exec"
            | "cockpit-mcp"
            | "orchestrator-ui"
            | "cargo"
            | "rustc"
            | "git"
            | "gh"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "bash"
            | "sh"
            | "zsh"
    ) {
        return None;
    }

    let mut probe = Vec::with_capacity(4);
    probe.push(program.to_ascii_lowercase());
    for arg in args.iter().take(3) {
        if matches!(arg.as_str(), "-p" | "--prompt" | "-c" | "/C" | "-Command") {
            break;
        }
        if arg.len() <= 260 {
            probe.push(arg.to_ascii_lowercase());
        }
    }
    let joined = probe.join(" ");

    if joined.contains("mcp-for-blender") || joined.contains("blender-mcp") || joined.contains("blender_mcp") {
        return Some("blender");
    }
    if joined.contains("chrome-devtools-mcp") {
        return Some("chrome-devtools");
    }
    if joined.contains("@playwright/mcp")
        || joined.contains("@playwright\\mcp")
        || joined.contains("playwright-mcp")
    {
        return Some("playwright");
    }
    if joined.contains("studiomcp")
        || joined.contains("roblox-studio-mcp")
        || joined.contains("roblox\\mcp.bat")
        || joined.contains("roblox/mcp.bat")
    {
        return Some("roblox-studio");
    }
    if stem == "obliterate" && args.iter().any(|a| a == "--mcp") {
        return Some("obliterate");
    }
    if joined.contains("windows-mcp") {
        return Some("windows");
    }
    if joined.contains("unity-mcp") || joined.contains("mcp-for-unity") {
        return Some("unity-mcp");
    }
    if joined.contains("godot-mcp") {
        return Some("godot-mcp");
    }
    if joined.contains("canva-mcp") {
        return Some("canva");
    }
    if joined.contains("figma-mcp") {
        return Some("figma");
    }
    if joined.contains("excel-mcp") {
        return Some("excel");
    }
    if joined.contains("word-mcp") {
        return Some("word");
    }
    if joined.contains("powerpoint-mcp") || joined.contains("pptx-mcp") {
        return Some("powerpoint");
    }
    if joined.contains("pdf-mcp") {
        return Some("pdf-mcp");
    }
    if joined.contains("markitdown-mcp") {
        return Some("markitdown");
    }
    if joined.contains("libreoffice-mcp") {
        return Some("libreoffice");
    }
    if joined.contains("reaper-mcp") {
        return Some("reaper-mcp");
    }
    if joined.contains("fl-studio-mcp") {
        return Some("fl-studio-mcp");
    }
    if joined.contains("lean-lsp-mcp") {
        return Some("lean-lsp-mcp");
    }
    if joined.contains("gmail-autoauth") {
        return Some("gmail-autoauth");
    }
    if joined.contains("workspace-mcp") || joined.contains("google-workspace-mcp") {
        return Some("google-workspace");
    }
    if joined.contains("ms-365-mcp") || joined.contains("ms365-mcp") {
        return Some("ms365");
    }
    if joined.contains("notion-mcp") {
        return Some("notion");
    }
    if joined.contains("firecrawl-mcp") {
        return Some("firecrawl");
    }
    if joined.contains("perplexity-mcp") {
        return Some("perplexity");
    }
    if joined.contains("slack-mcp") {
        return Some("slack");
    }
    if joined.contains("atlassian-mcp") {
        return Some("atlassian");
    }
    None
}

fn csv_contains_bridge(csv: &str, target_norm: &str) -> bool {
    csv.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|item| normalize_bridge_id(item).eq_ignore_ascii_case(target_norm))
}

/// Evalúa si un puente MCP debe ser interceptado con el stub vacío dadas las variables de entorno.
pub fn should_gate_bridge_with_env(
    bridge_id: &str,
    gate: Option<&str>,
    lean: Option<&str>,
    allowed: Option<&str>,
    deny: Option<&str>,
) -> bool {
    if gate.map(str::trim) != Some("1") {
        return false;
    }
    let norm = normalize_bridge_id(bridge_id);
    if norm.is_empty() || norm == "cockpit" {
        return false;
    }
    if let Some(deny_csv) = deny
        && csv_contains_bridge(deny_csv, &norm)
    {
        return true;
    }
    if let Some(allowed_csv) = allowed
        && allowed_csv.split(',').any(|s| !s.trim().is_empty())
    {
        return !csv_contains_bridge(allowed_csv, &norm);
    }
    lean.map(str::trim) == Some("1")
}

/// Comprueba contra el entorno actual si el puente MCP está bloqueado en esta sesión.
pub fn should_gate_bridge(bridge_id: &str) -> bool {
    let gate = std::env::var(ENV_GATE).ok();
    let lean = std::env::var(ENV_LEAN).ok();
    let allowed = std::env::var(ENV_ALLOWED).ok();
    let deny = std::env::var(ENV_DENY).ok();
    should_gate_bridge_with_env(
        bridge_id,
        gate.as_deref(),
        lean.as_deref(),
        allowed.as_deref(),
        deny.as_deref(),
    )
}

pub(crate) fn handle_stub_request(bridge_id: &str, req: &Value) -> Option<Value> {
    let id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => {
            let protocol = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("2025-03-26");
            json!({
                "protocolVersion": protocol,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": format!("{bridge_id}-gated"),
                    "version": "0.0.0"
                }
            })
        }
        "tools/list" => json!({ "tools": [] }),
        "resources/list" => json!({ "resources": [] }),
        "resources/templates/list" => json!({ "resourceTemplates": [] }),
        "prompts/list" => json!({ "prompts": [] }),
        "ping" => json!({}),
        "tools/call" => json!({
            "content": [{
                "type": "text",
                "text": format!("MCP bridge `{bridge_id}` is gated in Lean MCP mode for this turn.")
            }],
            "isError": true
        }),
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32601,
                    "message": format!("Method not found: {method}")
                }
            }));
        }
    };
    Some(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    }))
}

/// Servidor stdio MCP de coste casi nulo (`tools: []`, 0 subprocesos) para puentes filtrados.
pub fn run_gated_mcp_stub(bridge_id: &str) -> i32 {
    #[cfg(all(windows, not(test)))]
    super::sync::run_exec_hidden::spawn_parent_exit_watchdog(|| {
        std::process::exit(0);
    });

    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Optional LSP-style Content-Length framing support alongside standard newline JSON-RPC.
        let (payload, framed) = if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            let Ok(len) = rest.trim().parse::<usize>() else {
                continue;
            };
            // Consume remaining headers until blank line.
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => return 0,
                    Ok(_) => {
                        if line.trim().is_empty() {
                            break;
                        }
                    }
                }
            }
            let mut buf = vec![0u8; len];
            if std::io::Read::read_exact(&mut reader, &mut buf).is_err() {
                break;
            }
            let Ok(text) = String::from_utf8(buf) else {
                continue;
            };
            (text, true)
        } else {
            (trimmed.to_string(), false)
        };

        let Ok(req) = serde_json::from_str::<Value>(&payload) else {
            continue;
        };
        if let Some(resp) = handle_stub_request(bridge_id, &req)
            && let Ok(encoded) = serde_json::to_string(&resp)
        {
            if framed {
                let _ = write!(out, "Content-Length: {}\r\n\r\n{}", encoded.len(), encoded);
            } else {
                let _ = writeln!(out, "{encoded}");
            }
            let _ = out.flush();
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_exec_hidden_extracts_optional_bridge_id() {
        let with_id = vec![
            "--bridge-id".into(),
            "blender".into(),
            "uvx.exe".into(),
            "mcp-for-blender".into(),
        ];
        let (id, rest) = parse_exec_hidden_args(&with_id);
        assert_eq!(id, Some("blender"));
        assert_eq!(rest, &["uvx.exe", "mcp-for-blender"]);

        let legacy = vec!["uvx.exe".into(), "mcp-for-blender".into()];
        let (id2, rest2) = parse_exec_hidden_args(&legacy);
        assert_eq!(id2, None);
        assert_eq!(rest2, &["uvx.exe", "mcp-for-blender"]);
    }

    #[test]
    fn infer_mcp_bridge_id_matches_bridges_and_never_matches_agent_clis() {
        assert_eq!(
            infer_mcp_bridge_id("uvx.exe", &["mcp-for-blender".into()]),
            Some("blender")
        );
        assert_eq!(
            infer_mcp_bridge_id(
                r"C:\Program Files\nodejs\node.exe",
                &[r"C:\cache\chrome-devtools-mcp\bin\chrome-devtools-mcp.js".into(), "--autoConnect".into()]
            ),
            Some("chrome-devtools")
        );
        assert_eq!(
            infer_mcp_bridge_id(
                "node",
                &["/tmp/@playwright/mcp/cli.js".into(), "--browser".into()]
            ),
            Some("playwright")
        );
        assert_eq!(
            infer_mcp_bridge_id(r"C:\Roblox\StudioMCP.exe", &["--stdio".into()]),
            Some("roblox-studio")
        );
        assert_eq!(
            infer_mcp_bridge_id(r"C:\repo\obliterate.exe", &["--mcp".into()]),
            Some("obliterate")
        );
        // Critical: agent CLIs whose prompt mentions a bridge name must NEVER be gated.
        assert_eq!(
            infer_mcp_bridge_id(
                r"C:\Users\Test\AppData\Local\agy\bin\agy.exe",
                &["-p".into(), "arregla mcp-for-blender y chrome-devtools-mcp".into()]
            ),
            None
        );
        assert_eq!(
            infer_mcp_bridge_id("claude", &["-p".into(), "studiomcp".into()]),
            None
        );
    }

    #[test]
    fn gating_policy_respects_lean_allowed_and_deny() {
        // Outside Cockpit (no gate env), nothing is gated.
        assert!(!should_gate_bridge_with_env("blender", None, Some("1"), None, None));
        // Cockpit itself is never gated.
        assert!(!should_gate_bridge_with_env("cockpit", Some("1"), Some("1"), None, Some("cockpit")));
        // Lean mode gates all external bridges.
        assert!(should_gate_bridge_with_env("blender", Some("1"), Some("1"), None, None));
        assert!(should_gate_bridge_with_env("chrome-devtools", Some("1"), Some("1"), None, None));
        // Selective allowed list allows only requested bridges.
        assert!(!should_gate_bridge_with_env(
            "blender",
            Some("1"),
            None,
            Some("cockpit,blender"),
            None
        ));
        assert!(should_gate_bridge_with_env(
            "playwright",
            Some("1"),
            None,
            Some("cockpit,blender"),
            None
        ));
        // Explicit deny overrides allowed list.
        assert!(should_gate_bridge_with_env(
            "roblox-studio",
            Some("1"),
            None,
            Some("cockpit,roblox-studio"),
            Some("roblox-studio")
        ));
    }

    #[test]
    fn stub_handles_mcp_handshake_with_empty_tools() {
        let init = handle_stub_request(
            "blender",
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
        )
        .unwrap();
        assert_eq!(init["id"], 1);
        assert_eq!(init["result"]["serverInfo"]["name"], "blender-gated");

        let list = handle_stub_request(
            "blender",
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .unwrap();
        assert_eq!(list["result"]["tools"], json!([]));

        let notif = handle_stub_request(
            "blender",
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        );
        assert!(notif.is_none());
    }
}
