//! 100% offline session efficiency auditor for local `transcript.jsonl` / CLI session logs
//! (Antigravity, Claude Code, Codex CLI). Reports Prompt Cache hit rates, cache-miss jumps
//! (>60s gaps or warm-to-cold reloads), LLM turns per 10 tool actions, tool output bytes,
//! `@spill:` ticket counts, and optional A/B (`before_since` vs `after_since`) comparisons.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct SessionAuditOptions {
    pub limit: usize,
    pub since_epoch_secs: Option<i64>,
    pub before_since_epoch_secs: Option<i64>,
    pub after_since_epoch_secs: Option<i64>,
    pub custom_roots: Option<Vec<PathBuf>>,
}

impl Default for SessionAuditOptions {
    fn default() -> Self {
        Self {
            limit: 10,
            since_epoch_secs: None,
            before_since_epoch_secs: None,
            after_since_epoch_secs: None,
            custom_roots: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMetrics {
    pub session_id: String,
    pub source: String,
    pub mtime_epoch_secs: i64,
    pub llm_turns: u64,
    pub tool_actions: u64,
    pub turns_per_10_actions: f64,
    pub total_input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_hit_ratio: f64,
    pub cache_miss_jumps: u64,
    pub tool_output_bytes: u64,
    pub est_tool_tokens: u64,
    pub spill_count: u64,
    pub corrupt_lines: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AggregateMetrics {
    pub sessions: usize,
    pub llm_turns: u64,
    pub tool_actions: u64,
    pub turns_per_10_actions: f64,
    pub total_input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_hit_ratio: f64,
    pub cache_miss_jumps: u64,
    pub tool_output_bytes: u64,
    pub est_tool_tokens: u64,
    pub spill_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbComparison {
    pub before: AggregateMetrics,
    pub after: AggregateMetrics,
    pub cache_hit_delta: f64,
    pub turns_per_10_delta: f64,
    pub tool_bytes_delta: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionAuditReport {
    pub summary: AggregateMetrics,
    pub sessions: Vec<SessionMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ab_comparison: Option<AbComparison>,
}

/// Parses an ISO-8601 timestamp or Unix epoch seconds string into epoch seconds.
pub fn parse_timestamp_secs(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(n) = trimmed.parse::<i64>() {
        // Accept millisecond epochs automatically.
        return Some(if n > 10_000_000_000 { n / 1000 } else { n });
    }
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|dt| dt.timestamp())
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|dt| dt.and_utc().timestamp())
        })
}

pub fn audit_local_sessions(opts: &SessionAuditOptions) -> SessionAuditReport {
    let limit = opts.limit.clamp(1, 100);
    let mut files = discover_session_files(opts.custom_roots.as_deref());
    files.sort_by(|a, b| b.mtime_secs.cmp(&a.mtime_secs));

    let mut all_parsed: Vec<SessionMetrics> = Vec::new();
    let max_scan = if opts.before_since_epoch_secs.is_some() || opts.after_since_epoch_secs.is_some()
    {
        (limit * 4).clamp(limit, 200)
    } else {
        limit
    };

    for cand in files {
        if let Some(since) = opts.since_epoch_secs
            && cand.mtime_secs < since
        {
            continue;
        }
        if let Some(metrics) = parse_transcript_file(&cand.path, &cand.source, cand.mtime_secs) {
            all_parsed.push(metrics);
            if all_parsed.len() >= max_scan {
                break;
            }
        }
    }

    let ab_comparison = match (opts.before_since_epoch_secs, opts.after_since_epoch_secs) {
        (Some(before_cut), Some(after_cut)) => {
            let before_slice: Vec<&SessionMetrics> = all_parsed
                .iter()
                .filter(|s| s.mtime_epoch_secs < before_cut)
                .collect();
            let after_slice: Vec<&SessionMetrics> = all_parsed
                .iter()
                .filter(|s| s.mtime_epoch_secs >= after_cut)
                .collect();
            let before = aggregate(&before_slice);
            let after = aggregate(&after_slice);
            Some(AbComparison {
                cache_hit_delta: after.cache_hit_ratio - before.cache_hit_ratio,
                turns_per_10_delta: after.turns_per_10_actions - before.turns_per_10_actions,
                tool_bytes_delta: after.tool_output_bytes as i64 - before.tool_output_bytes as i64,
                before,
                after,
            })
        }
        (None, Some(split)) | (Some(split), None) => {
            let before_slice: Vec<&SessionMetrics> = all_parsed
                .iter()
                .filter(|s| s.mtime_epoch_secs < split)
                .collect();
            let after_slice: Vec<&SessionMetrics> = all_parsed
                .iter()
                .filter(|s| s.mtime_epoch_secs >= split)
                .collect();
            let before = aggregate(&before_slice);
            let after = aggregate(&after_slice);
            Some(AbComparison {
                cache_hit_delta: after.cache_hit_ratio - before.cache_hit_ratio,
                turns_per_10_delta: after.turns_per_10_actions - before.turns_per_10_actions,
                tool_bytes_delta: after.tool_output_bytes as i64 - before.tool_output_bytes as i64,
                before,
                after,
            })
        }
        (None, None) => None,
    };

    all_parsed.truncate(limit);
    let refs: Vec<&SessionMetrics> = all_parsed.iter().collect();
    let summary = aggregate(&refs);

    SessionAuditReport {
        summary,
        sessions: all_parsed,
        ab_comparison,
    }
}

pub fn format_audit_report_tsv(report: &SessionAuditReport) -> String {
    let s = &report.summary;
    let mut out = format!(
        "summary\tsessions={}\tturns={}\tactions={}\tturns_per_10={:.2}\tcache_hit={:.1}%\tmiss_jumps={}\ttool_kb={:.1}\test_tool_toks={}\tspills={}\n",
        s.sessions,
        s.llm_turns,
        s.tool_actions,
        s.turns_per_10_actions,
        s.cache_hit_ratio * 100.0,
        s.cache_miss_jumps,
        s.tool_output_bytes as f64 / 1024.0,
        s.est_tool_tokens,
        s.spill_count,
    );
    if let Some(ab) = &report.ab_comparison {
        out.push_str(&format!(
            "ab_delta\tbefore_n={}\tafter_n={}\tcache_hit_delta={:+.1}pp\tturns_per_10_delta={:+.2}\ttool_kb_delta={:+.1}\n",
            ab.before.sessions,
            ab.after.sessions,
            ab.cache_hit_delta * 100.0,
            ab.turns_per_10_delta,
            ab.tool_bytes_delta as f64 / 1024.0,
        ));
    }
    out.push_str(
        "source\tsession_id\tturns\tactions\tturns/10\tcache_hit%\tmiss_jumps\ttool_kb\tspills\n",
    );
    for row in &report.sessions {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{:.2}\t{:.1}%\t{}\t{:.1}\t{}\n",
            row.source,
            row.session_id,
            row.llm_turns,
            row.tool_actions,
            row.turns_per_10_actions,
            row.cache_hit_ratio * 100.0,
            row.cache_miss_jumps,
            row.tool_output_bytes as f64 / 1024.0,
            row.spill_count,
        ));
    }
    out.trim_end().to_string()
}

struct DiscoveredFile {
    path: PathBuf,
    source: String,
    mtime_secs: i64,
}

fn discover_session_files(custom_roots: Option<&[PathBuf]>) -> Vec<DiscoveredFile> {
    let mut found = Vec::new();
    if let Some(roots) = custom_roots {
        for root in roots {
            collect_jsonl_recursive(root, "custom", 4, &mut found);
        }
        return found;
    }

    let Some(home) = home_dir() else {
        return found;
    };

    let agy_cli_brain = home.join(".gemini").join("antigravity-cli").join("brain");
    collect_agy_brain_transcripts(&agy_cli_brain, &mut found);

    let agy_brain = home.join(".gemini").join("antigravity").join("brain");
    collect_agy_brain_transcripts(&agy_brain, &mut found);

    let claude_projects = home.join(".claude").join("projects");
    collect_jsonl_recursive(&claude_projects, "claude", 2, &mut found);

    let codex_sessions = home.join(".codex").join("sessions");
    collect_jsonl_recursive(&codex_sessions, "codex", 4, &mut found);

    found
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn collect_agy_brain_transcripts(brain_dir: &Path, out: &mut Vec<DiscoveredFile>) {
    let Ok(rd) = fs::read_dir(brain_dir) else {
        return;
    };
    for entry in rd.flatten().take(400) {
        let p = entry.path();
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let log = p.join(".system_generated").join("logs").join("transcript.jsonl");
        if log.is_file() {
            out.push(DiscoveredFile {
                mtime_secs: file_mtime_secs(&log),
                path: log,
                source: "agy".into(),
            });
        }
    }
}

fn collect_jsonl_recursive(
    dir: &Path,
    source: &str,
    max_depth: usize,
    out: &mut Vec<DiscoveredFile>,
) {
    if !dir.is_dir() || max_depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten().take(400) {
        let p = entry.path();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            collect_jsonl_recursive(&p, source, max_depth - 1, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("jsonl")
            && !entry
                .file_name()
                .to_string_lossy()
                .ends_with("_full.jsonl")
        {
            out.push(DiscoveredFile {
                mtime_secs: file_mtime_secs(&p),
                path: p,
                source: source.into(),
            });
        }
    }
}

fn file_mtime_secs(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        })
}

pub fn parse_transcript_file(
    path: &Path,
    source: &str,
    mtime_epoch_secs: i64,
) -> Option<SessionMetrics> {
    let file = fs::File::open(path).ok()?;
    let session_id = infer_session_id(path);
    const MAX_FILE_READ_BYTES: usize = 4 * 1024 * 1024;
    const MAX_LINE_BYTES: usize = 128 * 1024;

    let mut reader = BufReader::new(file);
    let mut buf = String::new();
    let mut read_bytes = 0usize;
    let mut collected = String::new();
    while read_bytes < MAX_FILE_READ_BYTES {
        buf.clear();
        let n = reader.read_line(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        read_bytes += n;
        if buf.len() > MAX_LINE_BYTES {
            // Skip oversized base64/media lines cleanly without full JSON DOM allocation.
            continue;
        }
        collected.push_str(&buf);
    }
    Some(parse_transcript_str(
        &collected,
        session_id,
        source.to_string(),
        mtime_epoch_secs,
    ))
}

fn infer_session_id(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("session");
    if stem == "transcript" {
        for anc in path.ancestors().skip(1) {
            if let Some(name) = anc.file_name().and_then(|n| n.to_str())
                && name != "logs"
                && name != ".system_generated"
            {
                return name.chars().take(16).collect();
            }
        }
    }
    stem.chars().take(24).collect()
}

pub fn parse_transcript_str(
    raw: &str,
    session_id: String,
    source: String,
    mtime_epoch_secs: i64,
) -> SessionMetrics {
    let mut llm_turns = 0u64;
    let mut tool_actions = 0u64;
    let mut total_input_tokens = 0u64;
    let mut cache_read_tokens = 0u64;
    let mut cache_miss_jumps = 0u64;
    let mut tool_output_bytes = 0u64;
    let mut spill_count = 0u64;
    let mut corrupt_lines = 0u64;

    let mut prev_ts: Option<i64> = None;
    let mut had_warm_cache = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            corrupt_lines += 1;
            continue;
        };

        let ts = extract_event_ts(&val);
        if let (Some(prev), Some(cur)) = (prev_ts, ts)
            && cur - prev > 60
        {
            cache_miss_jumps += 1;
        }
        if ts.is_some() {
            prev_ts = ts;
        }

        let (turns_inc, actions_inc, bytes_inc, spills_inc) = inspect_event_counts(&val);
        llm_turns += turns_inc;
        tool_actions += actions_inc;
        tool_output_bytes += bytes_inc;
        spill_count += spills_inc;

        if let Some((input_toks, cached_toks)) = extract_usage_tokens(&val) {
            total_input_tokens += input_toks;
            cache_read_tokens += cached_toks;
            if input_toks > 0 {
                let ratio = cached_toks as f64 / input_toks as f64;
                if had_warm_cache && ratio < 0.15 && input_toks >= 1000 {
                    cache_miss_jumps += 1;
                }
                if ratio >= 0.40 {
                    had_warm_cache = true;
                }
            }
        }
    }

    let turns_per_10_actions = if tool_actions > 0 {
        (llm_turns as f64 * 10.0) / tool_actions as f64
    } else {
        0.0
    };
    let cache_hit_ratio = if total_input_tokens > 0 {
        (cache_read_tokens as f64 / total_input_tokens as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };

    SessionMetrics {
        session_id,
        source,
        mtime_epoch_secs,
        llm_turns,
        tool_actions,
        turns_per_10_actions,
        total_input_tokens,
        cache_read_tokens,
        cache_hit_ratio,
        cache_miss_jumps,
        tool_output_bytes,
        est_tool_tokens: tool_output_bytes / 4,
        spill_count,
        corrupt_lines,
    }
}

fn extract_event_ts(val: &Value) -> Option<i64> {
    for key in ["timestamp", "ts", "created_at", "time"] {
        if let Some(v) = val.get(key) {
            if let Some(s) = v.as_str()
                && let Some(parsed) = parse_timestamp_secs(s)
            {
                return Some(parsed);
            }
            if let Some(n) = v.as_i64() {
                return Some(if n > 10_000_000_000 { n / 1000 } else { n });
            }
        }
    }
    None
}

fn inspect_event_counts(val: &Value) -> (u64, u64, u64, u64) {
    let mut turns = 0u64;
    let mut actions = 0u64;
    let mut tool_bytes = 0u64;
    let mut spills = 0u64;

    let kind = val
        .get("type")
        .or_else(|| val.get("step_type"))
        .or_else(|| val.get("role"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    if matches!(kind.as_str(), "assistant" | "model" | "turn" | "llm_turn" | "response") {
        turns += 1;
    }

    // Claude / generic message.content array with tool_use & tool_result blocks.
    if let Some(content) = val
        .pointer("/message/content")
        .or_else(|| val.get("content"))
        .and_then(Value::as_array)
    {
        let mut saw_assistant_block = false;
        for blk in content {
            let btype = blk.get("type").and_then(Value::as_str).unwrap_or("");
            match btype {
                "tool_use" | "function_call" => {
                    actions += 1;
                    saw_assistant_block = true;
                }
                "tool_result" | "function_response" => {
                    let s = value_text_len_and_spills(blk.get("content").unwrap_or(blk));
                    tool_bytes += s.0;
                    spills += s.1;
                }
                "text" | "thinking" => {
                    saw_assistant_block = true;
                }
                _ => {}
            }
        }
        if turns == 0 && saw_assistant_block && val.pointer("/message/role").and_then(Value::as_str) == Some("assistant") {
            turns += 1;
        }
    }

    // AGY / Codex flat tool event lines.
    if matches!(
        kind.as_str(),
        "tool" | "tool_call" | "tool_use" | "function_call" | "item.completed"
    ) || val.get("tool_name").is_some()
    {
        if actions == 0 {
            actions += 1;
        }
        for out_key in ["tool_output", "output", "result", "response"] {
            if let Some(ov) = val.get(out_key) {
                let (b, sp) = value_text_len_and_spills(ov);
                tool_bytes += b;
                spills += sp;
            }
        }
    } else if matches!(kind.as_str(), "tool_result" | "function_call_output") {
        let (b, sp) = value_text_len_and_spills(
            val.get("output")
                .or_else(|| val.get("result"))
                .or_else(|| val.get("content"))
                .unwrap_or(val),
        );
        tool_bytes += b;
        spills += sp;
    }

    (turns, actions, tool_bytes, spills)
}

fn value_text_len_and_spills(v: &Value) -> (u64, u64) {
    if let Some(s) = v.as_str() {
        return (s.len() as u64, s.matches("@spill:").count() as u64);
    }
    let rendered = v.to_string();
    (
        rendered.len() as u64,
        rendered.matches("@spill:").count() as u64,
    )
}

fn extract_usage_tokens(val: &Value) -> Option<(u64, u64)> {
    let usage = val
        .get("usage")
        .or_else(|| val.pointer("/message/usage"))
        .or_else(|| val.pointer("/response/usage"))
        .or_else(|| val.get("usageMetadata"))
        .or_else(|| val.pointer("/info/last_token_usage"))?;

    let uncached = usage
        .get("input_tokens")
        .or_else(|| usage.get("prompt_tokens"))
        .or_else(|| usage.get("promptTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_read = usage
        .get("cache_read_input_tokens")
        .or_else(|| usage.get("cached_input_tokens"))
        .or_else(|| usage.get("cachedContentTokenCount"))
        .or_else(|| usage.pointer("/input_tokens_details/cached_tokens"))
        .or_else(|| usage.pointer("/prompt_tokens_details/cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_write = usage
        .get("cache_creation_input_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    // Claude reports `input_tokens` excluding `cache_read_input_tokens`;
    // OpenAI/Gemini report `input_tokens` / `promptTokenCount` inclusive of cached tokens.
    let total_input = if usage.get("cache_read_input_tokens").is_some() {
        uncached + cache_read + cache_write
    } else {
        uncached.max(cache_read)
    };

    if total_input == 0 && cache_read == 0 {
        None
    } else {
        Some((total_input, cache_read))
    }
}

fn aggregate(items: &[&SessionMetrics]) -> AggregateMetrics {
    let mut agg = AggregateMetrics {
        sessions: items.len(),
        ..Default::default()
    };
    for m in items {
        agg.llm_turns += m.llm_turns;
        agg.tool_actions += m.tool_actions;
        agg.total_input_tokens += m.total_input_tokens;
        agg.cache_read_tokens += m.cache_read_tokens;
        agg.cache_miss_jumps += m.cache_miss_jumps;
        agg.tool_output_bytes += m.tool_output_bytes;
        agg.spill_count += m.spill_count;
    }
    agg.est_tool_tokens = agg.tool_output_bytes / 4;
    agg.turns_per_10_actions = if agg.tool_actions > 0 {
        (agg.llm_turns as f64 * 10.0) / agg.tool_actions as f64
    } else {
        0.0
    };
    agg.cache_hit_ratio = if agg.total_input_tokens > 0 {
        (agg.cache_read_tokens as f64 / agg.total_input_tokens as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    agg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cache_hit_turns_per_10_actions_spills_and_corrupt_lines() {
        let fixture = r#"
{"type":"assistant","timestamp":"2026-12-20T10:00:00Z","message":{"role":"assistant","usage":{"input_tokens":1000,"cache_read_input_tokens":9000},"content":[{"type":"tool_use","name":"fs_read"},{"type":"tool_use","name":"fs_search"}]}}
{corrupt json line here
{"type":"tool_result","timestamp":"2026-12-20T10:00:05Z","output":"some payload with @spill:s12345678 and @spill:s87654321"}
{"type":"assistant","timestamp":"2026-12-20T10:02:30Z","message":{"role":"assistant","usage":{"input_tokens":5000,"cache_read_input_tokens":0},"content":[{"type":"tool_use","name":"fs_patch"},{"type":"tool_use","name":"cockpit_run_checks"}]}}
"#;

        let metrics = parse_transcript_str(fixture, "sess-1".into(), "claude".into(), 1_797_760_000);
        assert_eq!(metrics.llm_turns, 2);
        assert_eq!(metrics.tool_actions, 4);
        assert!((metrics.turns_per_10_actions - 5.0).abs() < 0.01);
        assert_eq!(metrics.total_input_tokens, 15_000);
        assert_eq!(metrics.cache_read_tokens, 9_000);
        assert!((metrics.cache_hit_ratio - 0.6).abs() < 0.001);
        // 1 jump from >60s timestamp gap + 1 jump from warm->cold cache drop.
        assert_eq!(metrics.cache_miss_jumps, 2);
        assert_eq!(metrics.spill_count, 2);
        assert!(metrics.tool_output_bytes > 40);
        assert_eq!(metrics.corrupt_lines, 1);
    }

    #[test]
    fn audits_directory_with_ab_comparison_and_tsv_output() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_session_audit_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("s1.jsonl");
        fs::write(
            &f1,
            r#"{"type":"assistant","usage":{"prompt_tokens":10000,"cached_input_tokens":8000}}
{"step_type":"tool","tool_name":"fs_read_range","output":"ok"}"#,
        )
        .unwrap();

        let report = audit_local_sessions(&SessionAuditOptions {
            limit: 5,
            custom_roots: Some(vec![dir.clone()]),
            ..Default::default()
        });
        assert_eq!(report.summary.sessions, 1);
        assert!((report.summary.cache_hit_ratio - 0.8).abs() < 0.001);

        let tsv = format_audit_report_tsv(&report);
        assert!(tsv.contains("summary\tsessions=1"));
        assert!(tsv.contains("80.0%"));

        let _ = fs::remove_dir_all(&dir);
    }
}
