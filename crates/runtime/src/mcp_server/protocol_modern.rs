//! Extensiones MCP modernas (`2025-06-18` / `2025-11-25` / `2026-07-28`) para el servidor integrado de Cockpit:
//! - `server/discover` y documento `/.well-known/mcp.json` (HTTP JSON-RPC stateless; sin SSE ni OAuth 2.1).
//! - `tasks/list`, `tasks/get`, `tasks/cancel` (delega trabajos en segundo plano, cola y timers).
//! - `prompts/list` y `prompts/get` (expone los `/skills` locales e integrados como MCP Prompts).
//! - `resources/list` y `resources/read` (`cockpit://status`, `cockpit://bridges/catalog`, `cockpit://workspace/chats`, `cockpit://security/trust`).
//! - `structuredContent` automático en respuestas JSON válidas y `annotations` completas por tool.

use serde_json::{Value, json};

use crate::{app_settings, bridges, hooks, live_voice, offload, resource_guard, skills, timers};

const PROTOCOL_VERSIONS: [&str; 5] =
    ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Documento de descubrimiento MCP (`/.well-known/mcp.json` y `server/discover`).
pub(super) fn discovery_document(endpoint_url: &str) -> Value {
    json!({
        "name": "cockpit",
        "version": env!("CARGO_PKG_VERSION"),
        // Clients that discover before initialize require the complete cache
        // contract, including both fields even when no caching is allowed.
        "resultType": "complete",
        "supportedVersions": PROTOCOL_VERSIONS,
        "ttlMs": 0,
        "cacheScope": "private",
        "_meta": {
            "io.modelcontextprotocol/serverInfo": {
                "name": "cockpit",
                "version": env!("CARGO_PKG_VERSION")
            }
        },
        // Retain Cockpit's original well-known metadata for older consumers.
        "protocolVersions": PROTOCOL_VERSIONS,
        "transports": {
            "stdio": { "command": "orchestrator-ui", "args": ["--mcp-bridge"] },
            "httpJsonRpc": {
                "endpoint": endpoint_url,
                "stateless": true,
                "sse": false,
                "oauth21": false
            }
        },
        "capabilities": {
            "tools": { "listChanged": false },
            "prompts": { "listChanged": false },
            "resources": { "subscribe": false, "listChanged": false },
            "tasks": { "list": true, "get": true, "cancel": true }
        },
        "security": {
            "sandboxBackend": hooks::sandbox_backend_name(),
            "sandboxScope": "hooks",
            "sandboxFsNetIsolation": hooks::sandbox_supports_fs_and_net_isolation(),
            "workspaceTrust": true,
            "taintGuard": true
        }
    })
}

pub(super) fn handle_server_discover(id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": discovery_document(&format!("http://{}:{}/mcp", std::net::Ipv4Addr::LOCALHOST, super::DEFAULT_HTTP_PORT))
    })
}

pub(super) fn normalize_job_status(state: &str, exit_code: Option<i32>) -> &'static str {
    match state.trim().to_ascii_lowercase().as_str() {
        "queued" | "running" | "en espera" | "ejecutando" => "working",
        "done" | "ok" | "completed" | "listo" => "completed",
        "cancelled" | "canceled" | "cancelado" => "cancelled",
        "failed" | "error" | "fallido" => "failed",
        _ => {
            if exit_code == Some(0) {
                "completed"
            } else {
                "failed"
            }
        }
    }
}

/// Lista tareas asíncronas activas/recientes de Cockpit en formato MCP 2.0 (`tasks/list`).
pub(super) fn handle_tasks_list(id: Value) -> Value {
    let mut tasks = Vec::new();
    let now = chrono::Utc::now().timestamp();
    for job in resource_guard::bridge_jobs().into_iter().rev().take(24) {
        let status = normalize_job_status(&job.state, job.exit_code);
        tasks.push(json!({
            "taskId": format!("job:{}", job.id),
            "status": status,
            "statusMessage": job.command,
            "createdAt": job.submitted_at,
            "kind": "command_job"
        }));
    }
    for t in timers::list_timers(Some(resource_guard::bridge_thread().as_deref().unwrap_or("active"))).into_iter().take(16) {
        tasks.push(json!({
            "taskId": format!("timer:{}", t.id),
            "status": if t.fire_at <= now { "completed" } else { "working" },
            "statusMessage": t.label,
            "createdAt": t.created_at,
            "kind": "timer"
        }));
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "tasks": tasks }
    })
}

pub(super) fn handle_tasks_get(id: Value, params: &Value) -> Value {
    let task_id = params
        .get("taskId")
        .or_else(|| params.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if let Some(job_id) = task_id.strip_prefix("job:")
        && let Some(job) = resource_guard::bridge_job(job_id)
    {
        let tail: String = job.output.chars().rev().take(1_200).collect::<String>().chars().rev().collect();
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "taskId": task_id,
                "status": normalize_job_status(&job.state, job.exit_code),
                "statusMessage": job.command,
                "outputTail": tail
            }
        });
    }
    if let Some(tid) = task_id.strip_prefix("timer:")
        && let Some(t) = timers::list_timers(Some(resource_guard::bridge_thread().as_deref().unwrap_or("active"))).into_iter().find(|x| x.id == tid)
    {
        let now = chrono::Utc::now().timestamp();
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "taskId": task_id,
                "status": if t.fire_at <= now { "completed" } else { "working" },
                "statusMessage": t.label,
                "fireAt": t.fire_at
            }
        });
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": -32002, "message": format!("Task not found: {task_id}") }
    })
}

pub(super) fn handle_tasks_cancel(id: Value, params: &Value) -> Value {
    let task_id = params
        .get("taskId")
        .or_else(|| params.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if let Some(job_id) = task_id.strip_prefix("job:") {
        return match resource_guard::cancel(job_id) {
            Ok(()) => json!({ "jsonrpc": "2.0", "id": id, "result": { "taskId": task_id, "status": "cancelled" } }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32002, "message": e } }),
        };
    }
    if let Some(tid) = task_id.strip_prefix("timer:") {
        return match timers::cancel_owned_timer(tid, resource_guard::bridge_thread().as_deref().unwrap_or("active")) {
            Ok(true) => json!({ "jsonrpc": "2.0", "id": id, "result": { "taskId": task_id, "status": "cancelled" } }),
            Ok(false) => json!({ "jsonrpc":"2.0", "id":id, "error":{"code":-32002,"message":"Task not found"} }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32002, "message": e } }),
        };
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": -32002, "message": format!("Unknown taskId: {task_id}") }
    })
}

fn skill_prompt_cwd() -> std::path::PathBuf {
    std::env::var_os("COCKPIT_PROJECT_ROOT")
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var_os("COCKPIT_COORD_PROJECT").filter(|s| !s.is_empty()))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")))
}

/// Lista todos los `/skills` de Cockpit como prompts MCP estándar (`prompts/list`).
pub(super) fn handle_prompts_list(id: Value) -> Value {
    let cwd = skill_prompt_cwd();
    let list: Vec<Value> = skills::discover_skills(&cwd)
        .into_iter()
        .map(|s| {
            json!({
                "name": s.name,
                "description": s.description,
                "arguments": [{
                    "name": "context",
                    "description": "Optional user task, file path, or extra parameters for this skill.",
                    "required": false
                }]
            })
        })
        .collect();
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "prompts": list }
    })
}

/// Resuelve un prompt MCP concreto (`prompts/get`) por nombre de skill.
pub(super) fn handle_prompts_get(id: Value, params: &Value) -> Value {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .trim_start_matches('/');
    let cwd = skill_prompt_cwd();
    let Some(mut body) = skills::expand_named_skill(name, &cwd) else {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": format!("Unknown MCP prompt `{name}`") }
        });
    };
    let description = skills::discover_skills(&cwd)
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .map(|s| s.description)
        .unwrap_or_default();
    if let Some(extra) = params
        .get("arguments")
        .and_then(|a| a.get("context"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body.push_str("\n\nUser context:\n");
        body.push_str(extra);
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "description": description,
            "messages": [{
                "role": "user",
                "content": { "type": "text", "text": body }
            }]
        }
    })
}

/// Declara los recursos MCP en vivo de solo lectura (`resources/list`).
pub(super) fn handle_resources_list(id: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "resources": [
                {
                    "uri": "cockpit://status",
                    "name": "Cockpit Live Status",
                    "description": "Current Cockpit app settings snapshot, Live Voice BYOK readiness, and enabled bridges summary.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "cockpit://bridges/catalog",
                    "name": "Cockpit MCP Bridge Catalog",
                    "description": "All built-in and custom MCP bridges with transport type and enabled state.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "cockpit://workspace/chats",
                    "name": "Cockpit Local Chats",
                    "description": "Compact summary of active and recent Cockpit local threads.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "cockpit://security/trust",
                    "name": "Cockpit Workspace Trust & Hook Sandbox",
                    "description": "Active hook sandbox backend and trusted workspaces registry.",
                    "mimeType": "application/json"
                }
            ]
        }
    })
}

fn bridge_catalog(state: &bridges::State, custom: &[bridges::CustomBridge]) -> Value {
    // Lista explícita de campos públicos. Las URL, argumentos y variables pueden contener secretos.
    let entry = |id: &str, name: &str, category: &str, http: bool, enabled: bool| {
        json!({
            "id": id,
            "name": name,
            "category": category,
            "transport": if http { "streamable-http" } else { "stdio" },
            "enabled": enabled
        })
    };
    let mut items = Vec::with_capacity(bridges::CATALOG.len() + custom.len());
    for b in bridges::CATALOG {
        // Supabase usa OAuth remoto sin PAT y el CLI local con PAT.
        let http = bridges::is_oauth_remote_bridge(b, state)
            || b.command.starts_with("http://")
            || b.command.starts_with("https://");
        let enabled = state.get(b.id).is_some_and(|s| s.enabled);
        items.push(entry(b.id, b.name, b.category, http, enabled));
    }
    for b in custom {
        let http = b.kind.eq_ignore_ascii_case("http");
        items.push(entry(&b.id, &b.name, "custom", http, b.enabled));
    }
    json!({ "count": items.len(), "bridges": items })
}

/// Lee un recurso MCP por URI (`resources/read`).
pub(super) fn handle_resources_read(id: Value, params: &Value) -> Value {
    let uri = params.get("uri").and_then(Value::as_str).unwrap_or("").trim();
    let payload = match uri {
        "cockpit://status" => {
            let snap = app_settings::load_snapshot();
            let lv_cfg = live_voice::load_config();
            let lv_key_source = live_voice::resolve_api_key(&lv_cfg).ok().map(|(_, s)| s);
            let b_state = bridges::load_state();
            let enabled_bridges: Vec<&str> = bridges::CATALOG
                .iter()
                .filter(|b| b_state.get(b.id).is_some_and(|s| s.enabled))
                .map(|b| b.id)
                .collect();
            Some(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "mcp_protocol_versions": PROTOCOL_VERSIONS,
                "sandbox_backend": hooks::sandbox_backend_name(),
                "settings": snap,
                "enabled_bridges": enabled_bridges,
                "live_voice": {
                    "model": lv_cfg.model,
                    "voice": lv_cfg.voice_name,
                    "mode": lv_cfg.mode,
                    "byok_ready": lv_key_source.is_some(),
                    "key_source": lv_key_source
                }
            }))
        }
        "cockpit://bridges/catalog" => Some(bridge_catalog(
            &bridges::load_state(),
            &bridges::load_custom_bridges(),
        )),
        "cockpit://workspace/chats" => Some(offload::inspect_local_chats(None, 2)),
        "cockpit://security/trust" => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let status = hooks::check_workspace_trust(&cwd);
            let trusted = hooks::list_trusted_workspaces();
            Some(json!({
                "sandbox_backend": hooks::sandbox_backend_name(),
                "sandbox_scope": "hooks",
                "sandbox_fs_net_isolation": hooks::sandbox_supports_fs_and_net_isolation(),
                "cwd": cwd.display().to_string(),
                "cwd_trust": format!("{status:?}"),
                "trusted_workspaces": trusted
            }))
        }
        _ => None,
    };

    let Some(data) = payload else {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32002, "message": format!("Resource not found: {uri}") }
        });
    };
    let text = serde_json::to_string(&data).unwrap_or_else(|_| "{}".into());
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": text
            }]
        }
    })
}

fn compact_structured_text_stub(map: &serde_json::Map<String, Value>) -> String {
    if map.is_empty() {
        return "[structuredContent: {}]".to_string();
    }
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    let total = keys.len();
    keys.truncate(6);
    let extra = if total > 6 {
        format!(",+{}", total - 6)
    } else {
        String::new()
    };
    format!("[structuredContent: {}{}]", keys.join(","), extra)
}

/// Adjunta `structuredContent` (MCP 2025-06-18+) cuando la salida de una tool es un objeto JSON válido
/// y reemplaza el texto duplicado en `content[0].text` por un stub compacto para no enviar el JSON 2 veces.
pub(super) fn attach_structured_content(result: &mut Value) {
    if result.get("isError").and_then(Value::as_bool) == Some(true)
        || result.get("structuredContent").is_some()
    {
        return;
    }
    let parsed = {
        let Some(text) = result
            .get("content")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
        else {
            return;
        };
        let trimmed = text.trim();
        if trimmed.len() > 1_024 || !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            return;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(val) if val.is_object() => val,
            _ => return,
        }
    };
    let stub = parsed
        .as_object()
        .map(compact_structured_text_stub)
        .unwrap_or_else(|| "[structuredContent]".to_string());
    result["structuredContent"] = parsed;
    if let Some(first) = result
        .get_mut("content")
        .and_then(Value::as_array_mut)
        .and_then(|arr| arr.first_mut())
        .and_then(Value::as_object_mut)
    {
        first.insert("text".to_string(), Value::String(stub));
    }
}

/// Completa `annotations` estándar MCP 2025 (`destructiveHint`, `openWorldHint`, `readOnlyHint`).
pub(super) fn enrich_tool_annotations(tools: &mut [Value]) {
    for tool in tools.iter_mut() {
        let name = tool
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let obj = match tool.as_object_mut() {
            Some(o) => o,
            None => continue,
        };
        let ann = obj
            .entry("annotations")
            .or_insert_with(|| json!({}));
        let Some(map) = ann.as_object_mut() else {
            continue;
        };
        let read_only = map
            .get("readOnlyHint")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let destructive = matches!(
            name.as_str(),
            "fs_patch"
                | "cockpit_self_rebuild"
                | "cockpit_remove_connection"
                | "cockpit_git_bisect"
                | "pc_act"
                | "pc_mouse"
                | "pc_keyboard"
                | "pc_run_command_queued"
                | "pc_launch_app"
        );
        let open_world = matches!(
            name.as_str(),
            "cockpit_web_read"
                | "cockpit_research"
                | "cockpit_offload"
                | "cockpit_skills_sync"
                | "cockpit_delegate_agent"
                | "cockpit_benchmark_models"
                | "cockpit_ask_oracle"
                | "cockpit_gemini_plan"
        );
        map.entry("destructiveHint")
            .or_insert(Value::Bool(!read_only && destructive));
        map.entry("openWorldHint")
            .or_insert(Value::Bool(open_world));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_catalog_reports_supabase_transport_without_exposing_pat() {
        for (value, expected) in [("  ", "streamable-http"), ("private-pat", "stdio")] {
            let mut state = bridges::State::new();
            state.insert(
                "supabase".into(),
                bridges::BridgeState { enabled: true, value: value.into() },
            );
            let catalog = bridge_catalog(&state, &[]);
            let row = catalog["bridges"]
                .as_array().unwrap().iter()
                .find(|b| b["id"] == "supabase").unwrap();
            assert_eq!(row["transport"], expected);
            assert_eq!(row["enabled"], true);
            assert!(!catalog.to_string().contains("private-pat"));
        }
    }

    #[test]
    fn bridge_catalog_only_includes_public_custom_fields() {
        let remote = bridges::CustomBridge {
            id: "remote".into(),
            name: "Remote".into(),
            description: "private-note".into(),
            kind: "HTTP".into(),
            command_or_url: "https://example.invalid/mcp?key=private-key".into(),
            args: vec!["private-arg".into()],
            env: [("TOKEN".into(), "private-env".into())].into(),
            enabled: true,
        };
        let local = bridges::CustomBridge {
            id: "local".into(),
            name: "Local".into(),
            kind: "stdio".into(),
            command_or_url: "private-command".into(),
            enabled: false,
            ..remote.clone()
        };
        let catalog = bridge_catalog(&bridges::State::new(), &[remote, local]);
        let rows = catalog["bridges"].as_array().unwrap();
        assert_eq!(catalog["count"], bridges::CATALOG.len() + 2);
        assert_eq!(
            &rows[bridges::CATALOG.len()..],
            &[
                json!({"id":"remote","name":"Remote","category":"custom","transport":"streamable-http","enabled":true}),
                json!({"id":"local","name":"Local","category":"custom","transport":"stdio","enabled":false}),
            ]
        );
    }

    #[test]
    fn attach_structured_content_replaces_verbatim_json_text_with_compact_stub() {
        let raw = r#"{"ok":true,"count":3,"items":["alpha","beta","gamma"],"status":"ready"}"#;
        let mut sample = json!({ "content": [{ "type": "text", "text": raw }] });
        attach_structured_content(&mut sample);
        assert_eq!(sample["structuredContent"]["count"], 3);
        assert_eq!(sample["structuredContent"]["status"], "ready");
        let text = sample["content"][0]["text"].as_str().unwrap();
        assert_ne!(text, raw, "must not duplicate verbatim JSON in content[0].text");
        assert!(text.starts_with("[structuredContent:"), "unexpected stub: {text}");
        assert!(text.len() < raw.len());

        // Oversized JSON (>1024 bytes) stays verbatim in content[0].text without structuredContent.
        let big = format!(r#"{{"ok":true,"blob":"{}"}}"#, "x".repeat(1_200));
        let mut big_sample = json!({ "content": [{ "type": "text", "text": big.clone() }] });
        attach_structured_content(&mut big_sample);
        assert!(big_sample.get("structuredContent").is_none());
        assert_eq!(big_sample["content"][0]["text"].as_str().unwrap(), big);

        // Error responses and non-JSON text remain untouched.
        let mut err_sample = json!({ "isError": true, "content": [{ "type": "text", "text": raw }] });
        attach_structured_content(&mut err_sample);
        assert!(err_sample.get("structuredContent").is_none());
        assert_eq!(err_sample["content"][0]["text"].as_str().unwrap(), raw);
    }
}
