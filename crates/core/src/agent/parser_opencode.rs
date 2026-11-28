//! Parser NDJSON de OpenCode y despachador unificado de streams JSON para todos los CLIs.

use chrono::{DateTime, Utc};

use super::activity::summarize_tool_input;
use super::parser_agy::parse_antigravity_event;
use super::parser_claude::parse_claude_event;
use super::parser_codex::parse_codex_event;
use super::stream_helpers::{
    StreamParseState, extract_file_touch_event, extract_task_plan_event,
};
use super::types::{AgentEvent, AgentId, AgentKind, AgentStatus};

/// Intenta normalizar una línea `--output-format stream-json` (Claude / Antigravity),
/// `--json` (Codex) o `--format json` (OpenCode) a eventos estructurados.
/// Devuelve `None` si la línea es texto plano o ANSI.
pub fn parse_stream_json_line(
    agent_id: AgentId,
    kind: AgentKind,
    line: &str,
    timestamp: DateTime<Utc>,
) -> Option<Vec<AgentEvent>> {
    let mut state = StreamParseState::default();
    parse_stream_json_line_with_state(agent_id, kind, line, timestamp, &mut state)
}

/// Parser NDJSON con estado que captura IDs de sesión nativos y evita texto duplicado
/// cuando un CLI emite deltas parciales seguidos de un resumen completo al final del turno.
pub fn parse_stream_json_line_with_state(
    agent_id: AgentId,
    kind: AgentKind,
    line: &str,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
) -> Option<Vec<AgentEvent>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }

    let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;

    // Antigravity (`agy --output-format stream-json`) emite payloads con clave `"event"`.
    if let Some(agy_event) = value.get("event").and_then(|v| v.as_str()) {
        return parse_antigravity_event(agent_id, agy_event, &value, timestamp, parse_state);
    }

    let event_type = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let mut events = Vec::new();

    let handled = if parse_claude_event(
        agent_id,
        kind,
        event_type,
        &value,
        timestamp,
        parse_state,
        &mut events,
    ) {
        true
    } else if kind == AgentKind::CodexCli {
        parse_codex_event(agent_id, event_type, &value, timestamp, parse_state, &mut events)
    } else if kind == AgentKind::OpenCode {
        parse_opencode_event(agent_id, event_type, &value, timestamp, parse_state, &mut events)
    } else {
        false
    };

    if !handled
        && let Some(text) = value.get("text").and_then(|t| t.as_str())
    {
        events.push(AgentEvent::MarkdownDelta {
            agent_id,
            markdown: format!("{text}\n"),
            timestamp,
        });
    }

    if events.is_empty() {
        None
    } else {
        Some(events)
    }
}

fn parse_opencode_event(
    agent_id: AgentId,
    event_type: &str,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) -> bool {
    if !matches!(
        event_type,
        "step_start" | "text" | "reasoning" | "tool_use" | "step_finish" | "error"
    ) {
        return false;
    }

    if !parse_state.saw_session_init
        && let Some(sid) = value.get("sessionID").and_then(|v| v.as_str())
        && !sid.is_empty()
    {
        parse_state.saw_session_init = true;
        events.push(AgentEvent::SessionInitialized {
            agent_id,
            kind: AgentKind::OpenCode,
            session_id: sid.to_string(),
            timestamp,
        });
    }

    match event_type {
        "step_start" => {
            events.push(AgentEvent::StatusChanged {
                agent_id,
                status: AgentStatus::Thinking,
                reason: Some("OpenCode ejecutando paso…".into()),
                timestamp,
            });
        }
        "text" => {
            let synthetic = value
                .get("part")
                .and_then(|p| p.get("metadata"))
                .and_then(|m| m.get("synthetic"))
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            if !synthetic
                && let Some(text) = value
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .and_then(|t| t.as_str())
                && !text.is_empty()
            {
                parse_state.emitted_any_text = true;
                events.push(AgentEvent::MarkdownDelta {
                    agent_id,
                    markdown: format!("{text}\n"),
                    timestamp,
                });
            }
        }
        "reasoning" => {
            if let Some(text) = value
                .get("part")
                .and_then(|p| p.get("text"))
                .and_then(|t| t.as_str())
                && !text.trim().is_empty()
            {
                events.push(AgentEvent::ThinkingDelta {
                    agent_id,
                    thought: format!("{text}\n"),
                    timestamp,
                });
                let preview: String = text.trim().chars().take(72).collect();
                events.push(AgentEvent::StatusChanged {
                    agent_id,
                    status: AgentStatus::Thinking,
                    reason: Some(preview),
                    timestamp,
                });
            }
        }
        "tool_use" => {
            let part = value.get("part").unwrap_or(value);
            let tool_name = part
                .get("tool")
                .or_else(|| part.get("name"))
                .and_then(|t| t.as_str())
                .unwrap_or("tool")
                .to_string();
            let t_input = part
                .get("state")
                .and_then(|s| s.get("input"))
                .or_else(|| part.get("input"));
            let detail =
                summarize_tool_input(t_input).unwrap_or_else(|| format!("Using {tool_name}"));
            if let Some(ft) = extract_file_touch_event(agent_id, &tool_name, t_input, timestamp) {
                events.push(ft);
            }
            if let Some(tp) = extract_task_plan_event(agent_id, &tool_name, t_input, timestamp) {
                events.push(tp);
            }
            events.push(AgentEvent::ToolActivity {
                agent_id,
                tool_name,
                summary: detail,
                timestamp,
            });
        }
        "step_finish" => handle_step_finish(agent_id, value, timestamp, events),
        "error" => {
            let err_obj = value.get("error");
            let msg = err_obj
                .and_then(|e| e.get("data"))
                .and_then(|d| d.get("message"))
                .or_else(|| err_obj.and_then(|e| e.get("message")))
                .or_else(|| err_obj.and_then(|e| e.get("name")))
                .and_then(|m| m.as_str())
                .unwrap_or("OpenCode error")
                .to_string();
            events.push(AgentEvent::Error {
                agent_id,
                message: msg,
                timestamp,
            });
        }
        _ => {}
    }
    true
}

fn handle_step_finish(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    events: &mut Vec<AgentEvent>,
) {
    let part = value.get("part").unwrap_or(value);
    let cost = part.get("cost").and_then(|c| c.as_f64());
    if let Some(tokens) = part.get("tokens") {
        let input_tokens = tokens.get("input").and_then(|v| v.as_u64()).unwrap_or(0);
        let output_tokens = tokens.get("output").and_then(|v| v.as_u64()).unwrap_or(0);
        let thinking_tokens = tokens.get("reasoning").and_then(|v| v.as_u64()).unwrap_or(0);
        let cache_tokens = tokens
            .get("cache")
            .map(|c| {
                c.get("read").and_then(|v| v.as_u64()).unwrap_or(0)
                    + c.get("write").and_then(|v| v.as_u64()).unwrap_or(0)
            })
            .unwrap_or(0);
        if input_tokens + output_tokens + cache_tokens + thinking_tokens > 0 || cost.is_some() {
            events.push(AgentEvent::Usage {
                agent_id,
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd: cost,
                timestamp,
            });
        }
    }
    let reason = part.get("reason").and_then(|r| r.as_str()).unwrap_or("");
    if reason == "stop" {
        events.push(AgentEvent::StatusChanged {
            agent_id,
            status: AgentStatus::Waiting,
            reason: Some("Turn finished".into()),
            timestamp,
        });
    }
}
