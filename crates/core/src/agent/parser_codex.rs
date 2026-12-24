//! Parser de eventos JSONL emitidos por Codex CLI (`codex exec --json`).

use chrono::{DateTime, Utc};

use super::activity::summarize_tool_input;
use super::stream_helpers::{
    StreamParseState, clip_lines_preview, extract_file_touch_events, extract_task_plan_event,
    format_subagent_tool_summary, tool_error_text, usage_event,
};
use super::task_plan::{TaskNode, TaskPlan};
use super::types::{AgentEvent, AgentId, AgentKind, AgentStatus};

/// Procesa eventos de Codex CLI. Devuelve `true` si el evento fue manejado.
pub(super) fn parse_codex_event(
    agent_id: AgentId,
    event_type: &str,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) -> bool {
    match event_type {
        "turn.started" => {
            events.push(AgentEvent::StatusChanged {
                agent_id,
                status: AgentStatus::Thinking,
                reason: Some("Codex procesando…".into()),
                timestamp,
            });
            true
        }
        "thread.started" => {
            if let Some(tid) = value.get("thread_id").and_then(|v| v.as_str())
                && !tid.is_empty()
            {
                events.push(AgentEvent::SessionInitialized {
                    agent_id,
                    kind: AgentKind::CodexCli,
                    session_id: tid.to_string(),
                    timestamp,
                });
            }
            events.push(AgentEvent::StatusChanged {
                agent_id,
                status: AgentStatus::Thinking,
                reason: Some("Codex session started".into()),
                timestamp,
            });
            true
        }
        "item.completed" | "message" => {
            handle_item_completed(agent_id, event_type, value, timestamp, parse_state, events);
            true
        }
        "item.started" => {
            if let Some(item) = value.get("item")
                && item.get("type").and_then(|t| t.as_str()) == Some("command_execution")
                && let Some(cmd) = item.get("command").and_then(|c| c.as_str())
            {
                events.push(AgentEvent::StatusChanged {
                    agent_id,
                    status: AgentStatus::Thinking,
                    reason: Some(format!(
                        "Running {}",
                        cmd.chars().take(48).collect::<String>()
                    )),
                    timestamp,
                });
            }
            true
        }
        "turn.completed" => {
            if let Some(u) = value.get("usage") {
                events.extend(usage_event(agent_id, u, None, timestamp));
            }
            events.push(AgentEvent::StatusChanged {
                agent_id,
                status: AgentStatus::Waiting,
                reason: Some("Turn completed".into()),
                timestamp,
            });
            true
        }
        "turn.failed" | "error" => {
            let msg = value
                .get("message")
                .or_else(|| value.get("error").and_then(|e| e.get("message")))
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown agent error")
                .to_string();
            // Codex also emits "error" for scheduled reconnects and recoverable/transient warnings
            // while the turn continues. A terminal AgentEvent::Error here would detach the live run.
            if event_type == "error" && is_recoverable_codex_error(value, &msg) {
                events.push(AgentEvent::StatusChanged {
                    agent_id,
                    status: AgentStatus::Thinking,
                    reason: Some(msg),
                    timestamp,
                });
            } else {
                events.push(AgentEvent::Error {
                    agent_id,
                    message: msg,
                    timestamp,
                });
            }
            true
        }
        _ => false,
    }
}

fn is_recoverable_codex_error(value: &serde_json::Value, message: &str) -> bool {
    if is_reconnect_notice(message) {
        return true;
    }
    let bool_flag = |key: &str| {
        value
            .get(key)
            .or_else(|| value.get("error").and_then(|e| e.get(key)))
            .and_then(|v| v.as_bool())
    };
    if bool_flag("will_retry") == Some(true)
        || bool_flag("recoverable") == Some(true)
        || bool_flag("fatal") == Some(false)
    {
        return true;
    }
    let low = message.trim().to_ascii_lowercase();
    if low.starts_with("warning:") || low.starts_with("[warn") {
        return true;
    }
    if low.contains("retrying")
        && !low.contains("failed")
        && !low.contains("exhausted")
        && !low.contains("gave up")
    {
        return true;
    }
    if low.contains("falling back")
        || (low.contains("mcp")
            && (low.contains("unavailable")
                || low.contains("continuing")
                || low.contains("skipped")))
        || (low.contains("rate limit")
            && (low.contains("backing off") || low.contains("waiting")))
    {
        return true;
    }
    false
}

fn is_reconnect_notice(message: &str) -> bool {
    let Some((attempt, limit)) = message
        .trim_start()
        .strip_prefix("Reconnecting...")
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    matches!((attempt.parse::<u32>(), limit.parse::<u32>()), (Ok(n), Ok(max)) if n > 0 && n <= max)
}

fn handle_item_completed(
    agent_id: AgentId,
    event_type: &str,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    let item = value.get("item").unwrap_or(value);
    let item_type = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if item_type == "agent_message" || event_type == "message" {
        // Only assistant output belongs in chat. The original event remains in the CLI console.
        if item.get("role").and_then(|v| v.as_str()).is_some_and(|r| r != "assistant") {
            return;
        }
        let text = item.get("text").and_then(|t| t.as_str()).map(str::to_owned).or_else(|| {
            let parts = item.get("content")?.as_array()?;
            Some(parts.iter()
                .filter(|p| matches!(p["type"].as_str(), Some("output_text" | "text")))
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>().join("\n"))
        });
        if let Some(text) = text.filter(|s| !s.trim().is_empty()) {
            if text.trim().starts_with("::browser-complete{") && text.trim().lines().count() == 1 {
                return;
            }
            let separator = if parse_state.emitted_any_text { "\n" } else { "" };
            parse_state.emitted_any_text = true;
            events.push(AgentEvent::MarkdownDelta {
                agent_id,
                markdown: format!("{separator}{text}\n"),
                timestamp,
            });
        }
    } else if item_type == "reasoning" {
        let text = item
            .get("text")
            .and_then(|t| t.as_str())
            .map(str::to_string)
            .or_else(|| {
                item.get("summary")
                    .and_then(|s| s.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
            })
            .unwrap_or_default();
        if !text.trim().is_empty() {
            events.push(AgentEvent::ThinkingDelta {
                agent_id,
                thought: format!("{text}\n"),
                timestamp,
            });
        }
    } else if item_type == "command_execution" {
        let cmd = item.get("command").and_then(|c| c.as_str()).unwrap_or("shell");
        events.push(AgentEvent::ToolActivity {
            agent_id,
            tool_name: "Shell".into(),
            summary: cmd.chars().take(80).collect(),
            timestamp,
        });
    } else if item_type == "mcp_tool_call" {
        handle_mcp_tool_call(agent_id, item, timestamp, events);
    } else if item_type == "file_change" {
        handle_file_change(agent_id, item, timestamp, events);
    } else if item_type == "todo_list"
        && let Some(arr) = item.get("items").and_then(|v| v.as_array())
    {
        let tasks: Vec<TaskNode> = arr
            .iter()
            .enumerate()
            .filter_map(|(ix, it)| TaskPlan::parse_node_value(it, format!("{}", ix + 1)))
            .collect();
        if !tasks.is_empty() {
            let mut plan = TaskPlan { title: None, tasks };
            plan.normalize_and_enforce_order();
            events.push(AgentEvent::TaskPlanUpdated {
                agent_id,
                plan,
                replace: true,
                timestamp,
            });
        }
    }
}

fn handle_mcp_tool_call(
    agent_id: AgentId,
    item: &serde_json::Value,
    timestamp: DateTime<Utc>,
    events: &mut Vec<AgentEvent>,
) {
    let server = item.get("server").and_then(|v| v.as_str()).unwrap_or("mcp");
    let tool = item.get("tool").and_then(|v| v.as_str()).unwrap_or("call");
    let t_input = item.get("arguments");
    let (display_tool, detail) = if let Some(sub) = format_subagent_tool_summary(tool, t_input) {
        ("Subagente".to_string(), sub)
    } else {
        let d = summarize_tool_input(t_input)
            .map(|d| format!("{tool}: {d}"))
            .unwrap_or_else(|| tool.to_string());
        (server.to_string(), d)
    };
    events.extend(extract_file_touch_events(agent_id, tool, t_input, timestamp));
    if let Some(tp) = extract_task_plan_event(agent_id, tool, t_input, timestamp) {
        events.push(tp);
    }
    events.push(AgentEvent::ToolActivity {
        agent_id,
        tool_name: display_tool,
        summary: detail,
        timestamp,
    });
    let failed_status = item
        .get("status")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("failed") || s.eq_ignore_ascii_case("error"));
    let result_is_error = item
        .get("result")
        .and_then(|r| r.get("is_error").or_else(|| r.get("isError")))
        .and_then(|v| v.as_bool())
        == Some(true);
    let error = tool_error_text(item.get("error")).or_else(|| {
        (failed_status || result_is_error)
            .then(|| tool_error_text(item.get("result")))
            .flatten()
    });
    if let Some(message) =
        error.or_else(|| (failed_status || result_is_error).then(|| "La llamada MCP falló sin mensaje".to_string()))
    {
        events.push(AgentEvent::ToolFailed {
            agent_id,
            server: server.to_string(),
            tool: tool.to_string(),
            arguments: t_input
                .map(|v| v.to_string())
                .unwrap_or_default()
                .chars()
                .take(600)
                .collect(),
            message,
            timestamp,
        });
    }
}

fn handle_file_change(
    agent_id: AgentId,
    item: &serde_json::Value,
    timestamp: DateTime<Utc>,
    events: &mut Vec<AgentEvent>,
) {
    let mut touched = Vec::new();
    if let Some(changes) = item.get("changes").and_then(|c| c.as_array()) {
        for ch in changes {
            let Some(path) = ch.get("path").and_then(|p| p.as_str()) else {
                continue;
            };
            touched.push(path.to_string());
            let snippet = ch
                .get("diff")
                .or_else(|| ch.get("patch"))
                .and_then(|s| s.as_str())
                .map(|s| clip_lines_preview(s, "", 24));
            events.push(AgentEvent::FileTouched {
                agent_id,
                path: path.to_string(),
                modified: true,
                snippet,
                timestamp,
            });
        }
    }
    let summary = if touched.is_empty() {
        "Updated project files".into()
    } else {
        touched.join(", ")
    };
    events.push(AgentEvent::ToolActivity {
        agent_id,
        tool_name: "Files".into(),
        summary,
        timestamp,
    });
}
