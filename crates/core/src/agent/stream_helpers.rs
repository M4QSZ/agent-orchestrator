//! Estado compartido de streaming y extractores comunes (uso, diffs, archivos, subagentes).

use chrono::{DateTime, Utc};

use super::task_plan::TaskPlan;
use super::types::{AgentEvent, AgentId};

/// Límite máximo de herramientas pendientes rastreadas en `StreamParseState`.
pub const MAX_PENDING_TOOLS: usize = 128;
/// Límite máximo de índices de paso de Antigravity recordados en `StreamParseState`.
pub const MAX_SEEN_AGY_STEPS: usize = 4096;

/// Mapa acotado con expulsión FIFO para evitar crecimiento ilimitado en sesiones largas.
#[derive(Debug)]
pub struct BoundedMap<K, V, const MAX: usize> {
    map: std::collections::HashMap<K, V>,
    order: std::collections::VecDeque<K>,
}

impl<K, V, const MAX: usize> Default for BoundedMap<K, V, MAX> {
    fn default() -> Self {
        Self {
            map: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
        }
    }
}

impl<K, V, const MAX: usize> BoundedMap<K, V, MAX>
where
    K: Eq + std::hash::Hash + Clone,
{
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.map.contains_key(&key) {
            return self.map.insert(key, value);
        }
        while self.map.len() >= MAX {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&oldest);
        }
        if self.order.len() > MAX.saturating_mul(2) {
            self.order.retain(|k| self.map.contains_key(k));
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value)
    }

    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.remove(key)
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.get(key)
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
}

/// Conjunto acotado con expulsión FIFO para evitar crecimiento ilimitado en sesiones largas.
#[derive(Debug)]
pub struct BoundedSet<T, const MAX: usize> {
    set: std::collections::HashSet<T>,
    order: std::collections::VecDeque<T>,
}

impl<T, const MAX: usize> Default for BoundedSet<T, MAX> {
    fn default() -> Self {
        Self {
            set: std::collections::HashSet::new(),
            order: std::collections::VecDeque::new(),
        }
    }
}

impl<T, const MAX: usize> BoundedSet<T, MAX>
where
    T: Eq + std::hash::Hash + Clone,
{
    pub fn insert(&mut self, value: T) -> bool {
        if self.set.contains(&value) {
            return false;
        }
        while self.set.len() >= MAX {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.set.remove(&oldest);
        }
        self.order.push_back(value.clone());
        self.set.insert(value)
    }

    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.set.contains(value)
    }

    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.set.remove(value)
    }

    pub fn len(&self) -> usize {
        self.set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    pub fn clear(&mut self) {
        self.set.clear();
        self.order.clear();
    }
}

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
    pub pending_tools: BoundedMap<String, (String, String), MAX_PENDING_TOOLS>,
    /// `step_index` de Antigravity ya emitido como `ToolActivity`.
    pub seen_agy_tool_steps: BoundedSet<u64, MAX_SEEN_AGY_STEPS>,
    /// `step_index` de Antigravity cuyo `usage` ya se contabilizó.
    pub seen_agy_usage_steps: BoundedSet<u64, MAX_SEEN_AGY_STEPS>,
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
    if let Some(first_edit) = obj
        .get("edits")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_object())
    {
        return build_code_diff_snippet(first_edit);
    }
    None
}

fn short_tool_name(tool_name: &str) -> String {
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
pub(super) fn unwrap_mcp_tool_invocations(
    tool_name: &str,
    input: &serde_json::Value,
) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    unwrap_mcp_tool_invocations_inner(tool_name, input, 0, &mut out);
    out
}

fn extract_file_touch_event_direct(
    agent_id: AgentId,
    tool_name: &str,
    input: &serde_json::Value,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let obj = input.as_object()?;
    let bare = short_tool_name(tool_name);
    let is_modify = matches!(
        bare.as_str(),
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
            bare.as_str(),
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

pub(super) fn extract_file_touch_events(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Vec<AgentEvent> {
    let Some(val) = input else {
        return Vec::new();
    };
    unwrap_mcp_tool_invocations(tool_name, val)
        .into_iter()
        .filter_map(|(inner_tool, inner_input)| {
            extract_file_touch_event_direct(agent_id, &inner_tool, &inner_input, timestamp)
        })
        .collect()
}

pub(super) fn extract_file_touch_event(
    agent_id: AgentId,
    tool_name: &str,
    input: Option<&serde_json::Value>,
    timestamp: DateTime<Utc>,
) -> Option<AgentEvent> {
    let events = extract_file_touch_events(agent_id, tool_name, input, timestamp);
    if let Some(mod_ev) = events
        .iter()
        .find(|ev| matches!(ev, AgentEvent::FileTouched { modified: true, .. }))
    {
        return Some(mod_ev.clone());
    }
    events.into_iter().next()
}

fn format_subagent_tool_summary_direct(
    tool_name: &str,
    input: Option<&serde_json::Value>,
) -> Option<String> {
    let short = short_tool_name(tool_name);
    let is_subagent = matches!(
        short.as_str(),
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

pub(super) fn format_subagent_tool_summary(
    tool_name: &str,
    input: Option<&serde_json::Value>,
) -> Option<String> {
    if let Some(val) = input {
        for (inner_tool, inner_input) in unwrap_mcp_tool_invocations(tool_name, val) {
            if let Some(summary) =
                format_subagent_tool_summary_direct(&inner_tool, Some(&inner_input))
            {
                return Some(summary);
            }
        }
        None
    } else {
        format_subagent_tool_summary_direct(tool_name, None)
    }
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
