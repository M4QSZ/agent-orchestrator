//! Estado compartido de streaming y extractores comunes (uso, diffs, archivos, subagentes).

use chrono::{DateTime, Utc};

use super::task_plan::TaskPlan;
use super::types::{AgentEvent, AgentId};

/// Estado por stream para deduplicar deltas parciales frente a resúmenes finales.
#[derive(Debug, Default)]
pub struct StreamParseState {
    pub saw_stream_delta: bool,
    pub saw_thinking_delta: bool,
    pub emitted_any_text: bool,
    pub agy_response_done: bool,
    pub saw_session_init: bool,
    pub last_thought: String,
    /// `tool_use_id` de Claude -> `(nombre, argumentos)` para etiquetar errores en `tool_result`.
    pub pending_tools: std::collections::HashMap<String, (String, String)>,
    /// `step_index` de Antigravity ya emitido como `ToolActivity`.
    pub seen_agy_tool_steps: std::collections::HashSet<u64>,
    /// `step_index` de Antigravity cuyo `usage` ya se contabilizó.
    pub seen_agy_usage_steps: std::collections::HashSet<u64>,
    pub agy_step_input_tokens: u64,
    pub agy_step_output_tokens: u64,
    pub agy_step_cache_tokens: u64,
    pub agy_step_thinking_tokens: u64,
    /// Dentro de un bloque `<SYSTEM_MESSAGE>...</SYSTEM_MESSAGE>` emitido en el stream de Antigravity.
    pub in_agy_system_message: bool,
    /// Buffer mínimo (<17 bytes) para detectar `<SYSTEM_MESSAGE>` / `</SYSTEM_MESSAGE>` partidos entre deltas.
    pub agy_sysmsg_buf: String,
}

pub(super) fn usage_event(
    agent_id: AgentId,
    u: &serde_json::Value,
    cost_usd: Option<f64>,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let n = |keys: &[&str]| -> u64 {
        keys.iter()
            .filter_map(|k| u.get(*k).and_then(|v| v.as_u64()))
            .sum()
    };
    let input_tokens = n(&["input_tokens"]);
    let output_tokens = n(&["output_tokens"]);
    let cache_tokens = n(&[
        "cache_read_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
        "cached_input_tokens",
    ]);
    let thinking_tokens = n(&["thinking_tokens", "reasoning_output_tokens"]);
    if input_tokens + output_tokens + cache_tokens + thinking_tokens == 0 && cost_usd.is_none() {
        return None;
    }
    Some(AgentEvent::Usage {
        agent_id,
        input_tokens,
        output_tokens,
        cache_tokens,
        thinking_tokens,
        cost_usd,
        timestamp,
    })
}

/// Extrae el texto de error exacto de un payload de resultado de herramienta o bloque MCP.
pub(super) fn tool_error_text(value: Option<&serde_json::Value>) -> Option<String> {
    let value = value?;
    let text = match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|i| {
                i.get("text")
                    .and_then(|t| t.as_str())
                    .or_else(|| i.as_str())
            })
            .collect::<Vec<_>>()
            .join("\n"),
        serde_json::Value::Object(_) => value
            .get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .or_else(|| tool_error_text(value.get("content")))
            .unwrap_or_else(|| value.to_string()),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub(super) fn clip_lines_preview(text: &str, prefix: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let shown: Vec<String> = lines
        .iter()
        .take(max_lines)
        .map(|l| format!("{prefix}{l}"))
        .collect();
    let mut out = shown.join("\n");
    if lines.len() > max_lines {
        out.push_str(&format!("\n{prefix}… (+{} líneas)", lines.len() - max_lines));
    }
    out
}

fn build_code_diff_snippet(obj: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    let old_txt = ["old_string", "oldString", "target", "TargetContent"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
        .filter(|s| !s.is_empty());
    let new_txt = ["new_string", "newString", "replacement", "ReplacementContent"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(|v| v.as_str()));

    if let (Some(old), Some(new)) = (old_txt, new_txt) {
        let mut out = String::new();
        out.push_str(&clip_lines_preview(old, "- ", 14));
        if !new.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&clip_lines_preview(new, "+ ", 18));
        }
        return (!out.is_empty()).then_some(out);
    }

    if let Some(patch) = [
        "patch",
        "diff",
        "CodeContent",
        "content",
        "new_string",
        "replacement",
    ]
    .iter()
    .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
    .filter(|s| !s.trim().is_empty())
    {
        return Some(clip_lines_preview(patch, "", 24));
    }
    None
}

pub(super) fn extract_file_touch_event(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let obj = input?.as_object()?;
    let lower = tool_name.to_ascii_lowercase();
    let bare = lower.rsplit("__").next().unwrap_or(&lower);
    let is_modify = matches!(
        bare,
        "edit"
            | "multiedit"
            | "write"
            | "patch"
            | "apply_patch"
            | "fs_patch"
            | "replace_file_content"
            | "multi_replace_file_content"
            | "write_to_file"
    ) || (bare.contains("patch") || bare.contains("write") || bare.contains("edit"));

    let is_read = !is_modify
        && (matches!(
            bare,
            "read"
                | "view_file"
                | "read_file"
                | "grep"
                | "grep_search"
                | "glob"
                | "find_by_name"
                | "ls"
                | "list_dir"
                | "fs_read_range"
                | "fs_search"
                | "fs_tree"
        ) || bare.contains("read")
            || bare.contains("search")
            || bare.contains("glob")
            || bare.contains("grep"));

    if !is_modify && !is_read {
        return None;
    }

    let path = [
        "file_path",
        "filePath",
        "path",
        "Path",
        "AbsolutePath",
        "TargetFile",
        "DirectoryPath",
        "SearchDirectory",
    ]
    .iter()
    .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .or_else(|| {
        obj.get("pattern")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })?
    .to_string();

    let snippet = if is_modify {
        build_code_diff_snippet(obj)
    } else {
        None
    };

    Some(AgentEvent::FileTouched {
        agent_id,
        path,
        modified: is_modify,
        snippet,
        timestamp,
    })
}

pub(super) fn format_subagent_tool_summary(
    tool_name: &str,
    input: Option<&serde_json::Value>,
) -> Option<String> {
    let lower = tool_name.trim().to_ascii_lowercase();
    let short = lower.rsplit("__").next().unwrap_or(&lower);
    let is_subagent = matches!(
        short,
        "invoke_subagent" | "cockpit_delegate_agent" | "swarm" | "task" | "agent"
    );
    if !is_subagent {
        return None;
    }
    let obj = input.and_then(serde_json::Value::as_object);
    let role = obj
        .and_then(|m| {
            m.get("Role")
                .or_else(|| m.get("role"))
                .or_else(|| m.get("name"))
                .or_else(|| m.get("subagent_type"))
                .or_else(|| m.get("TypeName"))
                .or_else(|| m.get("description"))
                .and_then(serde_json::Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Subagente");
    let model = obj
        .and_then(|m| {
            m.get("Model")
                .or_else(|| m.get("model"))
                .or_else(|| m.get("engine"))
                .and_then(serde_json::Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("inherit"));
    let task = obj
        .and_then(|m| {
            m.get("Prompt")
                .or_else(|| m.get("prompt"))
                .or_else(|| m.get("task"))
                .or_else(|| m.get("brief"))
                .and_then(serde_json::Value::as_str)
        })
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(90).collect::<String>());
    let mut out = match model {
        Some(m) => format!("{role} ({m})"),
        None => role.to_string(),
    };
    if let Some(t) = task {
        out.push_str(" — ");
        out.push_str(&t);
    }
    Some(out)
}

pub(super) fn extract_task_plan_event(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let input = input?;
    let (plan, replace) = TaskPlan::from_tool_input(tool_name, input)?;
    Some(AgentEvent::TaskPlanUpdated {
        agent_id,
        plan,
        replace,
        timestamp,
    })
}

pub(super) fn push_thought_delta(
    agent_id: AgentId,
    raw: &str,
    parse_state: &mut StreamParseState,
    events: &mut Vec<AgentEvent>,
    timestamp: DateTime<Utc>,
) {
    let trimmed = raw.trim_end();
    if trimmed.is_empty() {
        return;
    }
    let delta = if !parse_state.last_thought.is_empty()
        && let Some(rest) = trimmed.strip_prefix(&parse_state.last_thought)
    {
        rest.to_string()
    } else {
        raw.to_string()
    };
    parse_state.last_thought = trimmed.to_string();
    if !delta.is_empty() {
        events.push(AgentEvent::ThinkingDelta {
            agent_id,
            thought: delta,
            timestamp,
        });
    }
}
