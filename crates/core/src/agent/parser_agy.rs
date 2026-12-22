//! Parser de eventos NDJSON emitidos por Antigravity (`agy --output-format stream-json`).

use chrono::{DateTime, Utc};

use super::activity::summarize_tool_input;
use super::stream_helpers::{
    StreamParseState, extract_file_touch_event, extract_task_plan_event,
    format_subagent_tool_summary, push_thought_delta, usage_event,
};
use super::types::{AgentEvent, AgentId, AgentKind, AgentStatus};

/// Procesa una línea JSON con clave `"event"` procedente de Antigravity.
pub(super) fn parse_antigravity_event(
    agent_id: AgentId,
    agy_event: &str,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
) -> Option<Vec<AgentEvent>> {
    let mut events = Vec::new();
    match agy_event {
        "init" => handle_init(agent_id, value, timestamp, &mut events),
        "step_update" => {
            if let Some(step) = value.get("step_update") {
                handle_step_update(agent_id, step, timestamp, parse_state, &mut events);
            }
        }
        "result" => {
            if let Some(res) = value.get("result") {
                handle_result(agent_id, res, timestamp, parse_state, &mut events);
            }
        }
        _ => {}
    }

    if events.is_empty() {
        None
    } else {
        Some(events)
    }
}

fn handle_init(
    agent_id: AgentId,
    value: &serde_json::Value,
    timestamp: DateTime<Utc>,
    events: &mut Vec<AgentEvent>,
) {
    if let Some(cid) = value.get("conversation_id").and_then(|v| v.as_str())
        && !cid.is_empty()
    {
        events.push(AgentEvent::SessionInitialized {
            agent_id,
            kind: AgentKind::Antigravity,
            session_id: cid.to_string(),
            timestamp,
        });
    }
    events.push(AgentEvent::StatusChanged {
        agent_id,
        status: AgentStatus::Thinking,
        reason: Some("Connected to Antigravity".into()),
        timestamp,
    });
}

const SYS_MSG_OPEN: &str = "<SYSTEM_MESSAGE>";
const SYS_MSG_CLOSE: &str = "</SYSTEM_MESSAGE>";

fn trailing_partial_tag_len(s: &str, tag: &str, ignore_after_backtick: bool) -> usize {
    let max_k = tag.len().saturating_sub(1).min(s.len());
    for k in (1..=max_k).rev() {
        let start = s.len() - k;
        if !s.is_char_boundary(start) {
            continue;
        }
        if ignore_after_backtick && start > 0 && s.as_bytes()[start - 1] == b'`' {
            continue;
        }
        if tag.starts_with(&s[start..]) {
            return k;
        }
    }
    0
}

fn filter_agy_stream_delta(delta: &str, parse_state: &mut StreamParseState) -> String {
    let mut buf = std::mem::take(&mut parse_state.agy_sysmsg_buf);
    buf.push_str(delta);
    let mut out = String::new();
    let mut pos = 0usize;

    while pos < buf.len() {
        if parse_state.in_agy_system_message {
            if let Some(rel_end) = buf[pos..].find(SYS_MSG_CLOSE) {
                pos += rel_end + SYS_MSG_CLOSE.len();
                while pos < buf.len() && matches!(buf.as_bytes()[pos], b'\r' | b'\n') {
                    pos += 1;
                }
                parse_state.in_agy_system_message = false;
            } else {
                let keep = trailing_partial_tag_len(&buf[pos..], SYS_MSG_CLOSE, false);
                if keep > 0 {
                    parse_state.agy_sysmsg_buf.push_str(&buf[buf.len() - keep..]);
                }
                break;
            }
        } else if let Some(rel_start) = buf[pos..].find(SYS_MSG_OPEN) {
            let tag_start = pos + rel_start;
            let preceded_by_backtick = tag_start > 0 && buf.as_bytes()[tag_start - 1] == b'`';
            if preceded_by_backtick {
                let next_pos = tag_start + SYS_MSG_OPEN.len();
                out.push_str(&buf[pos..next_pos]);
                pos = next_pos;
            } else {
                out.push_str(&buf[pos..tag_start]);
                pos = tag_start + SYS_MSG_OPEN.len();
                parse_state.in_agy_system_message = true;
            }
        } else {
            let keep = trailing_partial_tag_len(&buf[pos..], SYS_MSG_OPEN, true);
            let emit_end = buf.len() - keep;
            out.push_str(&buf[pos..emit_end]);
            if keep > 0 {
                parse_state.agy_sysmsg_buf.push_str(&buf[emit_end..]);
            }
            break;
        }
    }

    out
}

fn flush_agy_stream_buf(parse_state: &mut StreamParseState) -> String {
    let tail = std::mem::take(&mut parse_state.agy_sysmsg_buf);
    if parse_state.in_agy_system_message {
        String::new()
    } else {
        tail
    }
}

/// Elimina bloques `<SYSTEM_MESSAGE>...</SYSTEM_MESSAGE>` filtrados/alucinados en respuestas de Antigravity,
/// preservando menciones inline entre backticks como `` `<SYSTEM_MESSAGE>` ``.
pub fn strip_system_message_blocks(raw: &str) -> String {
    let mut state = StreamParseState::default();
    let mut out = filter_agy_stream_delta(raw, &mut state);
    out.push_str(&flush_agy_stream_buf(&mut state));
    out
}

fn handle_step_update(
    agent_id: AgentId,
    step: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    let step_type = step.get("step_type").and_then(|v| v.as_str()).unwrap_or("");
    let state = step.get("state").and_then(|v| v.as_str()).unwrap_or("");
    if !step_type.eq_ignore_ascii_case("system_message")
        && let Some(delta) = step.get("text_delta").and_then(|v| v.as_str())
        && !delta.is_empty()
    {
        let filtered = filter_agy_stream_delta(delta, parse_state);
        if !filtered.is_empty() && (parse_state.emitted_any_text || !filtered.trim().is_empty()) {
            if !filtered.trim().is_empty() {
                parse_state.emitted_any_text = true;
            }
            events.push(AgentEvent::MarkdownDelta {
                agent_id,
                markdown: filtered,
                timestamp,
            });
        }
    }
    if step_type == "agent_response" && state.eq_ignore_ascii_case("DONE") {
        let tail = flush_agy_stream_buf(parse_state);
        if !tail.is_empty() && (parse_state.emitted_any_text || !tail.trim().is_empty()) {
            if !tail.trim().is_empty() {
                parse_state.emitted_any_text = true;
            }
            events.push(AgentEvent::MarkdownDelta {
                agent_id,
                markdown: tail,
                timestamp,
            });
        }
        parse_state.in_agy_system_message = false;
        if parse_state.emitted_any_text {
            parse_state.agy_response_done = true;
        }
    }
    if let Some(thought) = step.get("thought").and_then(|v| v.as_str())
        && !thought.trim().is_empty()
    {
        push_thought_delta(agent_id, thought, parse_state, events, timestamp);
        events.push(AgentEvent::StatusChanged {
            agent_id,
            status: AgentStatus::Thinking,
            reason: Some(thought.trim().chars().take(60).collect()),
            timestamp,
        });
    }
    if state.eq_ignore_ascii_case("DONE")
        && let Some(u) = step.get("usage")
    {
        record_step_usage(agent_id, step, u, timestamp, parse_state, events);
    }
    if step_type == "tool_call" || step_type == "tool" {
        handle_step_tool(agent_id, step, state, timestamp, parse_state, events);
    }
}

fn record_step_usage(
    agent_id: AgentId,
    step: &serde_json::Value,
    u: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    let step_idx = step.get("step_index").and_then(|v| v.as_u64());
    let first_usage = step_idx
        .map(|idx| parse_state.seen_agy_usage_steps.insert(idx))
        .unwrap_or(true);
    if first_usage
        && let Some(ev) = usage_event(agent_id, u, None, timestamp)
    {
        if let AgentEvent::Usage {
            input_tokens,
            output_tokens,
            cache_tokens,
            thinking_tokens,
            ..
        } = &ev
        {
            parse_state.agy_step_input_tokens += *input_tokens;
            parse_state.agy_step_output_tokens += *output_tokens;
            parse_state.agy_step_cache_tokens += *cache_tokens;
            parse_state.agy_step_thinking_tokens += *thinking_tokens;
        }
        events.push(ev);
    }
}

fn handle_step_tool(
    agent_id: AgentId,
    step: &serde_json::Value,
    state: &str,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    let tool_name = step
        .get("tool_name")
        .or_else(|| step.pointer("/tool_info/name"))
        .and_then(|v| v.as_str())
        .unwrap_or("tool")
        .to_string();
    let t_input = step
        .get("input")
        .or_else(|| step.get("args"))
        .or_else(|| step.pointer("/tool_info/parameters"));
    let (display_tool, detail) = format_agy_tool_label(&tool_name, t_input);
    let tool_err = step
        .pointer("/tool_info/error/message")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if state.eq_ignore_ascii_case("ERROR")
        && let Some(err_msg) = tool_err
    {
        let (eff_server, eff_tool) = unwrap_agy_mcp_target(&tool_name, t_input);
        events.push(AgentEvent::ToolFailed {
            agent_id,
            server: eff_server,
            tool: eff_tool,
            arguments: t_input.map(|v| v.to_string()).unwrap_or_default(),
            message: err_msg.to_string(),
            timestamp,
        });
        return;
    }

    let step_idx = step.get("step_index").and_then(|v| v.as_u64());
    // Antigravity suele emitir PENDING antes de que lleguen los parámetros.
    let defer_empty_pending = state.eq_ignore_ascii_case("PENDING") && t_input.is_none();
    let first_time = if defer_empty_pending {
        false
    } else {
        step_idx
            .map(|idx| parse_state.seen_agy_tool_steps.insert(idx))
            .unwrap_or(true)
    };
    if first_time {
        events.push(AgentEvent::ToolActivity {
            agent_id,
            tool_name: display_tool,
            summary: detail,
            timestamp,
        });
        if let Some(ft) = extract_file_touch_event(agent_id, &tool_name, t_input, timestamp) {
            events.push(ft);
        }
    }
    if let Some(tp) = extract_task_plan_event(agent_id, &tool_name, t_input, timestamp) {
        events.push(tp);
    }
}

fn unwrap_agy_mcp_target(
    tool_name: &str,
    t_input: Option<&serde_json::Value>,
) -> (String, String) {
    if tool_name.eq_ignore_ascii_case("call_mcp_tool")
        && let Some(obj) = t_input.and_then(|v| v.as_object())
        && let Some(inner_tool) = obj
            .get("ToolName")
            .or_else(|| obj.get("tool_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        let server = obj
            .get("ServerName")
            .or_else(|| obj.get("server_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("mcp");
        return (server.to_string(), inner_tool.to_string());
    }
    ("agy".to_string(), tool_name.to_string())
}

fn format_agy_tool_label(
    tool_name: &str,
    t_input: Option<&serde_json::Value>,
) -> (String, String) {
    if let Some(sub) = format_subagent_tool_summary(tool_name, t_input) {
        return ("Subagente".to_string(), sub);
    }
    if tool_name.eq_ignore_ascii_case("call_mcp_tool")
        && let Some(obj) = t_input.and_then(|v| v.as_object())
        && let Some(inner_tool) = obj
            .get("ToolName")
            .or_else(|| obj.get("tool_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        let server = obj
            .get("ServerName")
            .or_else(|| obj.get("server_name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let nested = obj
            .get("Arguments")
            .or_else(|| obj.get("arguments"))
            .and_then(|v| summarize_tool_input(Some(v)));
        let full_name = match server {
            Some(s) => format!("{s}/{inner_tool}"),
            None => inner_tool.to_string(),
        };
        let detail = match nested {
            Some(arg_s) if !arg_s.is_empty() => format!("{full_name} · {arg_s}"),
            _ => full_name.clone(),
        };
        return (full_name, detail);
    }
    let detail = summarize_tool_input(t_input).unwrap_or_default();
    (tool_name.to_string(), detail)
}

fn handle_result(
    agent_id: AgentId,
    res: &serde_json::Value,
    timestamp: DateTime<Utc>,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
) {
    if let Some(cid) = res.get("conversation_id").and_then(|v| v.as_str())
        && !cid.is_empty()
    {
        events.push(AgentEvent::SessionInitialized {
            agent_id,
            kind: AgentKind::Antigravity,
            session_id: cid.to_string(),
            timestamp,
        });
    }
    let tail = flush_agy_stream_buf(parse_state);
    if !tail.is_empty() && (parse_state.emitted_any_text || !tail.trim().is_empty()) {
        if !tail.trim().is_empty() {
            parse_state.emitted_any_text = true;
        }
        events.push(AgentEvent::MarkdownDelta {
            agent_id,
            markdown: tail,
            timestamp,
        });
    }
    parse_state.in_agy_system_message = false;
    if !parse_state.emitted_any_text
        && let Some(resp) = res.get("response").and_then(|v| v.as_str())
    {
        let cleaned = strip_system_message_blocks(resp);
        if !cleaned.trim().is_empty() {
            parse_state.emitted_any_text = true;
            events.push(AgentEvent::MarkdownDelta {
                agent_id,
                markdown: cleaned,
                timestamp,
            });
        }
    }
    if let Some(u) = res.get("usage")
        && let Some(AgentEvent::Usage {
            input_tokens,
            output_tokens,
            cache_tokens,
            thinking_tokens,
            cost_usd,
            ..
        }) = usage_event(agent_id, u, None, timestamp)
    {
        if parse_state.seen_agy_usage_steps.is_empty() {
            events.push(AgentEvent::Usage {
                agent_id,
                input_tokens,
                output_tokens,
                cache_tokens,
                thinking_tokens,
                cost_usd,
                timestamp,
            });
        } else {
            let d_in = input_tokens.saturating_sub(parse_state.agy_step_input_tokens);
            let d_out = output_tokens.saturating_sub(parse_state.agy_step_output_tokens);
            let d_cache = cache_tokens.saturating_sub(parse_state.agy_step_cache_tokens);
            let d_think = thinking_tokens.saturating_sub(parse_state.agy_step_thinking_tokens);
            if d_in + d_out + d_cache + d_think > 0 || cost_usd.is_some() {
                events.push(AgentEvent::Usage {
                    agent_id,
                    input_tokens: d_in,
                    output_tokens: d_out,
                    cache_tokens: d_cache,
                    thinking_tokens: d_think,
                    cost_usd,
                    timestamp,
                });
            }
        }
    }

    let status_str = res.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let raw_err = res.get("error").and_then(|v| v.as_str()).unwrap_or("");
    let lower_err = raw_err.to_ascii_lowercase();
    let stale_after_done = parse_state.agy_response_done
        && (lower_err.contains("quota")
            || lower_err.contains("rate limit")
            || lower_err.contains("limit reached")
            || (parse_state.emitted_any_text
                && (lower_err.contains("wsarecv")
                    || lower_err.contains("attempt 1")
                    || lower_err.contains("connection was aborted")
                    || lower_err.contains("connection reset")
                    || lower_err.contains("unexpected eof")
                    || raw_err.is_empty())));
    let denied_summary = extract_denied_actions_summary(res, parse_state.emitted_any_text);

    if !raw_err.is_empty() && !stale_after_done {
        events.push(AgentEvent::Error {
            agent_id,
            message: raw_err.to_string(),
            timestamp,
        });
    } else if let Some(denied_msg) = denied_summary {
        events.push(AgentEvent::Error {
            agent_id,
            message: denied_msg,
            timestamp,
        });
    } else {
        events.push(AgentEvent::StatusChanged {
            agent_id,
            status: if status_str.eq_ignore_ascii_case("error") && !stale_after_done {
                AgentStatus::Error
            } else {
                AgentStatus::Completed
            },
            reason: Some("Antigravity turn completed".into()),
            timestamp,
        });
    }
}

fn extract_denied_actions_summary(
    res: &serde_json::Value,
    emitted_any_text: bool,
) -> Option<String> {
    if emitted_any_text {
        return None;
    }
    let arr = res.get("denied_actions")?.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let names: Vec<String> = arr
        .iter()
        .filter_map(|item| {
            item.get("display_name")
                .or_else(|| item.get("action"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
        .collect();
    if names.is_empty() {
        Some("Antigravity bloqueó una acción por falta de permisos en modo headless.".into())
    } else {
        Some(format!(
            "Antigravity bloqueó acción(es) sin permiso en modo headless: {}",
            names.join(", ")
        ))
    }
}
