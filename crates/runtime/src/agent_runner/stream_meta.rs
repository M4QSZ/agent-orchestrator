//! Detección de eventos terminales de turno y extracción de rutas multimedia en streams JSON.

use orchestrator_core::AgentKind;

/// Comprobación rápida sin parseo JSON para saber si una línea puede ser un evento terminal.
pub(super) fn line_may_be_terminal_result(kind: AgentKind, trimmed: &str) -> bool {
    if !trimmed.starts_with('{') {
        return false;
    }
    match kind {
        AgentKind::Antigravity | AgentKind::ClaudeCode => trimmed.contains("\"result\""),
        AgentKind::CodexCli => {
            trimmed.contains("\"turn.completed\"") || trimmed.contains("\"turn.failed\"")
        }
        AgentKind::OpenCode => false,
    }
}

/// Evalúa si un `serde_json::Value` ya parseado corresponde al evento terminal del turno.
pub(super) fn terminal_headless_result_ok_value(
    kind: AgentKind,
    value: &serde_json::Value,
) -> Option<bool> {
    match kind {
        AgentKind::Antigravity => {
            if value.get("event").and_then(|v| v.as_str()) == Some("result") {
                let res = value.get("result");
                let status = res
                    .and_then(|r| r.get("status"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if status.eq_ignore_ascii_case("running") {
                    return None;
                }
                let has_err = res
                    .and_then(|r| r.get("error"))
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.trim().is_empty());
                let is_err = status.eq_ignore_ascii_case("error") || has_err;
                return Some(!is_err);
            }
            if value.get("type").and_then(|v| v.as_str()) == Some("result") {
                let is_err = value
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                return Some(!is_err);
            }
            None
        }
        AgentKind::ClaudeCode => {
            if value.get("type").and_then(|v| v.as_str()) == Some("result") {
                let is_err = value
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                return Some(!is_err);
            }
            None
        }
        AgentKind::CodexCli => match value.get("type").and_then(|v| v.as_str()) {
            Some("turn.completed") => Some(true),
            Some("turn.failed") => Some(false),
            _ => None,
        },
        AgentKind::OpenCode => None,
    }
}

/// Devuelve `Some(ok)` cuando una línea `stream-json` corresponde al evento terminal del turno
/// (`agy` `event:"result"`, `claude` `type:"result"`, `codex` `turn.*`).
pub(super) fn terminal_headless_result_ok(kind: AgentKind, raw_line: &str) -> Option<bool> {
    let trimmed = raw_line.trim();
    if !line_may_be_terminal_result(kind, trimmed) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    terminal_headless_result_ok_value(kind, &value)
}

pub(crate) fn is_capture_media_path(path: &str) -> bool {
    let low = path.trim().to_ascii_lowercase();
    low.ends_with(".jpg")
        || low.ends_with(".jpeg")
        || low.ends_with(".png")
        || low.ends_with(".webp")
}

pub(super) fn is_internal_mcp_schema_path(path: &str) -> bool {
    let low = path.replace('\\', "/").to_ascii_lowercase();
    (low.contains("/.gemini/antigravity-cli/mcp/") || low.contains("/.gemini/antigravity/mcp/"))
        && low.ends_with(".json")
}

pub(super) fn extract_media_paths_from_text(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    if text.is_empty() {
        return found;
    }
    for raw_tok in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';' | '{' | '}'
            )
    }) {
        let stripped = crate::attachments::strip_file_uri(raw_tok);
        let cleaned = stripped.trim_end_matches(['.', ':']);
        if cleaned.is_empty() || cleaned.starts_with("http://") || cleaned.starts_with("https://") {
            continue;
        }
        if !is_capture_media_path(cleaned) {
            continue;
        }
        let norm = cleaned.replace('\\', "/");
        let norm = norm.strip_prefix("//?/").unwrap_or(&norm);
        let has_sep = norm.contains('/');
        let base_is_media = norm.to_ascii_lowercase().starts_with("media_");
        if (has_sep || base_is_media)
            && !found.iter().any(|p: &String| p.eq_ignore_ascii_case(norm))
        {
            found.push(norm.to_string());
        }
    }
    found
}

fn contains_media_ext_ascii(text: &str) -> bool {
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'.' {
            continue;
        }
        let rest = &bytes[i + 1..];
        if rest.len() >= 3
            && (rest[..3].eq_ignore_ascii_case(b"png") || rest[..3].eq_ignore_ascii_case(b"jpg"))
        {
            return true;
        }
        if rest.len() >= 4
            && (rest[..4].eq_ignore_ascii_case(b"jpeg") || rest[..4].eq_ignore_ascii_case(b"webp"))
        {
            return true;
        }
    }
    false
}

/// Comprobación rápida sin parseo JSON para saber si una línea puede contener rutas multimedia
/// en `/step_update/tool_info/...` o `/result/response`.
pub(super) fn line_may_have_media(trimmed: &str) -> bool {
    trimmed.starts_with('{')
        && (trimmed.contains("\"step_update\"") || trimmed.contains("\"result\""))
        && contains_media_ext_ascii(trimmed)
}

pub(super) fn extract_media_paths_from_stream_value(val: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut collect_str = |s: &str, cap: usize| {
        for p in extract_media_paths_from_text(s) {
            if out.len() >= cap {
                break;
            }
            if !out.iter().any(|e: &String| e.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
        }
    };
    let raw_tool = val
        .pointer("/step_update/tool_info/parameters/ToolName")
        .or_else(|| val.pointer("/step_update/tool_info/parameters/tool_name"))
        .or_else(|| val.pointer("/step_update/tool_name"))
        .or_else(|| val.pointer("/step_update/tool_info/name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_listing_tool = matches!(
        raw_tool.as_str(),
        "fs_tree"
            | "fs_search"
            | "fs_fast_context"
            | "list_dir"
            | "find_by_name"
            | "glob"
            | "grep"
            | "grep_search"
    );
    if !is_listing_tool
        && let Some(s) = val
            .pointer("/step_update/tool_info/output")
            .and_then(|v| v.as_str())
    {
        collect_str(s, 8);
    }
    if let Some(s) = val
        .pointer("/step_update/tool_info/parameters/Path")
        .and_then(|v| v.as_str())
    {
        collect_str(s, 8);
    }
    if let Some(s) = val
        .pointer("/step_update/tool_info/parameters/path")
        .and_then(|v| v.as_str())
    {
        collect_str(s, 8);
    }
    if let Some(s) = val.pointer("/result/response").and_then(|v| v.as_str()) {
        collect_str(s, 12);
    }
    out
}

#[allow(dead_code)]
pub(super) fn extract_media_paths_from_stream_line(raw_line: &str) -> Vec<String> {
    let trimmed = raw_line.trim();
    if !line_may_have_media(trimmed) {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return Vec::new();
    };
    extract_media_paths_from_stream_value(&val)
}
