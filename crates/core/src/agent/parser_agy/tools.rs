use super::*;

pub(super) fn handle_step_tool(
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
