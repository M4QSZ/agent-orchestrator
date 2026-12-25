//! Cloudflare Code Mode MCP (`cockpit_search` + `cockpit_execute`) y compresión TSV/Markdown.
//!
//! Activable con `COCKPIT_MCP_PROFILE=codemode` (alias `2tool` / `cloudflare`) o vía
//! `cockpit_settings(mcp_profile: "codemode")` sin romper el modo por defecto.

use super::*;

const MAX_EXECUTE_OPS: usize = 12;
const MAX_EXECUTE_OUTPUT_CHARS: usize = 8_192;

fn classify_tool_category(name: &str) -> &'static str {
    if name.starts_with("fs_") {
        "fs"
    } else if name.starts_with("pc_") {
        "pc"
    } else if name == "cluster" {
        "cluster"
    } else if name.contains("roblox") || name.contains("blender") || name.contains("unity") {
        "game"
    } else if name.contains("media")
        || name.contains("video")
        || name.contains("image")
        || name.contains("canva")
    {
        "media"
    } else if name.contains("evolve") {
        "evolve"
    } else if name.contains("web")
        || name.contains("browser")
        || name.contains("gmail")
        || name.contains("research")
        || name.contains("whatsapp")
    {
        "web"
    } else if name.contains("memory")
        || name.contains("personal")
        || name.contains("preset")
        || name.contains("docs_lookup")
    {
        "brain"
    } else if name.contains("lsp")
        || name.contains("rts")
        || name.contains("run_checks")
        || name.contains("retrace")
        || name.contains("diff_radar")
        || name.contains("debug_probes")
        || name.contains("git_bisect")
        || name.contains("cartridge")
        || name.contains("compiled_flow")
        || name.contains("style_profile")
        || name.contains("security_scan")
    {
        "dev"
    } else {
        "cockpit"
    }
}

fn sanitize_tsv_cell(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    let mut count = 0usize;
    for ch in raw.chars() {
        let mapped = match ch {
            '\t' | '\n' | '\r' => ' ',
            other => other,
        };
        if mapped == ' ' {
            if prev_ws || out.is_empty() {
                continue;
            }
            prev_ws = true;
        } else {
            prev_ws = false;
        }
        if count >= max_chars {
            if max_chars >= 3 {
                while out.chars().count() > max_chars - 1 {
                    out.pop();
                }
                out.push('…');
            }
            break;
        }
        out.push(mapped);
        count += 1;
    }
    out.trim_end().to_string()
}

fn compact_args_signature(tool: &Value) -> String {
    let required: std::collections::HashSet<&str> = tool["inputSchema"]["required"]
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(props) = tool["inputSchema"]["properties"].as_object() else {
        return "[]".into();
    };
    let mut keys: Vec<&str> = props.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut items: Vec<String> = Vec::with_capacity(keys.len().min(8));
    for key in keys.iter().take(7) {
        if required.contains(key) {
            items.push(format!("{key}*"));
        } else {
            items.push((*key).to_string());
        }
    }
    if keys.len() > 7 {
        items.push(format!("+{}", keys.len() - 7));
    }
    format!("[{}]", items.join(","))
}

/// Tool 1 (`cockpit_search`): descubrimiento `$0` en formato TSV ultra-compacto.
/// Devuelve JSON Schema completo únicamente cuando `detail: true` para un tool concreto.
pub(super) fn handle_codemode_search(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let category = args
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let detail = args.get("detail").and_then(Value::as_bool).unwrap_or(false);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(15)
        .clamp(1, 100) as usize;
    let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let all = search_catalog(allow_pc_control, depth);

    // Exact detail lookup returns only the single requested tool schema.
    if detail && !query.is_empty() {
        if let Some(exact) = all
            .iter()
            .find(|t| t["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&query)))
        {
            return ok_text(serde_json::to_string(exact).unwrap_or_default());
        }
    }

    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut scored: Vec<(usize, &'static str, &Value)> = all
        .iter()
        .filter_map(|tool| {
            let name = tool["name"].as_str().unwrap_or("");
            let cat = classify_tool_category(name);
            if !category.is_empty() && cat != category && !cat.starts_with(&category) {
                return None;
            }
            if tokens.is_empty() {
                return Some((1, cat, tool));
            }
            let name_lc = name.to_ascii_lowercase();
            let desc_lc = tool["description"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase();
            let params_lc = tool["inputSchema"]["properties"]
                .as_object()
                .map(|m| {
                    m.keys()
                        .map(|k| k.to_ascii_lowercase())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let score = tokens.iter().fold(0usize, |acc, tok| {
                let exact_bonus = usize::from(name_lc == *tok) * 10;
                acc + exact_bonus
                    + usize::from(discovery_terms(name).split_whitespace().any(|word| word == *tok)) * 5
                    + usize::from(name_lc.contains(tok)) * 4
                    + usize::from(cat.contains(tok)) * 2
                    + usize::from(params_lc.contains(tok)) * 2
                    + usize::from(desc_lc.contains(tok))
            });
            (score > 0).then_some((score, cat, tool))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(b.1))
            .then_with(|| {
                a.2["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b.2["name"].as_str().unwrap_or(""))
            })
    });

    if detail {
        if let Some((_, _, first)) = scored.first() {
            return ok_text(serde_json::to_string(first).unwrap_or_default());
        }
        return ok_text(format!(
            "No tool matched query `{query}`. Try broader keywords or call `cockpit_search` without `query` to list available tools."
        ));
    }

    let total = scored.len();
    let mut lines = Vec::with_capacity(limit.min(total) + 2);
    lines.push("cat\tname\targs\tdesc".to_string());
    let shown: Vec<_> = scored.into_iter().skip(offset).take(limit).collect();
    let shown_count = shown.len();
    for (_, cat, tool) in shown {
        let name = tool["name"].as_str().unwrap_or("");
        let sig = compact_args_signature(tool);
        let desc = sanitize_tsv_cell(tool["description"].as_str().unwrap_or(""), 90);
        lines.push(format!("{cat}\t{name}\t{sig}\t{desc}"));
    }
    if total > offset + shown_count || offset > 0 {
        lines.push(format!("# total={total} shown={shown_count} offset={offset}"));
    }
    ok_text(lines.join("\n"))
}

struct StepMemory {
    id: String,
    text: String,
    parsed: Option<Value>,
    is_err: bool,
}

impl StepMemory {
    fn resolve_path(&self, path: &[&str]) -> Option<Value> {
        if path.is_empty() {
            return Some(
                self.parsed
                    .clone()
                    .unwrap_or_else(|| Value::String(self.text.clone())),
            );
        }
        // Allow optional `.result.` prefix (e.g. `$0.result.id` or `$0.id`).
        let effective = if path.first() == Some(&"result") {
            &path[1..]
        } else {
            path
        };
        if effective.is_empty() {
            return Some(
                self.parsed
                    .clone()
                    .unwrap_or_else(|| Value::String(self.text.clone())),
            );
        }
        if effective == ["text"] {
            return Some(Value::String(self.text.clone()));
        }
        if effective == ["ok"] {
            return Some(Value::Bool(!self.is_err));
        }
        let mut cur = self.parsed.as_ref()?;
        for seg in effective {
            if let Ok(idx) = seg.parse::<usize>()
                && let Some(arr) = cur.as_array()
            {
                cur = arr.get(idx)?;
            } else {
                cur = cur.get(*seg)?;
            }
        }
        Some(cur.clone())
    }
}

fn lookup_step_ref(expr: &str, history: &[StepMemory]) -> Option<Value> {
    let clean = expr
        .trim()
        .trim_start_matches('$')
        .trim_start_matches('{')
        .trim_end_matches('}');
    if clean.is_empty() {
        return None;
    }
    let parts: Vec<&str> = clean.split('.').filter(|s| !s.is_empty()).collect();
    let head = *parts.first()?;
    let tail = &parts[1..];
    let step = if head == "prev" {
        history.last()?
    } else if let Ok(idx) = head.parse::<usize>() {
        history.get(idx)?
    } else {
        history.iter().rev().find(|s| !s.id.is_empty() && s.id == head)?
    };
    step.resolve_path(tail)
}

fn value_to_inline_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn interpolate_string_refs(s: &str, history: &[StepMemory]) -> Value {
    if history.is_empty() || !s.contains('$') {
        return Value::String(s.to_string());
    }
    let trimmed = s.trim();
    // Exact full-token ref preserves native JSON type (int/bool/array/object/string).
    if trimmed.starts_with('$')
        && !trimmed.contains(char::is_whitespace)
        && trimmed.matches('$').count() == 1
        && let Some(val) = lookup_step_ref(trimmed, history)
    {
        return val;
    }
    // Inline template interpolation for `$prev.foo`, `$0.result.id`, `${step1.path}`.
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(rel_end) = s[i + 2..].find('}') {
                    let token = &s[i + 2..i + 2 + rel_end];
                    if let Some(val) = lookup_step_ref(token, history) {
                        out.push_str(&value_to_inline_str(&val));
                        i = i + 2 + rel_end + 1;
                        continue;
                    }
                }
            } else {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() {
                    let b = bytes[end];
                    if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-' {
                        end += 1;
                    } else {
                        break;
                    }
                }
                while end > start && bytes[end - 1] == b'.' {
                    end -= 1;
                }
                if end > start {
                    let token = &s[start..end];
                    if let Some(val) = lookup_step_ref(token, history) {
                        out.push_str(&value_to_inline_str(&val));
                        i = end;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    Value::String(out)
}

fn resolve_args_refs(val: &Value, history: &[StepMemory]) -> Value {
    match val {
        Value::String(s) => interpolate_string_refs(s, history),
        Value::Array(arr) => Value::Array(arr.iter().map(|v| resolve_args_refs(v, history)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), resolve_args_refs(v, history)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn looks_like_html(text: &str) -> bool {
    let head: String = text.trim_start().chars().take(256).collect();
    let low = head.to_ascii_lowercase();
    low.starts_with("<!doctype html")
        || low.starts_with("<html")
        || low.contains("<body")
        || (low.contains("<div") && low.contains("</div>"))
        || (low.contains("<p>") && low.contains("</p>"))
}

fn strip_html_to_compact_text(html: &str) -> String {
    // Strip <script> and <style> blocks first, then collapse HTML tags into clean lines.
    let mut cleaned = String::with_capacity(html.len() / 2);
    let lower = html.to_ascii_lowercase();
    let mut pos = 0usize;
    while pos < html.len() {
        let rest_lc = &lower[pos..];
        if let Some(rel) = rest_lc.find("<script").or_else(|| rest_lc.find("<style")) {
            let tag_start = pos + rel;
            cleaned.push_str(&html[pos..tag_start]);
            let close_tag = if lower[tag_start..].starts_with("<script") {
                "</script>"
            } else {
                "</style>"
            };
            if let Some(end_rel) = lower[tag_start..].find(close_tag) {
                pos = tag_start + end_rel + close_tag.len();
            } else {
                break;
            }
        } else {
            cleaned.push_str(&html[pos..]);
            break;
        }
    }
    let mut out = String::with_capacity(cleaned.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in cleaned.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("h1") || t.starts_with("h2") || t.starts_with("h3") {
                    out.push_str("\n## ");
                } else if t.starts_with("li") {
                    out.push_str("\n- ");
                } else if t.starts_with("tr")
                    || t.starts_with("p")
                    || t.starts_with("br")
                    || t.starts_with("/p")
                    || t.starts_with("/div")
                    || t.starts_with("/li")
                    || t.starts_with("/h")
                {
                    out.push('\n');
                } else if t.starts_with("td") || t.starts_with("th") {
                    out.push('\t');
                }
            }
            _ if in_tag => {
                if tag_buf.len() < 16 {
                    tag_buf.push(ch);
                }
            }
            other => out.push(other),
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");
    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn json_to_compact(val: &Value, format: &str) -> String {
    let is_md = format == "md";
    match val {
        Value::Array(arr) if !arr.is_empty() && arr.iter().all(Value::is_object) => {
            let mut cols: Vec<String> = Vec::new();
            for item in arr.iter().take(20) {
                if let Some(obj) = item.as_object() {
                    for k in obj.keys() {
                        if !cols.contains(k) && cols.len() < 10 {
                            cols.push(k.clone());
                        }
                    }
                }
            }
            if cols.is_empty() {
                return "[]".into();
            }
            let mut lines = Vec::with_capacity(arr.len() + 2);
            if is_md {
                lines.push(format!("| {} |", cols.join(" | ")));
                lines.push(format!(
                    "| {} |",
                    cols.iter().map(|_| "---").collect::<Vec<_>>().join(" | ")
                ));
                for item in arr {
                    let cells: Vec<String> = cols
                        .iter()
                        .map(|c| {
                            let raw = item.get(c).map(value_to_inline_str).unwrap_or_default();
                            sanitize_tsv_cell(&raw, 80).replace('|', "\\|")
                        })
                        .collect();
                    lines.push(format!("| {} |", cells.join(" | ")));
                }
            } else {
                lines.push(cols.join("\t"));
                for item in arr {
                    let cells: Vec<String> = cols
                        .iter()
                        .map(|c| {
                            let raw = item.get(c).map(value_to_inline_str).unwrap_or_default();
                            sanitize_tsv_cell(&raw, 80)
                        })
                        .collect();
                    lines.push(cells.join("\t"));
                }
            }
            lines.join("\n")
        }
        Value::Object(map) => {
            let mut lines = Vec::with_capacity(map.len() + 1);
            if !is_md {
                lines.push("key\tvalue".to_string());
            }
            for (k, v) in map {
                let rendered = match v {
                    Value::Array(a) => {
                        let inline = value_to_inline_str(v);
                        if inline.chars().count() <= 600 {
                            sanitize_tsv_cell(&inline, 600)
                        } else {
                            let head = sanitize_tsv_cell(&inline, 560);
                            format!("{head}… ({} items)", a.len())
                        }
                    }
                    other => sanitize_tsv_cell(&value_to_inline_str(other), 320),
                };
                if is_md {
                    lines.push(format!("- **{k}**: {rendered}"));
                } else {
                    lines.push(format!("{k}\t{rendered}"));
                }
            }
            lines.join("\n")
        }
        other => value_to_inline_str(other),
    }
}

/// Returns `true` ONLY for terminal / build / test runner tools whose verbose logs benefit from
/// `cli_filter`. Code/search/report tools (`fs_read_range`, `fs_skeleton`, `cockpit_delegate_agent`,
/// etc.) MUST bypass `cli_filter` so stacktrace/cargo filters never strip `std::`/`core::`/`tokio::`
/// lines out of source code or structured reports.
fn is_cli_filterable_tool(tool: &str) -> bool {
    matches!(
        tool,
        "pc_run_command_queued"
            | "cockpit_terminal_status"
            | "cockpit_self_rebuild"
            | "cockpit_rts"
            | "cockpit_run_checks"
    )
}

fn default_max_chars_for_tool(tool: &str) -> usize {
    if is_cli_filterable_tool(tool) {
        3_200
    } else {
        8_000
    }
}

/// Compresión tipo "Cloudflare Markdown for Agents" para respuestas extensas (JSON/HTML/logs).
#[cfg(test)]
pub(super) fn compress_agent_response(
    raw: &str,
    format: &str,
    max_chars: usize,
    limit: Option<usize>,
    offset: usize,
) -> String {
    compress_agent_response_for_tool("", raw, format, max_chars, limit, offset)
}

fn compress_agent_response_for_tool(
    tool: &str,
    raw: &str,
    format: &str,
    max_chars: usize,
    limit: Option<usize>,
    offset: usize,
) -> String {
    let trimmed = raw.trim();
    let converted = if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
    {
        json_to_compact(&parsed, format)
    } else if looks_like_html(trimmed) {
        strip_html_to_compact_text(trimmed)
    } else if is_cli_filterable_tool(tool) && trimmed.len() > 1_200 {
        crate::cli_filter::filter_cli_output(None, trimmed, Some(max_chars)).text
    } else {
        trimmed.to_string()
    };

    let paged = if offset > 0 || limit.is_some() {
        let all_lines: Vec<&str> = converted.lines().collect();
        let total = all_lines.len();
        let take_n = limit.unwrap_or(total);
        let slice: Vec<&str> = all_lines.into_iter().skip(offset).take(take_n).collect();
        let shown = slice.len();
        let mut s = slice.join("\n");
        if total > offset + shown || offset > 0 {
            s.push_str(&format!("\n# lines_total={total} shown={shown} offset={offset}"));
        }
        s
    } else {
        converted
    };

    if paged.chars().count() > max_chars {
        let mut clipped: String = paged.chars().take(max_chars).collect();
        clipped.push_str("…");
        clipped
    } else {
        paged
    }
}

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

struct NormalizedExecuteOp {
    tool: String,
    step_id: String,
    raw_args: Value,
    max_chars: usize,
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

fn apply_result_projection(raw: &str, args: &Value) -> String {
    let grep = args
        .get("grep")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let exclude = args
        .get("exclude")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let head = args.get("head").and_then(Value::as_u64).map(|n| n as usize);
    let tail = args.get("tail").and_then(Value::as_u64).map(|n| n as usize);
    let count_only = args.get("count_only").and_then(Value::as_bool).unwrap_or(false);
    if grep.is_none() && exclude.is_none() && head.is_none() && tail.is_none() && !count_only {
        return raw.to_string();
    }
    let mut lines: Vec<&str> = raw.lines().collect();
    if let Some(ref needle) = grep {
        lines.retain(|l| l.to_ascii_lowercase().contains(needle.as_str()));
    }
    if let Some(ref excl) = exclude {
        lines.retain(|l| !l.to_ascii_lowercase().contains(excl.as_str()));
    }
    let matched = lines.len();
    if count_only {
        return format!("lines={matched}");
    }
    if let Some(n) = head {
        lines.truncate(n);
    } else if let Some(n) = tail {
        let skip = lines.len().saturating_sub(n);
        lines = lines.into_iter().skip(skip).collect();
    }
    lines.join("\n")
}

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

pub(super) fn extract_execute_ops(args: &Value) -> Result<Vec<Value>, String> {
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

fn parse_execute_op(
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

/// Tool 2 (`cockpit_execute`): orquestación secuencial en 1 round-trip con referencias
/// (`$prev`, `$0.result.id`, `$step_id.field`), bloqueo de recursión y salida TSV/Markdown.
pub(super) fn handle_codemode_execute(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let ops = match extract_execute_ops(args) {
        Ok(list) => list,
        Err(msg) => return err_text(msg),
    };
    if ops.is_empty() {
        return err_text("`ops` cannot be empty".into());
    }
    if ops.len() > MAX_EXECUTE_OPS {
        return err_text(format!(
            "Execute exceeds limit of {MAX_EXECUTE_OPS} ops (received {}). No ops executed.",
            ops.len()
        ));
    }

    // Validate all ops (reject null items, malformed entries, missing tool & recursion) before running any op.
    let null_count = ops.iter().filter(|v| v.is_null()).count();
    let mut normalized: Vec<NormalizedExecuteOp> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        match parse_execute_op(idx, op, ops.len(), null_count) {
            Ok(parsed) => normalized.push(parsed),
            Err(msg) => return err_text(msg),
        }
    }

    let format = match args
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("tsv")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "md" | "markdown" => "md",
        _ => "tsv",
    };
    let continue_on_error = args
        .get("continue_on_error")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let summary_only = args
        .get("summary_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let page_limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n.clamp(1, 500) as usize);
    let page_offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let mut media = Vec::new();
    let mut history: Vec<StepMemory> = Vec::with_capacity(normalized.len());
    let mut op_meta: Vec<(String, usize, Option<String>)> = Vec::with_capacity(normalized.len());
    let mut summary_rows: Vec<(usize, String, String, bool, usize, String)> =
        Vec::with_capacity(normalized.len());
    let mut aborted = false;

    for (idx, op) in normalized.into_iter().enumerate() {
        let tool = op.tool;
        let step_id = op.step_id;
        let resolved_args = resolve_args_refs(&op.raw_args, &history);
        let max_chars = op.max_chars;
        let target_path = resolved_args
            .get("path")
            .and_then(Value::as_str)
            .map(|p| p.replace('\\', "/").to_ascii_lowercase());

        let res = call_tool_with_depth(&tool, &resolved_args, allow_pc_control, depth);
        let is_err = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let (text, blocks) = operation_content(res);
        media.extend(blocks);
        let parsed = serde_json::from_str::<Value>(&text).ok();
        let preview = sanitize_tsv_cell(&text, 72);

        summary_rows.push((idx, step_id.clone(), tool.clone(), is_err, text.len(), preview));
        op_meta.push((tool, max_chars, target_path));
        history.push(StepMemory {
            id: step_id,
            text,
            parsed,
            is_err,
        });

        if is_err && !continue_on_error {
            aborted = true;
            break;
        }
    }

    let mut out = String::new();
    let single_compact = summary_rows.len() == 1
        && !summary_only
        && summary_rows[0].1.is_empty();

    if single_compact {
        let (_, _, tool, is_err, chars, _) = &summary_rows[0];
        let st = if *is_err { "err" } else { "ok" };
        let projected = apply_result_projection(&history[0].text, args);
        let compressed = compress_agent_response_for_tool(
            tool,
            &projected,
            format,
            op_meta[0].1,
            page_limit,
            page_offset,
        );
        out.push_str(&format!("# {tool} ({st} · {chars}c)\n"));
        out.push_str(&compressed);
    } else {
        if format == "md" {
            out.push_str("| # | id | tool | status | chars | preview |\n");
            out.push_str("| --- | --- | --- | --- | --- | --- |\n");
            for (idx, id, tool, is_err, chars, preview) in &summary_rows {
                let id_disp = if id.is_empty() { "-" } else { id.as_str() };
                let st = if *is_err { "err" } else { "ok" };
                let esc = preview.replace('|', "\\|");
                out.push_str(&format!("| {idx} | {id_disp} | {tool} | {st} | {chars} | {esc} |\n"));
            }
        } else {
            out.push_str("idx\tid\ttool\tstatus\tchars\tpreview\n");
            for (idx, id, tool, is_err, chars, preview) in &summary_rows {
                let id_disp = if id.is_empty() { "-" } else { id.as_str() };
                let st = if *is_err { "err" } else { "ok" };
                out.push_str(&format!("{idx}\t{id_disp}\t{tool}\t{st}\t{chars}\t{preview}\n"));
            }
        }

        if !summary_only && !history.is_empty() {
            if history.len() == 1 {
                let projected = apply_result_projection(&history[0].text, args);
                let compressed = compress_agent_response_for_tool(
                    &op_meta[0].0,
                    &projected,
                    format,
                    op_meta[0].1,
                    page_limit,
                    page_offset,
                );
                if format == "md" {
                    out.push_str("\n### Result\n");
                } else {
                    out.push_str("\n# result\n");
                }
                out.push_str(&compressed);
            } else {
                // Multi-op batch: emit bodies for ALL ops (instead of discarding ops[0..n-1]),
                // skipping earlier `fs_read_range` bodies superseded by a later `fs_patch` on the same file.
                let last_idx = history.len() - 1;
                let per_non_final_cap = (MAX_EXECUTE_OUTPUT_CHARS / history.len()).clamp(800, 3_600);
                for (i, step) in history.iter().enumerate() {
                    let (ref tool, max_chars, ref target_path) = op_meta[i];
                    let superseded_read = i < last_idx
                        && tool == "fs_read_range"
                        && target_path.as_ref().is_some_and(|p| {
                            op_meta[i + 1..].iter().any(|(later_tool, _, later_path)| {
                                later_tool == "fs_patch" && later_path.as_ref() == Some(p)
                            })
                        });
                    if superseded_read {
                        continue;
                    }
                    let is_last = i == last_idx;
                    let projected = if is_last {
                        apply_result_projection(&step.text, args)
                    } else {
                        step.text.clone()
                    };
                    let cap = if is_last {
                        max_chars
                    } else {
                        max_chars.min(per_non_final_cap)
                    };
                    let (lim, off) = if is_last { (page_limit, page_offset) } else { (None, 0) };
                    let compressed = compress_agent_response_for_tool(tool, &projected, format, cap, lim, off);
                    if format == "md" {
                        out.push_str(&format!("\n### [{i}] {tool}\n"));
                    } else {
                        out.push_str(&format!("\n# [{i}] {tool}\n"));
                    }
                    out.push_str(&compressed);
                }
            }
        }
    }

    if out.len() > MAX_EXECUTE_OUTPUT_CHARS {
        let raw_len = out.len();
        let spill_suffix = crate::cli_filter::save_spill_ticket(&out)
            .map(|id| {
                format!(
                    "\n…[capped at 8KB · full output in @spill:{id} · use fs_read_range(path:\"@spill:{id}\")]"
                )
            })
            .unwrap_or_else(|| "\n…[capped at 8KB]".to_string());
        let cap = MAX_EXECUTE_OUTPUT_CHARS.saturating_sub(spill_suffix.len());
        let cut = out.floor_char_boundary(cap);
        out.truncate(cut);
        out.push_str(&spill_suffix);
        crate::telemetry::record_token_saving("codemode", raw_len, out.len(), "cockpit_execute_spill");
    }

    with_media(if aborted { err_text(out) } else { ok_text(out) }, media)
}

#[cfg(test)]
mod codemode_tests {
    use super::*;

    #[test]
    fn codemode_tools_list_exposes_exactly_two_tools_and_cuts_schema_over_90_percent() {
        let full_tools = tool_definitions_for_depth_full(true, 0);
        let full_json = serde_json::to_string(&full_tools).unwrap();
        let full_bytes = full_json.len();
        let full_tokens_est = full_bytes.div_ceil(4);

        for alias in ["codemode", "2tool", "cloudflare"] {
            with_mcp_profile_for_test(alias, || {
                let list_resp = handle_request(json!(1), "tools/list", &json!({}), true);
                let tools = list_resp["result"]["tools"].as_array().unwrap();
                assert_eq!(tools.len(), 2, "alias `{alias}` must expose exactly 2 tools");
                let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
                assert_eq!(names, vec!["cockpit_search", "cockpit_execute"]);

                let cm_json = serde_json::to_string(tools).unwrap();
                let cm_bytes = cm_json.len();
                let cm_tokens_est = cm_bytes.div_ceil(4);
                let reduction_pct = (1.0 - (cm_bytes as f64 / full_bytes as f64)) * 100.0;

                if alias == "codemode" {
                    eprintln!(
                        "[CODEMODE METRICS] full={} tools ({} bytes / ~{} tokens) -> codemode=2 tools ({} bytes / ~{} tokens) | reduction={:.2}%",
                        full_tools.len(),
                        full_bytes,
                        full_tokens_est,
                        cm_bytes,
                        cm_tokens_est,
                        reduction_pct
                    );
                }

                assert!(
                    cm_tokens_est <= 350,
                    "codemode tools/list exceeded 350 token cap: ~{cm_tokens_est} tokens ({cm_bytes} bytes)"
                );
                assert!(
                    reduction_pct >= 90.0,
                    "expected >=90% schema reduction, got {reduction_pct:.2}% ({full_bytes} -> {cm_bytes})"
                );

                // initialize instructions should advertise Code Mode flow.
                let init = handle_request(json!(2), "initialize", &json!({}), true);
                let instr = init["result"]["instructions"].as_str().unwrap();
                assert!(instr.contains("cockpit_search") && instr.contains("cockpit_execute"));
            });
        }
    }

    #[test]
    fn codemode_search_returns_compact_tsv_and_full_schema_only_on_detail() {
        let tsv_res = call_tool(
            "cockpit_search",
            &json!({ "query": "read range", "category": "fs", "limit": 5 }),
            false,
        );
        assert!(tsv_res["isError"].is_null());
        let tsv = tsv_res["content"][0]["text"].as_str().unwrap();
        assert!(tsv.starts_with("cat\tname\targs\tdesc\n"));
        assert!(tsv.contains("fs\tfs_read_range\t["));
        assert!(!tsv.contains("\"inputSchema\""), "TSV search must not dump JSON Schema");

        // Full schema returned ONLY when detail:true is passed.
        let detail_res = call_tool(
            "cockpit_search",
            &json!({ "query": "fs_read_range", "detail": true }),
            false,
        );
        assert!(detail_res["isError"].is_null());
        let detail_json: Value =
            serde_json::from_str(detail_res["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(detail_json["name"], "fs_read_range");
        assert!(detail_json["inputSchema"]["properties"].is_object());

        // Unmatched detail search returns an informative non-error result (not a tool failure).
        let miss_res = call_tool(
            "cockpit_search",
            &json!({ "query": "helium", "detail": true }),
            false,
        );
        assert!(miss_res["isError"].is_null());
        let miss_txt = miss_res["content"][0]["text"].as_str().unwrap();
        assert!(miss_txt.contains("No tool matched query `helium`"));
    }

    #[test]
    fn codemode_execute_chains_ops_with_refs_handles_errors_and_blocks_recursion() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("chain_demo.txt");
        std::fs::write(&file, "alpha\nbeta\ngamma\n").unwrap();
        let file_str = file.to_string_lossy().to_string();

        // Chain 3 real ops in 1 round-trip using `$0.theme_preset` (JSON field ref) and `$prev`.
        let chained = call_tool(
            "cockpit_execute",
            &json!({
                "format": "tsv",
                "ops": [
                    { "id": "cfg", "tool": "cockpit_settings", "args": { "action": "get" } },
                    { "id": "patch", "tool": "fs_patch", "args": { "path": file_str, "target": "beta", "replacement": "theme=$0.result.theme_preset" } },
                    { "id": "read", "tool": "fs_read_range", "args": { "path": file_str, "start_line": 1, "end_line": 3, "force": true } }
                ]
            }),
            false,
        );
        assert!(chained["isError"].is_null(), "chained execute failed: {chained}");
        let out = chained["content"][0]["text"].as_str().unwrap();
        assert!(out.starts_with("idx\tid\ttool\tstatus\tchars\tpreview\n"));
        assert!(out.contains("0\tcfg\tcockpit_settings\tok\t"));
        assert!(out.contains("1\tpatch\tfs_patch\tok\t"));
        assert!(out.contains("2\tread\tfs_read_range\tok\t"));
        assert!(out.contains("theme="), "expected $0.result.theme_preset interpolation in:\n{out}");
        assert!(!out.contains("theme=$0.result.theme_preset"), "ref was not interpolated!");

        // Recursion MUST be rejected before any op runs.
        let marker = dir.path().join("should_not_exist.txt");
        let rec_exec = call_tool(
            "cockpit_execute",
            &json!({
                "ops": [
                    { "tool": "fs_patch", "args": { "path": marker, "target": "", "replacement": "bad" } },
                    { "tool": "cockpit_execute", "args": { "ops": [] } }
                ]
            }),
            false,
        );
        assert_eq!(rec_exec["isError"], true);
        assert!(rec_exec["content"][0]["text"].as_str().unwrap().contains("Recursion blocked"));
        assert!(!marker.exists(), "no ops should run when recursion is detected");

        let rec_batch = call_tool(
            "cockpit_execute",
            &json!({ "ops": [{ "tool": "cockpit_batch", "args": { "steps": [] } }] }),
            false,
        );
        assert_eq!(rec_batch["isError"], true);

        let rec_bg_hint = call_tool(
            "cockpit_execute",
            &json!({ "ops": [{ "tool": "cockpit_execute", "args": { "action": "get", "id": "bg-6734c21e" } }] }),
            false,
        );
        assert_eq!(rec_bg_hint["isError"], true);
        let rec_bg_txt = rec_bg_hint["content"][0]["text"].as_str().unwrap();
        assert!(rec_bg_txt.contains("Recursion blocked"));
        assert!(rec_bg_txt.contains("cockpit_tasks"));

        let rec_status_hint = call_tool(
            "cockpit_execute",
            &json!({ "tool": "cockpit_execute", "args": { "action": "status", "detail": true } }),
            false,
        );
        assert_eq!(rec_status_hint["isError"], true);
        let rec_status_txt = rec_status_hint["content"][0]["text"].as_str().unwrap();
        assert!(rec_status_txt.contains("Recursion blocked"));
        assert!(rec_status_txt.contains("cockpit_app_status"));

        // Error handling: default stops on first error; continue_on_error:true runs remaining ops.
        let missing = dir.path().join("nope.txt");
        let stop_res = call_tool(
            "cockpit_execute",
            &json!({
                "ops": [
                    { "id": "bad", "tool": "fs_read_range", "args": { "path": missing, "force": true } },
                    { "id": "after", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
                ]
            }),
            false,
        );
        assert_eq!(stop_res["isError"], true);
        assert!(!stop_res["content"][0]["text"].as_str().unwrap().contains("\tafter\t"));

        let cont_res = call_tool(
            "cockpit_execute",
            &json!({
                "format": "md",
                "continue_on_error": true,
                "ops": [
                    { "id": "bad", "tool": "fs_read_range", "args": { "path": missing, "force": true } },
                    { "id": "after", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
                ]
            }),
            false,
        );
        assert!(cont_res["isError"].is_null());
        let md = cont_res["content"][0]["text"].as_str().unwrap();
        assert!(md.contains("| 0 | bad | fs_read_range | err |"));
        assert!(md.contains("| 1 | after | cockpit_search | ok |"));

        // SafeReadOnly permission boundary is enforced inside cockpit_execute.
        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            let blocked = call_tool(
                "cockpit_execute",
                &json!({
                    "ops": [{ "tool": "fs_patch", "args": { "path": file_str, "target": "alpha", "replacement": "x" } }]
                }),
                false,
            );
            assert_eq!(blocked["isError"], true);
        });
    }

    #[test]
    fn agent_response_compression_shrinks_html_and_json_to_compact_tsv_md() {
        let html = "<!DOCTYPE html><html><head><style>.a{color:red}</style><script>console.log(1)</script></head><body><div class=\"wrap\"><h1>Title</h1><p>Hello   world</p><ul><li>Item 1</li><li>Item 2</li></ul></div></body></html>";
        let compact_html = compress_agent_response(html, "md", 2_000, None, 0);
        assert!(compact_html.contains("## Title"));
        assert!(compact_html.contains("Hello world"));
        assert!(!compact_html.contains("<script>") && !compact_html.contains("console.log"));
        assert!(compact_html.len() * 2 < html.len(), "expected >50% HTML compression");

        let json_rows = json!([
            {"id": 1, "name": "alpha", "status": "ok"},
            {"id": 2, "name": "beta", "status": "ok"}
        ])
        .to_string();
        let tsv = compress_agent_response(&json_rows, "tsv", 2_000, None, 0);
        assert!(tsv.contains("id\tname\tstatus"));
        assert!(tsv.contains("1\talpha\tok"));
        assert!(tsv.len() < json_rows.len());
    }

    #[test]
    fn codemode_execute_handles_null_ops_and_resilient_input_forms() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("untouched.txt");

        // All-null ops (AGY call_mcp_tool truncation glitch) reports exact null count & recovery hint.
        let all_null = call_tool(
            "cockpit_execute",
            &json!({ "continue_on_error": true, "ops": [null, null, null, null] }),
            false,
        );
        assert_eq!(all_null["isError"], true);
        let msg = all_null["content"][0]["text"].as_str().unwrap();
        assert!(msg.contains("Op #0 is null (4/4 items"), "unexpected msg: {msg}");
        assert!(msg.contains("JSON string"), "missing recovery hint: {msg}");

        // Mixed [valid, null] must fail atomically before running op #0 (never silently drop work).
        let mixed_null = call_tool(
            "cockpit_execute",
            &json!({
                "ops": [
                    { "tool": "fs_patch", "args": { "path": marker, "target": "", "replacement": "bad" } },
                    null
                ]
            }),
            false,
        );
        assert_eq!(mixed_null["isError"], true);
        assert!(mixed_null["content"][0]["text"].as_str().unwrap().contains("Op #1 is null (1/2 items"));
        assert!(!marker.exists(), "op #0 must not execute when a sibling op is null");

        // JSON-stringified `ops` and `ops_json` survive nested-array stripping by host CLIs.
        let ops_str = serde_json::to_string(&json!([
            { "id": "s1", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
        ]))
        .unwrap();
        let str_res = call_tool("cockpit_execute", &json!({ "ops": ops_str }), false);
        assert!(str_res["isError"].is_null(), "stringified ops failed: {str_res}");
        assert!(str_res["content"][0]["text"].as_str().unwrap().contains("0\ts1\tcockpit_search\tok\t"));

        let ops_json_res = call_tool("cockpit_execute", &json!({ "ops_json": ops_str }), false);
        assert!(ops_json_res["isError"].is_null(), "ops_json failed: {ops_json_res}");
        assert!(ops_json_res["content"][0]["text"].as_str().unwrap().contains("0\ts1\tcockpit_search\tok\t"));

        // Single op object in `ops` + flat top-level `{tool, args}` + `name`/`arguments` aliases.
        let obj_res = call_tool(
            "cockpit_execute",
            &json!({ "ops": { "name": "cockpit_search", "arguments": "{\"query\":\"fs_tree\",\"limit\":1}" } }),
            false,
        );
        assert!(obj_res["isError"].is_null(), "single-object ops failed: {obj_res}");

        let flat_res = call_tool(
            "cockpit_execute",
            &json!({ "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }),
            false,
        );
        assert!(flat_res["isError"].is_null(), "flat top-level execute failed: {flat_res}");

        // Empty `ops: []` paired with flat top-level `tool` falls back to flat single-op execution.
        let empty_ops_with_tool = call_tool(
            "cockpit_execute",
            &json!({ "ops": [], "tool": "cockpit_search", "args": "" }),
            false,
        );
        assert!(
            empty_ops_with_tool["isError"].is_null(),
            "empty ops + top-level tool failed: {empty_ops_with_tool}"
        );

        // Wrapped JSON string inside `args` containing `{tool, args}` unwraps cleanly.
        let wrapped_args = call_tool(
            "cockpit_execute",
            &json!({ "args": "{\"tool\":\"cockpit_search\",\"args\":{\"query\":\"fs_tree\",\"limit\":1}}" }),
            false,
        );
        assert!(wrapped_args["isError"].is_null(), "wrapped args failed: {wrapped_args}");

        // Schema advertises flat {tool, args} and ops_json without requiring `ops`.
        let cm_defs = codemode_tool_definitions();
        let exec_schema = &cm_defs[1]["inputSchema"];
        assert!(exec_schema["properties"]["tool"].is_object());
        assert!(exec_schema["properties"]["args"].is_object());
        assert!(exec_schema["properties"]["ops_json"].is_object());
        assert!(exec_schema.get("required").is_none());
    }

    #[test]
    fn codemode_execute_infers_readonly_flat_ops_and_preserves_unwrapped_args() {
        let dir = tempfile::tempdir().unwrap();
        let sample = dir.path().join("sample.rs");
        std::fs::write(&sample, "fn alpha() {}\nfn auto_heal_check() {}\n").unwrap();
        let dir_str = dir.path().to_string_lossy().to_string();
        let sample_str = sample.to_string_lossy().to_string();

        // Exact reported bug: `{path, pattern}` sent directly without `tool` -> auto-infers `fs_search`
        // for both directory paths and single-file paths.
        let inferred_search = call_tool(
            "cockpit_execute",
            &json!({ "path": dir_str, "pattern": "auto_heal_check|missing_token" }),
            false,
        );
        assert!(
            inferred_search["isError"].is_null(),
            "inferred fs_search failed: {inferred_search}"
        );
        let search_txt = inferred_search["content"][0]["text"].as_str().unwrap();
        assert!(search_txt.contains("fs_search"), "expected fs_search: {search_txt}");
        assert!(search_txt.contains("auto_heal_check"), "missing hit: {search_txt}");

        let inferred_file_search = call_tool(
            "cockpit_execute",
            &json!({ "path": sample_str, "pattern": "auto_heal_check" }),
            false,
        );
        assert!(
            inferred_file_search["isError"].is_null(),
            "inferred single-file fs_search failed: {inferred_file_search}"
        );
        assert!(
            inferred_file_search["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("auto_heal_check")
        );

        // `{path, start_line, end_line}` without `tool` -> auto-infers `fs_read_range`.
        let inferred_read = call_tool(
            "cockpit_execute",
            &json!({ "path": sample_str, "start_line": 1, "end_line": 2 }),
            false,
        );
        assert!(
            inferred_read["isError"].is_null(),
            "inferred fs_read_range failed: {inferred_read}"
        );
        let read_txt = inferred_read["content"][0]["text"].as_str().unwrap();
        assert!(read_txt.contains("fs_read_range") && read_txt.contains("fn alpha()"));

        // `{tool: "fs_search", path, pattern}` without nested `args` wrapper -> preserves args.
        let unwrapped_with_tool = call_tool(
            "cockpit_execute",
            &json!({ "tool": "fs_search", "path": dir_str, "pattern": "fn alpha" }),
            false,
        );
        assert!(
            unwrapped_with_tool["isError"].is_null(),
            "unwrapped flat tool call failed: {unwrapped_with_tool}"
        );
        assert!(
            unwrapped_with_tool["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("fn alpha")
        );

        // Inside `ops`, `{tool: "fs_search", path, pattern}` without `args` also preserves args.
        let unwrapped_in_ops = call_tool(
            "cockpit_execute",
            &json!({ "ops": [{ "tool": "fs_search", "path": dir_str, "pattern": "fn alpha" }] }),
            false,
        );
        assert!(
            unwrapped_in_ops["isError"].is_null(),
            "unwrapped op inside ops failed: {unwrapped_in_ops}"
        );
        assert!(
            unwrapped_in_ops["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("fn alpha")
        );

        // Safety: mutating-looking payload without `tool` MUST NOT auto-execute; returns error with keys.
        let blocked_patch = call_tool(
            "cockpit_execute",
            &json!({ "path": sample_str, "target": "alpha", "replacement": "beta" }),
            false,
        );
        assert_eq!(blocked_patch["isError"], true);
        let err_msg = blocked_patch["content"][0]["text"].as_str().unwrap();
        assert!(err_msg.contains("Missing `tool` or `ops`"));
        assert!(err_msg.contains("Received keys: [path, replacement, target]"));
        assert!(std::fs::read_to_string(&sample).unwrap().contains("fn alpha()"));
    }

    #[test]
    fn codemode_execute_preserves_rust_code_json_arrays_multi_op_bodies_and_compact_single_header() {
        let dir = tempfile::tempdir().unwrap();
        let rust_file = dir.path().join("sample_mod.rs");
        let mut src = String::from("use std::collections::HashMap;\nuse tokio::sync::Mutex;\n");
        for i in 0..45 {
            src.push_str(&format!(
                "pub fn helper_{i}(x: usize) -> usize {{ std::hint::black_box(core::cmp::max(x, {i})) }}\n"
            ));
        }
        assert!(src.len() > 2_600);
        std::fs::write(&rust_file, &src).unwrap();
        let file_a = dir.path().join("a.txt");
        let file_b = dir.path().join("b.txt");
        std::fs::write(&file_a, "ALPHA_UNIQUE_BODY_111\n").unwrap();
        std::fs::write(&file_b, "BETA_UNIQUE_BODY_222\n").unwrap();

        // 1) Single flat `fs_read_range` must NOT run `cli_filter` (never strips `std::`/`core::`/`tokio::`)
        //    and must use the compact single-op header instead of repeating the 6-column TSV table.
        let read_res = call_tool(
            "cockpit_execute",
            &json!({
                "tool": "fs_read_range",
                "args": { "path": rust_file.to_string_lossy(), "start_line": 1, "end_line": 50, "force": true }
            }),
            false,
        );
        assert!(read_res["isError"].is_null(), "read failed: {read_res}");
        let read_txt = read_res["content"][0]["text"].as_str().unwrap();
        assert!(read_txt.starts_with("# fs_read_range (ok"), "expected compact header: {read_txt}");
        assert!(!read_txt.contains("idx\tid\ttool\tstatus"), "single flat op should omit TSV header");
        assert!(read_txt.contains("std::collections::HashMap"), "std:: line stripped!");
        assert!(read_txt.contains("tokio::sync::Mutex"), "tokio:: line stripped!");
        assert!(read_txt.contains("helper_40"), "default 8000 cap should cover 45-line file!");
        assert!(!read_txt.contains("frames internos omitidos"), "stacktrace folder corrupted Rust code!");

        // 2) `json_to_compact` must NOT wipe arrays > 6 items into `[N items]`.
        let obj = json!({
            "items": ["i1", "i2", "i3", "i4", "i5", "i6", "i7", "i8", "i9"],
            "ok": true
        })
        .to_string();
        let compact = compress_agent_response(&obj, "tsv", 4_000, None, 0);
        assert!(compact.contains("i1") && compact.contains("i9"), "array items wiped: {compact}");
        assert!(!compact.contains("[9 items]"), "array collapsed destructively: {compact}");

        // 3) Multi-op batch must preserve bodies of non-final ops (not drop ops[0..n-1]).
        let batch_res = call_tool(
            "cockpit_execute",
            &json!({
                "ops": [
                    { "tool": "fs_read_range", "args": { "path": file_a.to_string_lossy(), "start_line": 1, "end_line": 5, "force": true } },
                    { "tool": "fs_read_range", "args": { "path": file_b.to_string_lossy(), "start_line": 1, "end_line": 5, "force": true } }
                ]
            }),
            false,
        );
        assert!(batch_res["isError"].is_null(), "batch failed: {batch_res}");
        let batch_txt = batch_res["content"][0]["text"].as_str().unwrap();
        assert!(batch_txt.contains("ALPHA_UNIQUE_BODY_111"), "op #0 body was dropped: {batch_txt}");
        assert!(batch_txt.contains("BETA_UNIQUE_BODY_222"), "op #1 body was dropped: {batch_txt}");
    }
}
