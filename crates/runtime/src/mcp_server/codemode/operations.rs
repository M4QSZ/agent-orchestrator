use super::*;

fn json_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

pub(super) struct NormalizedExecuteOp {
    pub(in crate::mcp_server) tool: String,
    pub(in crate::mcp_server) step_id: String,
    pub(in crate::mcp_server) raw_args: Value,
    pub(in crate::mcp_server) max_chars: usize,
}

const EXECUTE_ENVELOPE_KEYS: &[&str] = &[
    "tool",
    "name",
    "args",
    "arguments",
    "params",
    "id",
    "max_chars",
    "ops",
    "ops_json",
    "steps",
    "steps_json",
    "format",
    "continue_on_error",
    "summary_only",
    "limit",
    "offset",
    "grep",
    "exclude",
    "head",
    "tail",
    "count_only",
];

fn collect_non_envelope_args(obj: &serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
    let mut inner = serde_json::Map::new();
    for (k, v) in obj {
        if !EXECUTE_ENVELOPE_KEYS.contains(&k.as_str()) {
            inner.insert(k.clone(), v.clone());
        }
    }
    inner
}

fn extract_flat_single_op(args: &Value) -> Option<Vec<Value>> {
    let has_top_tool = args
        .get("tool")
        .or_else(|| args.get("name"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    if !has_top_tool {
        return None;
    }
    let mut single = serde_json::Map::new();
    if let Some(t) = args.get("tool").or_else(|| args.get("name")) {
        single.insert("tool".into(), t.clone());
    }
    if let Some(a) = args
        .get("args")
        .or_else(|| args.get("arguments"))
        .or_else(|| args.get("params"))
    {
        single.insert("args".into(), a.clone());
    } else if let Some(obj) = args.as_object() {
        let extra = collect_non_envelope_args(obj);
        if !extra.is_empty() {
            single.insert("args".into(), Value::Object(extra));
        }
    }
    if let Some(id) = args.get("id") {
        single.insert("id".into(), id.clone());
    }
    if let Some(mc) = args.get("max_chars") {
        single.insert("max_chars".into(), mc.clone());
    }
    Some(vec![Value::Object(single)])
}

/// Auto-infers strictly read-only Cockpit ops when an LLM passes flat inner-op
/// arguments directly to `cockpit_execute` without the `{tool, args}` wrapper
/// (e.g. `{"path":"src","pattern":"foo"}` -> `fs_search`). Never guesses mutating ops.
fn infer_readonly_op_without_tool(args: &Value) -> Option<Vec<Value>> {
    let obj = args.as_object()?;
    let inner = collect_non_envelope_args(obj);
    if inner.is_empty() {
        return None;
    }
    let has_str = |k: &str| {
        inner
            .get(k)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    let has_key = |k: &str| inner.contains_key(k);

    // Never auto-infer if payload looks mutating or targets another action-based tool.
    if has_key("target")
        || has_key("replacement")
        || has_key("edits")
        || has_key("content")
        || has_key("command")
        || has_key("task")
        || has_key("action")
        || has_key("app")
        || has_key("op")
    {
        return None;
    }

    let inferred_tool = if inner
        .get("queries")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        "fs_fast_context"
    } else if (has_str("pattern") || has_str("regex") || has_str("q"))
        && !has_key("start_line")
        && !has_key("end_line")
        && !has_key("symbol")
    {
        "fs_search"
    } else if has_str("query") && (has_str("path") || has_key("max_results")) {
        "fs_search"
    } else if has_str("path")
        && (has_key("start_line")
            || has_key("end_line")
            || has_str("symbol")
            || has_key("compact")
            || has_key("hashline")
            || (has_str("focus_query") && !has_key("include_docstrings") && !has_key("max_lines")))
        && !has_key("max_depth")
    {
        "fs_read_range"
    } else if has_str("path")
        && (has_key("include_docstrings") || has_key("max_lines"))
        && !has_key("start_line")
        && !has_key("end_line")
    {
        "fs_skeleton"
    } else if has_key("max_depth") && !has_key("start_line") && !has_key("end_line") {
        "fs_tree"
    } else if has_str("category") || (has_str("query") && has_key("detail") && !has_key("path")) {
        "cockpit_search"
    } else {
        return None;
    };

    let mut single = serde_json::Map::new();
    single.insert("tool".into(), Value::String(inferred_tool.into()));
    single.insert("args".into(), Value::Object(inner));
    if let Some(id) = args.get("id") {
        single.insert("id".into(), id.clone());
    }
    if let Some(mc) = args.get("max_chars") {
        single.insert("max_chars".into(), mc.clone());
    }
    Some(vec![Value::Object(single)])
}

pub(in crate::mcp_server) fn extract_execute_ops(args: &Value) -> Result<Vec<Value>, String> {
    let raw_ops = args
        .get("ops")
        .filter(|v| !v.is_null())
        .or_else(|| args.get("ops_json").filter(|v| !v.is_null()))
        .or_else(|| args.get("steps").filter(|v| !v.is_null()))
        .or_else(|| args.get("steps_json").filter(|v| !v.is_null()));
    match raw_ops {
        Some(Value::Array(arr)) if arr.is_empty() => {
            if let Some(single) = extract_flat_single_op(args) {
                Ok(single)
            } else {
                Ok(Vec::new())
            }
        }
        Some(Value::Array(arr)) => Ok(arr.clone()),
        Some(Value::Object(map)) => Ok(vec![Value::Object(map.clone())]),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                if let Some(single) = extract_flat_single_op(args) {
                    return Ok(single);
                }
                return Err("`ops` cannot be empty".into());
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(Value::Array(arr)) if arr.is_empty() => {
                    if let Some(single) = extract_flat_single_op(args) {
                        Ok(single)
                    } else {
                        Ok(arr)
                    }
                }
                Ok(Value::Array(arr)) => Ok(arr),
                Ok(Value::Object(map)) => Ok(vec![Value::Object(map)]),
                Ok(other) => Err(format!(
                    "`ops` JSON string must decode to an array of {{\"tool\":\"...\",\"args\":{{...}}}} objects, got {}.",
                    json_type_name(&other)
                )),
                Err(e) => Err(format!(
                    "`ops` string is not valid JSON ({e}). Pass flat {{\"tool\":\"...\",\"args\":{{...}}}} or ops_json:\"[...\"]."
                )),
            }
        }
        Some(other) => Err(format!(
            "`ops` must be an array of {{\"tool\":\"...\",\"args\":{{...}}}} objects, got {}.",
            json_type_name(other)
        )),
        None => {
            if let Some(single) = extract_flat_single_op(args) {
                Ok(single)
            } else if let Some(nested) = args
                .get("args")
                .or_else(|| args.get("arguments"))
                .and_then(|v| match v {
                    Value::Object(_) => Some(v.clone()),
                    Value::String(s) if s.trim().starts_with('{') => {
                        serde_json::from_str::<Value>(s.trim()).ok().filter(Value::is_object)
                    }
                    _ => None,
                })
                .filter(|v| v.get("tool").is_some() || v.get("name").is_some() || v.get("ops").is_some())
            {
                extract_execute_ops(&nested)
            } else if let Some(inferred) = infer_readonly_op_without_tool(args) {
                Ok(inferred)
            } else if args.get("ops").is_some_and(Value::is_null)
                || args.get("steps").is_some_and(Value::is_null)
            {
                Err(
                    "`ops` was null (host CLI tool serializer dropped payload). Retry with flat {\"tool\":\"...\",\"args\":{...}} (separate parallel calls for large briefs) or pass `ops_json` as a JSON string."
                        .into(),
                )
            } else {
                let keys_hint = args
                    .as_object()
                    .filter(|m| !m.is_empty())
                    .map(|m| {
                        let mut ks: Vec<&str> = m.keys().map(String::as_str).collect();
                        ks.sort_unstable();
                        format!(" Received keys: [{}].", ks.join(", "))
                    })
                    .unwrap_or_default();
                Err(format!(
                    "Missing `tool` or `ops` (expected flat {{\"tool\":\"...\",\"args\":{{...}}}} or ops:[{{\"tool\":\"...\",\"args\":{{...}}}}]).{keys_hint}"
                ))
            }
        }
    }
}

pub(super) fn parse_execute_op(
    idx: usize,
    raw_op: &Value,
    total_ops: usize,
    null_count: usize,
) -> Result<NormalizedExecuteOp, String> {
    if raw_op.is_null() {
        return Err(format!(
            "Op #{idx} is null ({null_count}/{total_ops} items in `ops` were null — host CLI tool serializer dropped large nested objects). Retry using separate parallel flat calls {{\"tool\":\"...\",\"args\":{{...}}}} (1 op per call) or pass `ops_json` as a JSON string."
        ));
    }
    let decoded_buf;
    let op = match raw_op {
        Value::Object(_) => raw_op,
        Value::String(s) => {
            let trimmed = s.trim();
            match serde_json::from_str::<Value>(trimmed) {
                Ok(v @ Value::Object(_)) => {
                    decoded_buf = v;
                    &decoded_buf
                }
                _ => {
                    return Err(format!(
                        "Op #{idx} must be an object {{\"tool\":\"...\",\"args\":{{...}}}}, got non-object string."
                    ));
                }
            }
        }
        other => {
            return Err(format!(
                "Op #{idx} must be an object {{\"tool\":\"...\",\"args\":{{...}}}}, got {}.",
                json_type_name(other)
            ));
        }
    };

    let tool = op
        .get("tool")
        .or_else(|| op.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if tool.is_empty() {
        return Err(format!(
            "Op #{idx} is missing `tool` (expected {{\"tool\":\"...\",\"args\":{{...}}}})."
        ));
    }
    if matches!(tool.as_str(), "cockpit_execute" | "cockpit_batch") {
        let nested_args = op
            .get("args")
            .or_else(|| op.get("arguments"))
            .or_else(|| op.get("params"));
        let looks_like_bg_task = nested_args.is_some_and(|a| {
            let has_bg_id = a
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|s| s.trim().starts_with("bg-"))
                || a.get("ids").and_then(Value::as_array).is_some_and(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .any(|s| s.trim().starts_with("bg-"))
                });
            let is_task_action = a
                .get("action")
                .and_then(Value::as_str)
                .is_some_and(|act| matches!(act, "get" | "delegate_status"));
            has_bg_id || is_task_action
        });
        let looks_like_app_status = !looks_like_bg_task
            && nested_args.is_some_and(|a| {
                a.get("ops").is_none()
                    && a.get("steps").is_none()
                    && (a
                        .get("action")
                        .and_then(Value::as_str)
                        .is_some_and(|act| act.eq_ignore_ascii_case("status"))
                        || a.get("detail").and_then(Value::as_bool).is_some()
                        || a.get("include_live_usage").is_some())
            });
        let hint = if tool == "cockpit_batch" {
            " Hint: pass your list directly as top-level `ops: [{tool, args}, ...]` on `cockpit_execute` instead of wrapping in `cockpit_batch`."
        } else if looks_like_bg_task {
            " Hint: to poll background jobs (`bg-*`) or task checklists, use `tool: \"cockpit_tasks\"`."
        } else if looks_like_app_status {
            " Hint: to inspect Cockpit accounts, quotas or models, use `tool: \"cockpit_app_status\"` (e.g. `{\"tool\":\"cockpit_app_status\",\"args\":{\"detail\":true}}`)."
        } else {
            " Hint: pass the target operation name directly in `tool` (e.g. `cockpit_app_status`, `cockpit_tasks`, `fs_read_range`) instead of nesting `cockpit_execute`."
        };
        return Err(format!(
            "Recursion blocked: nested `{tool}` is forbidden inside `cockpit_execute` (op #{idx}).{hint}"
        ));
    }

    let step_id = op
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let raw_args = match op
        .get("args")
        .or_else(|| op.get("arguments"))
        .or_else(|| op.get("params"))
    {
        None | Some(Value::Null) => {
            if let Some(obj) = op.as_object() {
                let extra = collect_non_envelope_args(obj);
                if !extra.is_empty() {
                    Value::Object(extra)
                } else {
                    json!({})
                }
            } else {
                json!({})
            }
        }
        Some(Value::String(s)) if s.trim().is_empty() => json!({}),
        Some(Value::String(s)) if s.trim().starts_with('{') => {
            match serde_json::from_str::<Value>(s.trim()) {
                Ok(v @ Value::Object(_)) => v,
                _ => Value::String(s.clone()),
            }
        }
        Some(other) => other.clone(),
    };
    let default_cap = default_max_chars_for_tool(&tool) as u64;
    let max_chars = op
        .get("max_chars")
        .and_then(Value::as_u64)
        .unwrap_or(default_cap)
        .clamp(80, 8_000) as usize;

    Ok(NormalizedExecuteOp {
        tool,
        step_id,
        raw_args,
        max_chars,
    })
}
