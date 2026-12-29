//! Herramientas de chat en vivo para Voz en Vivo: lectura instantánea del hilo activo
//! (`read_active_chat`), envío al chat (`dispatch_to_cockpit`) y estado del workspace (`get_cockpit_status`).

use serde_json::{Value, json};

use super::super::{LiveVoiceContext, LiveVoiceEvent};

pub(crate) fn normalize_voice_dispatch_model(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.eq_ignore_ascii_case("auto")
            && !s.eq_ignore_ascii_case("default")
            && !s.eq_ignore_ascii_case("current")
    })
}

/// Lee los turnos recientes del chat activo directamente desde el contexto en memoria
/// (con respaldo en disco si el contexto aún no tiene turnos) junto con el borrador del composer.
pub(super) fn execute_read_chat_tool(
    args: &Value,
    ctx: Option<&LiveVoiceContext>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    let max_turns = args
        .get("max_turns")
        .and_then(Value::as_u64)
        .unwrap_or(6)
        .clamp(1, 10) as usize;
    let active_thread = ctx.and_then(|c| c.thread_id.clone());
    let title = ctx.and_then(|c| c.thread_title.clone()).unwrap_or_default();
    let draft = ctx.map(|c| c.composer_draft.clone()).unwrap_or_default();
    let running = ctx.is_some_and(|c| c.active_thread_running);

    let live_turns: Vec<Value> = ctx
        .map(|c| {
            let start = c.recent_turns.len().saturating_sub(max_turns);
            c.recent_turns[start..]
                .iter()
                .map(|t| {
                    json!({
                        "role": t.role,
                        "model": t.model,
                        "text": t.text,
                        "error": t.error,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let turns = if !live_turns.is_empty() {
        json!(live_turns)
    } else {
        let disk = crate::offload::inspect_local_chats(active_thread.as_deref(), max_turns);
        disk.as_array()
            .and_then(|arr| arr.first())
            .and_then(|chat| chat.get("recent_turns"))
            .cloned()
            .unwrap_or_else(|| json!([]))
    };

    let turn_count = turns.as_array().map(|a| a.len()).unwrap_or(0);
    let _ = ev_tx.send(LiveVoiceEvent::ToolDispatched {
        tool: "read_active_chat".into(),
        summary: if title.is_empty() {
            format!("Read {turn_count} messages")
        } else {
            format!("{title} ({turn_count} msgs)")
        },
    });

    json!({
        "ok": true,
        "active_thread_id": active_thread,
        "active_thread_title": title,
        "running": running,
        "composer_draft": draft,
        "recent_turns": turns,
    })
}

pub(super) fn execute_dispatch_tool(
    args: &Value,
    ctx: Option<&LiveVoiceContext>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> Value {
    let use_draft = args.get("use_draft").and_then(Value::as_bool).unwrap_or(false);
    let explicit_prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let draft_text = ctx
        .map(|c| c.composer_draft.trim())
        .unwrap_or("");
    let prompt = if !explicit_prompt.is_empty() {
        explicit_prompt
    } else if use_draft && !draft_text.is_empty() {
        draft_text
    } else {
        return json!({
            "ok": false,
            "error": "Missing `prompt` (or set `use_draft: true` when there is text in the composer)."
        });
    };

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

pub(super) fn execute_status_tool(ctx: Option<&LiveVoiceContext>) -> Value {
    let active_dir = ctx
        .map(|c| c.working_dir.to_string_lossy().to_string())
        .unwrap_or_default();
    let active_thread = ctx.and_then(|c| c.thread_id.clone());
    let active_title = ctx.and_then(|c| c.thread_title.clone());
    let composer_draft = ctx.map(|c| c.composer_draft.clone()).unwrap_or_default();
    let active_turns: Vec<Value> = ctx
        .map(|c| {
            let start = c.recent_turns.len().saturating_sub(4);
            c.recent_turns[start..]
                .iter()
                .map(|t| {
                    json!({
                        "role": t.role,
                        "model": t.model,
                        "text": t.text,
                        "error": t.error,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let chats = crate::offload::inspect_local_chats(active_thread.as_deref(), 2);
    json!({
        "ok": true,
        "active_project": active_dir,
        "active_thread_id": active_thread,
        "active_thread_title": active_title,
        "active_thread_running": ctx.is_some_and(|c| c.active_thread_running),
        "pc_control_enabled": ctx.is_some_and(|c| c.pc_control_enabled),
        "composer_draft": composer_draft,
        "active_recent_turns": active_turns,
        "local_chats": chats,
    })
}
