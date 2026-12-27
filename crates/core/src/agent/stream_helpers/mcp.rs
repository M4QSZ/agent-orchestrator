pub(super) fn short_tool_name(tool_name: &str) -> String {
    let lower = tool_name.trim().to_ascii_lowercase();
    let after_colon = lower.rsplit(':').next().unwrap_or(&lower);
    let after_dunder = after_colon.rsplit("__").next().unwrap_or(after_colon);
    after_dunder.rsplit('/').next().unwrap_or(after_dunder).to_string()
}

fn parse_maybe_json_value(v: &serde_json::Value) -> serde_json::Value {
    if let Some(s) = v.as_str() {
        let trimmed = s.trim();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(trimmed) {
                return parsed;
            }
        }
    }
    v.clone()
}

fn extract_op_args(obj: &serde_json::Map<String, serde_json::Value>) -> serde_json::Value {
    obj.get("args")
        .or_else(|| obj.get("arguments"))
        .or_else(|| obj.get("params"))
        .map(parse_maybe_json_value)
        .filter(|v| !v.is_null())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn push_unwrapped_op_list(
    raw: &serde_json::Value,
    depth: u8,
    out: &mut Vec<(String, serde_json::Value)>,
) -> bool {
    let parsed = parse_maybe_json_value(raw);
    match parsed {
        serde_json::Value::Array(items) if !items.is_empty() => {
            let mut found = false;
            for item in items {
                let item = parse_maybe_json_value(&item);
                if let Some(obj) = item.as_object()
                    && let Some(inner_tool) = obj
                        .get("tool")
                        .or_else(|| obj.get("name"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                {
                    let inner_args = extract_op_args(obj);
                    unwrap_mcp_tool_invocations_inner(inner_tool, &inner_args, depth + 1, out);
                    found = true;
                }
            }
            found
        }
        serde_json::Value::Object(obj) => {
            if let Some(inner_tool) = obj
                .get("tool")
                .or_else(|| obj.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let inner_args = extract_op_args(&obj);
                unwrap_mcp_tool_invocations_inner(inner_tool, &inner_args, depth + 1, out);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

fn unwrap_mcp_tool_invocations_inner(
    tool_name: &str,
    input: &serde_json::Value,
    depth: u8,
    out: &mut Vec<(String, serde_json::Value)>,
) {
    if depth >= 4 {
        out.push((tool_name.to_string(), input.clone()));
        return;
    }
    let short = short_tool_name(tool_name);
    if short == "call_mcp_tool" {
        if let Some(obj) = input.as_object()
            && let Some(inner_name) = obj
                .get("ToolName")
                .or_else(|| obj.get("tool_name"))
                .or_else(|| obj.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            let inner_args = obj
                .get("Arguments")
                .or_else(|| obj.get("arguments"))
                .or_else(|| obj.get("input"))
                .map(parse_maybe_json_value)
                .filter(|v| !v.is_null())
                .unwrap_or_else(|| serde_json::json!({}));
            unwrap_mcp_tool_invocations_inner(inner_name, &inner_args, depth + 1, out);
            return;
        }
    } else if short == "cockpit_execute" || short == "cockpit_batch" {
        if let Some(obj) = input.as_object() {
            let mut unwrapped = false;
            for list_key in ["ops", "ops_json", "steps", "steps_json"] {
                if let Some(raw_list) = obj.get(list_key).filter(|v| !v.is_null())
                    && push_unwrapped_op_list(raw_list, depth, out)
                {
                    unwrapped = true;
                    break;
                }
            }
            if !unwrapped
                && let Some(inner_tool) = obj
                    .get("tool")
                    .or_else(|| obj.get("name"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                let inner_args = extract_op_args(obj);
                unwrap_mcp_tool_invocations_inner(inner_tool, &inner_args, depth + 1, out);
                unwrapped = true;
            }
            if !unwrapped
                && let Some(nested) = obj
                    .get("args")
                    .or_else(|| obj.get("arguments"))
                    .map(parse_maybe_json_value)
                    .filter(|v| {
                        v.is_object()
                            && (v.get("tool").is_some()
                                || v.get("name").is_some()
                                || v.get("ops").is_some()
                                || v.get("ops_json").is_some()
                                || v.get("steps").is_some()
                                || v.get("steps_json").is_some())
                    })
            {
                unwrap_mcp_tool_invocations_inner(&short, &nested, depth + 1, out);
                unwrapped = true;
            }
            if unwrapped {
                return;
            }
        }
    }
    out.push((tool_name.to_string(), input.clone()));
}

/// Desenvuelve recursivamente wrappers MCP (`call_mcp_tool` -> `cockpit_execute` / `cockpit_batch`,
/// tanto en forma plana `{tool, args}` como en lotes `ops`/`ops_json`/`steps`/`steps_json`).
pub(in crate::agent) fn unwrap_mcp_tool_invocations(
    tool_name: &str,
    input: &serde_json::Value,
) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    unwrap_mcp_tool_invocations_inner(tool_name, input, 0, &mut out);
    out
}
