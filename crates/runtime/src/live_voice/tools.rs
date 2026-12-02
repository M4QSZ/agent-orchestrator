//! Ejecución asíncrona (`NON_BLOCKING`) de herramientas invocadas desde Gemini Live Voice.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::protocol::LiveToolCall;
use super::{LiveVoiceContext, LiveVoiceEvent};

pub fn spawn_live_tool(
    call: LiveToolCall,
    ctx: Arc<Mutex<LiveVoiceContext>>,
    tool_tx: flume::Sender<(String, String, Value)>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    tokio::task::spawn_blocking(move || {
        let snapshot = ctx.lock().ok().map(|g| g.clone());
        let result = match call.name.as_str() {
            "dispatch_to_cockpit" => execute_dispatch_tool(&call.args, snapshot.as_ref(), &ev_tx),
            "get_cockpit_status" => execute_status_tool(snapshot.as_ref()),
            other => json!({ "ok": false, "error": format!("Unknown tool `{other}`") }),
        };
        let _ = tool_tx.send((call.id, call.name, result));
    });
}

pub(crate) fn normalize_voice_dispatch_model(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.eq_ignore_ascii_case("auto")
            && !s.eq_ignore_ascii_case("default")
            && !s.eq_ignore_ascii_case("current")
    })
}

fn execute_dispatch_tool(
    args: &Value,
    ctx: Option<&LiveVoiceContext>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("").trim();
    if prompt.is_empty() {
        return json!({ "ok": false, "error": "Missing `prompt`." });
    }
    let new_chat = args.get("new_chat").and_then(Value::as_bool).unwrap_or(false);
    let project_arg = args
        .get("project")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| ctx.map(|c| c.working_dir.to_string_lossy().to_string()));
    let model = normalize_voice_dispatch_model(args.get("model").and_then(Value::as_str));
    let thread_id = if new_chat {
        None
    } else {
        ctx.and_then(|c| c.thread_id.as_deref())
    };
    match crate::offload::dispatch_local(
        prompt,
        project_arg.as_deref(),
        thread_id,
        None,
        model,
        None,
        None,
        true,
    ) {
        Ok(val) => {
            let preview: String = prompt.chars().take(72).collect();
            let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
                tool: "dispatch_to_cockpit".into(),
                summary: preview,
            });
            json!({ "ok": true, "dispatched": val })
        }
        Err(err) => json!({ "ok": false, "error": err }),
    }
}

fn execute_status_tool(ctx: Option<&LiveVoiceContext>) -> Value {
    let active_dir = ctx
        .map(|c| c.working_dir.to_string_lossy().to_string())
        .unwrap_or_default();
    let active_thread = ctx.and_then(|c| c.thread_id.clone());
    let chats = crate::offload::inspect_local_chats(active_thread.as_deref(), 2);
    json!({
        "ok": true,
        "active_project": active_dir,
        "active_thread_id": active_thread,
        "local_chats": chats,
    })
}
