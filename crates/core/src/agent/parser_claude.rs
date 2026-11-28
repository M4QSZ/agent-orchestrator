//! Parser de eventos NDJSON emitidos por Claude Code (`--output-format stream-json`).

use chrono::{DateTime, Utc};

use super::activity::summarize_tool_input;
use super::stream_helpers::{
    StreamParseState, extract_file_touch_event, extract_task_plan_event,
    format_subagent_tool_summary, push_thought_delta, tool_error_text, usage_event,
};
use super::types::{AgentEvent, AgentId, AgentKind, AgentStatus};

/// Procesa eventos de Claude Code (y los formatos compatibles emitidos por Antigravity).
/// Devuelve `true` si el evento fue manejado.
pub(super) fn parse_claude_event(
    agent_id: AgentId,
    kind: AgentKind,
    event_type: &str,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) -> bool {
    match (kind, event_type) {
        (AgentKind::ClaudeCode, "system") => {
            if let Some(sid) = value.get("session_id").and_then(|v| v.as_str())
                && !sid.is_empty()
            {
                events.push(AgentEvent::SessionInitialized {
                    agent_id,
                    kind: AgentKind::ClaudeCode,
                    session_id: sid.to_string(),
                    timestamp,
                });
            }
            let model = value
                .get("model")
                .and_then(|v| v.as_str())
                .unwrap_or("claude");
            events.push(AgentEvent::StatusChanged {
                agent_id,
                status: AgentStatus::Thinking,
                reason: Some(format!("Connected ({model})")),
                timestamp,
            });
            true
        }
        (AgentKind::ClaudeCode | AgentKind::Antigravity, "assistant") => {
            handle_assistant(agent_id, value, timestamp, parse_state, events);
            true
        }
        (AgentKind::ClaudeCode | AgentKind::Antigravity, "stream_event") => {
            handle_stream_event(agent_id, value, timestamp, parse_state, events);
            true
        }
        (AgentKind::ClaudeCode, "user") => {
            handle_user_tool_results(agent_id, value, timestamp, parse_state, events);
            true
        }
        (AgentKind::ClaudeCode | AgentKind::Antigravity, "result") => {
            handle_result(agent_id, kind, value, timestamp, parse_state, events);
            true
        }
        (AgentKind::ClaudeCode, "rate_limit_event") => {
            handle_rate_limit(agent_id, value, timestamp, events);
            true
        }
        _ => false,
    }
}

fn handle_assistant(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    if value.get("error").is_none()
        && let Some(content) = value
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
    {
        for item in content {
            match item.get("type").and_then(|t| t.as_str()) {
                Some("text") => {
                    if !parse_state.saw_stream_delta
                        && let Some(text) = item.get("text").and_then(|t| t.as_str())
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
                Some("thinking") => {
                    if !parse_state.saw_thinking_delta
                        && let Some(thought) = item.get("thinking").and_then(|t| t.as_str())
                        && !thought.trim().is_empty()
                    {
                        push_thought_delta(
                            agent_id,
                            &format!("{thought}\n"),
                            parse_state,
                            events,
                            timestamp,
                        );
                    }
                }
                Some("tool_use") => {
                    let tool_name = item
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or("tool")
                        .to_string();
                    let t_input = item.get("input");
                    if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                        let args = t_input.map(|v| v.to_string()).unwrap_or_default();
                        parse_state.pending_tools.insert(
                            id.to_string(),
                            (tool_name.clone(), args.chars().take(600).collect()),
                        );
                    }
                    let (display_tool, detail) =
                        if let Some(sub) = format_subagent_tool_summary(&tool_name, t_input) {
                            ("Subagente".to_string(), sub)
                        } else {
                            let d = summarize_tool_input(t_input)
                                .unwrap_or_else(|| format!("Using {tool_name}"));
                            (tool_name.clone(), d)
                        };
                    events.push(AgentEvent::StatusChanged {
                        agent_id,
                        status: AgentStatus::Thinking,
                        reason: Some(format!("{display_tool}: {detail}")),
                        timestamp,
                    });
                    if let Some(ft) =
                        extract_file_touch_event(agent_id, &tool_name, t_input, timestamp)
                    {
                        events.push(ft);
                    }
                    if let Some(tp) =
                        extract_task_plan_event(agent_id, &tool_name, t_input, timestamp)
                    {
                        events.push(tp);
                    }
                    events.push(AgentEvent::ToolActivity {
                        agent_id,
                        tool_name: display_tool,
                        summary: detail,
                        timestamp,
                    });
                }
                _ => {}
            }
        }
    }
    parse_state.saw_stream_delta = false;
    parse_state.saw_thinking_delta = false;
}

fn handle_stream_event(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    if let Some(delta) = value.get("event").and_then(|e| e.get("delta")) {
        if let Some(delta_text) = delta.get("text").and_then(|t| t.as_str())
            && !delta_text.is_empty()
        {
            parse_state.saw_stream_delta = true;
            parse_state.emitted_any_text = true;
            events.push(AgentEvent::MarkdownDelta {
                agent_id,
                markdown: delta_text.to_string(),
                timestamp,
            });
        }
        if let Some(delta_think) = delta.get("thinking").and_then(|t| t.as_str())
            && !delta_think.is_empty()
        {
            parse_state.saw_thinking_delta = true;
            events.push(AgentEvent::ThinkingDelta {
                agent_id,
                thought: delta_think.to_string(),
                timestamp,
            });
        }
    }
}

fn handle_user_tool_results(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    let Some(content) = value
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_array())
    else {
        return;
    };
    for item in content {
        if item.get("type").and_then(|t| t.as_str()) != Some("tool_result") {
            continue;
        }
        let id = item.get("tool_use_id").and_then(|v| v.as_str()).unwrap_or("");
        let known = parse_state.pending_tools.remove(id);
        if item.get("is_error").and_then(|v| v.as_bool()) != Some(true) {
            continue;
        }
        let (full, arguments) = known.unwrap_or_else(|| ("tool".into(), String::new()));
        let (server, tool) = match full.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
            Some((server, tool)) => (server.to_string(), tool.to_string()),
            None => ("claude".to_string(), full.clone()),
        };
        let message = tool_error_text(item.get("content"))
            .unwrap_or_else(|| "La herramienta devolvió un error sin texto".into());
        events.push(AgentEvent::ToolFailed {
            agent_id,
            server,
            tool,
            arguments,
            message,
            timestamp,
        });
    }
}

fn handle_result(
    agent_id: AgentId,
    kind: AgentKind,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    if let Some(sid) = value.get("session_id").and_then(|v| v.as_str())
        && !sid.is_empty()
    {
        events.push(AgentEvent::SessionInitialized {
            agent_id,
            kind,
            session_id: sid.to_string(),
            timestamp,
        });
    }
    let is_error = value.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
    let result_text = value
        .get("result")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if is_error {
        let err_msg = if result_text.is_empty() {
            "Error en el turno del agente".to_string()
        } else {
            result_text
        };
        events.push(AgentEvent::Error {
            agent_id,
            message: err_msg,
            timestamp,
        });
    } else if !parse_state.emitted_any_text && !result_text.is_empty() {
        parse_state.emitted_any_text = true;
        events.push(AgentEvent::MarkdownDelta {
            agent_id,
            markdown: format!("\n{result_text}\n"),
            timestamp,
        });
    }
    if let Some(u) = value.get("usage") {
        events.extend(usage_event(
            agent_id,
            u,
            value.get("total_cost_usd").and_then(|c| c.as_f64()),
            timestamp,
        ));
    }
    events.push(AgentEvent::StatusChanged {
        agent_id,
        status: if is_error {
            AgentStatus::Error
        } else {
            AgentStatus::Waiting
        },
        reason: Some("Turn finished".into()),
        timestamp,
    });
}

fn handle_rate_limit(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    events: &mut Vec<AgentEvent>,
) {
    let Some(info) = value.get("rate_limit_info") else {
        return;
    };
    let mut parts = Vec::new();
    if let Some(s) = info.get("status").and_then(|v| v.as_str()) {
        parts.push(s.to_string());
    }
    if let Some(t) = info.get("rateLimitType").and_then(|v| v.as_str()) {
        parts.push(t.replace('_', " "));
    }
    if let Some(u) = info.get("utilization").and_then(|v| v.as_f64()) {
        parts.push(format!("{:.0}% used", if u <= 1.0 { u * 100.0 } else { u }));
    }
    if let Some(r) = info.get("resetsAt").and_then(|v| v.as_i64())
        && let Some(dt) = DateTime::<Utc>::from_timestamp(r, 0)
    {
        parts.push(format!("resets {}", dt.format("%d/%m %H:%M UTC")));
    }
    if !parts.is_empty() {
        events.push(AgentEvent::Quota {
            agent_id,
            summary: parts.join(" · "),
            timestamp,
        });
    }
}
