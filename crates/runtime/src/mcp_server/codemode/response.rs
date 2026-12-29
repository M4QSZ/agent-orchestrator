use super::*;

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

pub(super) fn default_max_chars_for_tool(tool: &str) -> usize {
    if matches!(tool, "cockpit_search" | "cockpit_tool_search") {
        16_000
    } else if is_cli_filterable_tool(tool) {
        3_200
    } else {
        8_000
    }
}

/// Compresión tipo "Cloudflare Markdown for Agents" para respuestas extensas (JSON/HTML/logs).
#[cfg(test)]
pub(in crate::mcp_server) fn compress_agent_response(
    raw: &str,
    format: &str,
    max_chars: usize,
    limit: Option<usize>,
    offset: usize,
) -> String {
    compress_agent_response_for_tool("", raw, format, max_chars, limit, offset)
}

pub(super) fn compress_agent_response_for_tool(
    tool: &str,
    raw: &str,
    format: &str,
    max_chars: usize,
    limit: Option<usize>,
    offset: usize,
) -> String {
    let trimmed = raw.trim();
    let preserve_schema = matches!(tool, "cockpit_search" | "cockpit_tool_search");
    let converted = if preserve_schema {
        trimmed.to_string()
    } else if (trimmed.starts_with('{') || trimmed.starts_with('['))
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

pub(super) fn apply_result_projection(raw: &str, args: &Value) -> String {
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
