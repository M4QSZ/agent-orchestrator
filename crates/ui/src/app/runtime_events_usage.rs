//! Manejadores de eventos de actividad de herramientas y contabilización de tokens/cuotas.

use super::*;

const MAX_UNWRAPPED_OPS: usize = 16;
pub(in crate::app) const MAX_TELEMETRY_EVENTS_IN_RAM: usize = 500;
pub(in crate::app) const MAX_USAGE_EVENTS_IN_RAM: usize = 5_000;
const USAGE_STATS_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(3);

enum UsageBgWrite {
    Telemetry(Vec<orchestrator_runtime::telemetry::TelemetryEvent>),
    UsageEvent(accounts::UsageEvent),
    UsageStats(HashMap<String, accounts::PersistedModelUsage>),
}

fn usage_bg_writer_tx() -> &'static std::sync::mpsc::Sender<UsageBgWrite> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<UsageBgWrite>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<UsageBgWrite>();
        let _ = std::thread::Builder::new()
            .name("cockpit-usage-writer".into())
            .spawn(move || usage_bg_writer_loop(rx));
        tx
    })
}

fn usage_bg_writer_loop(rx: std::sync::mpsc::Receiver<UsageBgWrite>) {
    let mut pending_stats: Option<HashMap<String, accounts::PersistedModelUsage>> = None;
    let mut stats_deadline: Option<std::time::Instant> = None;

    let flush_stats = |pending: &mut Option<HashMap<String, accounts::PersistedModelUsage>>,
                       deadline: &mut Option<std::time::Instant>| {
        if let Some(snap) = pending.take() {
            accounts::save_usage_stats(&snap);
        }
        *deadline = None;
    };

    loop {
        let msg = if let Some(deadline) = stats_deadline {
            let wait = deadline.saturating_duration_since(std::time::Instant::now());
            if wait.is_zero() {
                flush_stats(&mut pending_stats, &mut stats_deadline);
                continue;
            }
            match rx.recv_timeout(wait) {
                Ok(m) => m,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    flush_stats(&mut pending_stats, &mut stats_deadline);
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    flush_stats(&mut pending_stats, &mut stats_deadline);
                    break;
                }
            }
        } else {
            // Park with 0% CPU when no debounced stats snapshot is pending.
            match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            }
        };

        match msg {
            UsageBgWrite::Telemetry(evs) => {
                for ev in &evs {
                    orchestrator_runtime::telemetry::append_event(ev);
                }
            }
            UsageBgWrite::UsageEvent(ev) => {
                accounts::append_usage_event(&ev);
                // Flush any debounced stats snapshot at turn completion so disk stays consistent.
                if pending_stats.is_some() {
                    flush_stats(&mut pending_stats, &mut stats_deadline);
                }
            }
            UsageBgWrite::UsageStats(snap) => {
                pending_stats = Some(snap);
                if stats_deadline.is_none() {
                    stats_deadline = Some(std::time::Instant::now() + USAGE_STATS_DEBOUNCE);
                }
            }
        }
    }
}

fn enqueue_usage_bg_write(msg: UsageBgWrite) {
    let _ = usage_bg_writer_tx().send(msg);
}

fn bare_tool_name(name: &str) -> &str {
    let trimmed = name.trim();
    let after_slash = trimmed.rsplit('/').next().unwrap_or(trimmed);
    after_slash.rsplit("__").next().unwrap_or(after_slash)
}

fn is_codemode_wrapper_name(name: &str) -> bool {
    let bare = bare_tool_name(name).to_ascii_lowercase();
    matches!(bare.as_str(), "cockpit_execute" | "cockpit_batch")
        || bare.ends_with("_cockpit_execute")
        || bare.ends_with("_cockpit_batch")
}

fn is_codemode_wrapper_event(tool_name: &str, summary: &str) -> bool {
    if is_codemode_wrapper_name(tool_name) {
        return true;
    }
    let bare = bare_tool_name(tool_name).to_ascii_lowercase();
    if matches!(bare.as_str(), "cockpit" | "call_mcp_tool") {
        let low = summary.to_ascii_lowercase();
        return low.contains("cockpit_execute") || low.contains("cockpit_batch");
    }
    false
}

fn summarize_inner_op_args(args: Option<&serde_json::Value>) -> String {
    let Some(obj) = args.and_then(serde_json::Value::as_object) else {
        return String::new();
    };
    for key in [
        "path",
        "file_path",
        "filePath",
        "Path",
        "AbsolutePath",
        "TargetFile",
        "DirectoryPath",
        "SearchDirectory",
        "file",
        "root",
        "cwd",
    ] {
        if let Some(val) = obj.get(key).and_then(serde_json::Value::as_str)
            && !val.trim().is_empty()
        {
            return val.trim().chars().take(120).collect();
        }
    }
    for key in ["paths", "files"] {
        if let Some(arr) = obj.get(key).and_then(serde_json::Value::as_array) {
            let names: Vec<String> = arr
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(short_file_label)
                .filter(|s| !s.is_empty())
                .take(3)
                .collect();
            if !names.is_empty() {
                let mut joined = names.join(", ");
                if arr.len() > 3 {
                    joined.push_str(&format!(" (+{})", arr.len() - 3));
                }
                return joined;
            }
        }
    }
    if let Some(arr) = obj.get("symbols").and_then(serde_json::Value::as_array) {
        let syms: Vec<&str> = arr
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(4)
            .collect();
        if !syms.is_empty() {
            let mut joined = syms.join(", ");
            if arr.len() > 4 {
                joined.push_str(&format!(" (+{})", arr.len() - 4));
            }
            return joined;
        }
    }
    for key in [
        "toolSummary",
        "command",
        "CommandLine",
        "Command",
        "query",
        "Query",
        "symbol",
        "pattern",
        "title",
        "action",
        "Action",
        "url",
        "skill",
        "name",
        "description",
        "Description",
        "task",
        "prompt",
        "id",
    ] {
        if let Some(val) = obj.get(key).and_then(serde_json::Value::as_str)
            && !val.trim().is_empty()
        {
            let line = val.trim().lines().next().unwrap_or(val.trim());
            let clipped: String = line.chars().take(72).collect();
            if key.eq_ignore_ascii_case("action")
                && let Some(extra) = obj
                    .get("id")
                    .or_else(|| obj.get("title"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                let extra_clipped: String = extra.chars().take(48).collect();
                return format!("{clipped} · {extra_clipped}");
            }
            return clipped;
        }
    }
    String::new()
}

fn push_inner_op(out: &mut Vec<(String, String)>, tool: &str, detail: String) {
    if out.len() >= MAX_UNWRAPPED_OPS {
        return;
    }
    let clean = tool.trim();
    if clean.is_empty() || is_codemode_wrapper_name(clean) {
        return;
    }
    out.push((clean.to_string(), detail));
}

fn extract_ops_from_json_value(val: &serde_json::Value, out: &mut Vec<(String, String)>) {
    if out.len() >= MAX_UNWRAPPED_OPS {
        return;
    }
    match val {
        serde_json::Value::Array(arr) => {
            for item in arr {
                extract_ops_from_json_value(item, out);
            }
        }
        serde_json::Value::Object(obj) => {
            if let Some(args_val) = obj.get("Arguments").or_else(|| obj.get("arguments")) {
                match args_val {
                    serde_json::Value::String(s) => {
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(s) {
                            extract_ops_from_json_value(&parsed, out);
                            if !out.is_empty() {
                                return;
                            }
                        }
                    }
                    other => {
                        extract_ops_from_json_value(other, out);
                        if !out.is_empty() {
                            return;
                        }
                    }
                }
            }
            for key in ["ops", "steps"] {
                if let Some(arr) = obj.get(key).and_then(serde_json::Value::as_array) {
                    for item in arr {
                        if let Some(item_obj) = item.as_object()
                            && let Some(t) = item_obj.get("tool").and_then(serde_json::Value::as_str)
                        {
                            let detail = summarize_inner_op_args(
                                item_obj.get("args").or(Some(item)),
                            );
                            push_inner_op(out, t, detail);
                        }
                    }
                    if !out.is_empty() {
                        return;
                    }
                }
            }
            if let Some(ops_str) = obj.get("ops_json").and_then(serde_json::Value::as_str)
                && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(ops_str)
            {
                extract_ops_from_json_value(&parsed, out);
                if !out.is_empty() {
                    return;
                }
            }
            if let Some(t) = obj.get("tool").and_then(serde_json::Value::as_str) {
                let detail = summarize_inner_op_args(obj.get("args").or(Some(val)));
                push_inner_op(out, t, detail);
            }
        }
        _ => {}
    }
}

fn extract_json_string_after(slice: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = slice.find(&needle)?;
    let rest = slice[pos + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(match ch {
                'n' => ' ',
                'r' => ' ',
                't' => ' ',
                other => other,
            });
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            break;
        }
        out.push(ch);
        if out.chars().count() >= 120 {
            break;
        }
    }
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn extract_ops_from_truncated_json(raw: &str, out: &mut Vec<(String, String)>) {
    let needle = "\"tool\"";
    let mut cursor = 0usize;
    while cursor < raw.len() && out.len() < MAX_UNWRAPPED_OPS {
        let Some(rel) = raw[cursor..].find(needle) else {
            break;
        };
        let start = cursor + rel;
        let next_start = raw[start + needle.len()..]
            .find(needle)
            .map(|r| start + needle.len() + r)
            .unwrap_or(raw.len());
        let chunk = &raw[start..next_start];
        if let Some(tool) = extract_json_string_after(chunk, "tool") {
            let detail = [
                "path",
                "file_path",
                "filePath",
                "command",
                "query",
                "symbol",
                "pattern",
                "action",
                "title",
                "id",
            ]
            .into_iter()
            .find_map(|k| extract_json_string_after(chunk, k))
            .unwrap_or_default();
            push_inner_op(out, &tool, detail);
        }
        cursor = next_start;
    }
}

fn looks_like_tool_ident(tok: &str) -> bool {
    let t = tok.trim();
    if t.is_empty() || is_codemode_wrapper_name(t) {
        return false;
    }
    let mut chars = t.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return false;
    }
    t.contains('_')
        || matches!(
            t.to_ascii_lowercase().as_str(),
            "cluster" | "shell" | "read" | "edit" | "write"
        )
}

fn split_text_op_segment(seg: &str) -> Option<(String, String)> {
    let s = seg.trim();
    if s.is_empty() {
        return None;
    }
    if let Some((head, rest)) = s.split_once('(') {
        let tool = head.trim();
        if looks_like_tool_ident(tool) {
            let detail = rest.trim_end_matches(')').trim().to_string();
            return Some((tool.to_string(), detail));
        }
    }
    for sep in [" · ", ": "] {
        if let Some((head, rest)) = s.split_once(sep) {
            let tool = head.trim();
            if looks_like_tool_ident(tool) {
                return Some((tool.to_string(), rest.trim().to_string()));
            }
        }
    }
    let mut parts = s.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or("").trim();
    if looks_like_tool_ident(head) {
        let detail = parts.next().unwrap_or("").trim().to_string();
        return Some((head.to_string(), detail));
    }
    None
}

fn extract_ops_from_text_summary(summary: &str, out: &mut Vec<(String, String)>) {
    let mut rest = summary.trim();
    loop {
        let low = rest.to_ascii_lowercase();
        let mut stripped = None;
        for prefix in [
            "cockpit/cockpit_execute",
            "mcp__cockpit__cockpit_execute",
            "mcp_cockpit_cockpit_execute",
            "cockpit_cockpit_execute",
            "cockpit_execute",
            "cockpit/cockpit_batch",
            "mcp__cockpit__cockpit_batch",
            "cockpit_batch",
        ] {
            if low.starts_with(prefix) {
                stripped = Some(&rest[prefix.len()..]);
                break;
            }
        }
        let Some(next) = stripped else {
            break;
        };
        rest = next.trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ':' | '·' | '-' | '/')
        });
    }
    if rest.is_empty() || rest.to_ascii_lowercase().starts_with("using ") {
        return;
    }
    for delim in ["; ", ", "] {
        if rest.contains(delim) {
            let parsed: Vec<(String, String)> = rest
                .split(delim)
                .filter_map(split_text_op_segment)
                .collect();
            let total_parts = rest.split(delim).filter(|p| !p.trim().is_empty()).count();
            if parsed.len() == total_parts && !parsed.is_empty() {
                for (t, d) in parsed {
                    push_inner_op(out, &t, d);
                }
                return;
            }
        }
    }
    if let Some((t, d)) = split_text_op_segment(rest) {
        push_inner_op(out, &t, d);
    }
}

/// Unwraps `cockpit_execute` (flat `{tool, args}` / `ops` / `ops_json`) and `cockpit_batch`
/// into real inner `(tool_name, path_or_detail)` rows for live UI tool activity and triggers.
/// Returns an empty `Vec` when the event is not a Code Mode wrapper or carries no inner ops.
pub(in crate::app) fn unwrap_codemode_tool_activity(
    tool_name: &str,
    summary: &str,
) -> Vec<(String, String)> {
    if !is_codemode_wrapper_event(tool_name, summary) {
        return Vec::new();
    }
    let trimmed = summary.trim();
    let json_slice = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        Some(trimmed)
    } else {
        trimmed.find(['{', '[']).map(|idx| &trimmed[idx..])
    };
    let mut out = Vec::new();
    if let Some(js) = json_slice {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(js) {
            extract_ops_from_json_value(&val, &mut out);
            if !out.is_empty() {
                return out;
            }
        }
        extract_ops_from_truncated_json(js, &mut out);
        if !out.is_empty() {
            return out;
        }
    }
    extract_ops_from_text_summary(trimmed, &mut out);
    out
}

fn accumulate_usage(total: &mut accounts::UsageEvent, next: &accounts::UsageEvent) {
    total.input = total.input.saturating_add(next.input);
    total.output = total.output.saturating_add(next.output);
    total.thinking = total.thinking.saturating_add(next.thinking);
    total.cache = total.cache.saturating_add(next.cache);
    total.api_cost_usd += next.api_cost_usd;
    total.latency_ms = total.latency_ms.max(next.latency_ms);
    total.task_category = next.task_category.clone();
}

impl AgentCockpitApp {
    pub(in crate::app) fn finish_usage(&mut self, id: AgentId, succeeded: bool) {
        let Some(mut ev) = self.pending_usage.remove(&id) else { return };
        ev.succeeded = succeeded;
        ev.ts_utc = chrono::Utc::now().timestamp();
        if let Some(start) = self.turn_started_at.get(&id) {
            ev.latency_ms = start.elapsed().as_millis() as u64;
        }
        self.usage_events.push(ev.clone());
        if self.usage_events.len() > MAX_USAGE_EVENTS_IN_RAM {
            let excess = self.usage_events.len() - MAX_USAGE_EVENTS_IN_RAM;
            self.usage_events.drain(..excess);
        }
        enqueue_usage_bg_write(UsageBgWrite::UsageEvent(ev));
    }

    pub(in crate::app) fn handle_tool_activity_event(
        &mut self,
        agent_id: AgentId,
        tool_name: String,
        summary: String,
        cx: &mut Context<Self>,
    ) -> bool {
                let unwrapped_ops = unwrap_codemode_tool_activity(&tool_name, &summary);
                let was_unwrapped = !unwrapped_ops.is_empty();
                let display_ops: Vec<(String, String)> = if was_unwrapped {
                    unwrapped_ops
                } else {
                    vec![(tool_name.clone(), summary.clone())]
                };
                // Skip exact back-to-back duplicate tool events (e.g. ACTIVE + DONE replay).
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let existing = &thread.turns[turn_ix].tools;
                    if existing.len() >= display_ops.len()
                        && existing[existing.len() - display_ops.len()..] == display_ops[..]
                    {
                        return false;
                    }
                }
                let low_sum = summary.to_ascii_lowercase();
                let tool_ok = !(low_sum.contains("error:")
                    || low_sum.contains("failed")
                    || low_sum.contains("denied")
                    || low_sum.contains("falló")
                    || low_sum.contains("exit 1"));
                let now_inst = std::time::Instant::now();
                let tool_latency_ms = self
                    .last_tool_at
                    .insert(agent_id, now_inst)
                    .or_else(|| self.turn_started_at.get(&agent_id).copied())
                    .map(|t| now_inst.saturating_duration_since(t).as_millis() as u64)
                    .unwrap_or(0);
                // Unwrap generic `call_mcp_tool` / Code Mode `cockpit_execute` into actual MCP tool identifiers.
                let logged_tools: Vec<String> = if was_unwrapped {
                    display_ops
                        .iter()
                        .map(|(inner, _)| format!("mcp:{inner}"))
                        .collect()
                } else if tool_name == "call_mcp_tool" {
                    vec![summary
                        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ':' | ',' | '\'' | '"'))
                        .find(|tok| {
                            tok.starts_with("cockpit_")
                                || tok.starts_with("fs_")
                                || tok.starts_with("pc_")
                                || tok.contains("blender")
                                || tok.contains("roblox")
                        })
                        .map(|tok| format!("mcp:{tok}"))
                        .unwrap_or_else(|| tool_name.clone())]
                } else {
                    vec![tool_name.clone()]
                };
                let maybe_tasks_tool = display_ops.iter().any(|(n, s)| {
                    let lt = n.to_ascii_lowercase();
                    let ls = s.to_ascii_lowercase();
                    lt.contains("task")
                        || lt.contains("step")
                        || lt.contains("todo")
                        || lt.contains("plan")
                        || ls.contains("cockpit_tasks")
                        || ls.contains("update_steps")
                });
                let task_sync_tid = if maybe_tasks_tool {
                    self.find_turn_mut(agent_id).map(|(th, _)| th.id)
                } else {
                    None
                };
                if let Some(tid) = task_sync_tid {
                    self.sync_thread_plan_from_tasks_jsonl_async(tid, cx);
                }
                let model_key = self
                    .find_turn_mut(agent_id)
                    .map(|(th, ix)| format!("{} · {}", kind_short(th.turns[ix].kind), th.turns[ix].model_label))
                    .unwrap_or_else(|| "unknown".into());
                let now_ts = chrono::Utc::now().timestamp();
                let mut tool_evs = Vec::with_capacity(logged_tools.len());
                for logged_tool in logged_tools {
                    let tool_ev = orchestrator_runtime::telemetry::TelemetryEvent::ToolRun {
                        ts_utc: now_ts,
                        tool: logged_tool,
                        model_key: model_key.clone(),
                        ok: tool_ok,
                        latency_ms: tool_latency_ms,
                    };
                    self.telemetry_events.push(tool_ev.clone());
                    tool_evs.push(tool_ev);
                }
                if self.telemetry_events.len() > MAX_TELEMETRY_EVENTS_IN_RAM {
                    let excess = self.telemetry_events.len() - MAX_TELEMETRY_EVENTS_IN_RAM;
                    self.telemetry_events.drain(..excess);
                }
                enqueue_usage_bg_write(UsageBgWrite::Telemetry(tool_evs));
                if display_ops
                    .iter()
                    .any(|(n, _)| bare_tool_name(n) == "cockpit_settings")
                {
                    self.tick_settings_ipc(cx);
                }
                if display_ops.iter().any(|(n, _)| {
                    matches!(
                        bare_tool_name(n),
                        "cockpit_add_connection"
                            | "cockpit_toggle_bridge"
                            | "cockpit_remove_connection"
                            | "cockpit_settings"
                            | "cockpit_save_skill"
                            | "cockpit_add_model"
                            | "cockpit_sync_antigravity"
                    )
                }) {
                    let dir = self.working_dir.clone();
                    cx.spawn(async move |weak, cx| {
                        let (bs, cb, cm, sk) = cx
                            .background_executor()
                            .spawn(async move {
                                (
                                    bridges::load_state(),
                                    bridges::load_custom_bridges(),
                                    models::load_custom_models(),
                                    skills::discover_skills(&dir),
                                )
                            })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.bridge_state = bs;
                            this.custom_bridges = cb;
                            this.custom_models = cm;
                            this.skills = sk;
                            cx.notify();
                        });
                    })
                    .detach();
                }
                if display_ops.len() == 1 && display_ops[0].0.eq_ignore_ascii_case("checkpoint") {
                    return false;
                }
                let mut mark_md_break = false;
                let mut active_hit = false;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    if let Some(cleaned) =
                        persistence_mode::strip_silent_placeholder_lines(&turn.markdown_text)
                    {
                        turn.markdown_text = cleaned;
                        turn.markdown_state = None;
                        turn.frozen_markdown = None;
                    }
                    mark_md_break = !turn.markdown_text.trim().is_empty();
                    turn.status_reason = Some(crate::i18n::t("Thinking…", "Pensando…").to_string());
                    for (op_tool, op_summary) in display_ops {
                        if turn.tools.len() >= 160 {
                            turn.tools.drain(..32);
                        }
                        turn.tools.push((op_tool, op_summary));
                    }
                    active_hit = self.active_thread == Some(t_id);
                }
                if mark_md_break {
                    self.pending_md_break.insert(agent_id);
                }
                active_hit
    }

    pub(in crate::app) fn handle_usage_event(
        &mut self,
        agent_id: AgentId,
        input_tokens: u64,
        output_tokens: u64,
        cache_tokens: u64,
        thinking_tokens: u64,
        cost_usd: Option<f64>,
    ) -> bool {
                let mut model_key = None;
                let mut project_name = None;
                let mut task_category: Option<String> = None;
                let mut delta_in = input_tokens;
                let mut delta_out = output_tokens;
                let mut delta_cache = cache_tokens;
                let mut delta_think = thinking_tokens;
                let mut usage_meta: Option<(ThreadId, AgentKind)> = None;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let kind = thread.turns[turn_ix].kind;
                    usage_meta = Some((thread.id, kind));
                    model_key = Some(format!(
                        "{} · {}",
                        kind_short(kind),
                        thread.turns[turn_ix].model_label
                    ));
                    project_name = thread
                        .working_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string());
                    let prev_prompt = thread.turns[..turn_ix]
                        .iter()
                        .rev()
                        .find(|t| t.is_user)
                        .map(|t| t.user_text.as_str())
                        .unwrap_or(&thread.title);
                    let turn_tool_names: Vec<String> = thread.turns[turn_ix]
                        .tools
                        .iter()
                        .map(|(n, _)| n.clone())
                        .collect();
                    task_category = Some(
                        accounts::classify_task_category(
                            prev_prompt,
                            project_name.as_deref(),
                            &turn_tool_names,
                        )
                        .to_string(),
                    );
                }
                if let Some((tid, kind)) = usage_meta {
                    // Antigravity (`agy --resume`) and Codex report conversation-lifetime cumulative
                    // counters on resumed sessions. Convert monotonic counters into true per-turn deltas.
                    if matches!(kind, AgentKind::Antigravity | AgentKind::CodexCli)
                        && (input_tokens > 0 || output_tokens > 0 || cache_tokens > 0)
                    {
                        let slot = match kind {
                            AgentKind::ClaudeCode => 0,
                            AgentKind::CodexCli => 1,
                            AgentKind::Antigravity => 2,
                            AgentKind::OpenCode => 3,
                        };
                        let key_pair = (tid, slot);
                        if let Some(&(pi, po, pc, pt)) = self.last_cumulative_usage.get(&key_pair)
                            && input_tokens >= pi
                            && output_tokens >= po
                            && cache_tokens >= pc
                        {
                            delta_in = input_tokens.saturating_sub(pi);
                            delta_out = output_tokens.saturating_sub(po);
                            delta_cache = cache_tokens.saturating_sub(pc);
                            delta_think = thinking_tokens.saturating_sub(pt);
                        }
                        self.last_cumulative_usage.insert(
                            key_pair,
                            (input_tokens, output_tokens, cache_tokens, thinking_tokens),
                        );
                    }
                }
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    for u in [&mut thread.turns[turn_ix].usage, &mut thread.usage] {
                        u.input += delta_in;
                        u.output += delta_out;
                        u.cache += delta_cache;
                        u.thinking += delta_think;
                        u.turns += 1;
                        if let Some(c) = cost_usd {
                            u.cost += c;
                            u.has_cost = true;
                        }
                    }
                }
                if let Some(key) = model_key {
                    let api_est = cost_usd
                        .filter(|&c| c > 0.0)
                        .unwrap_or_else(|| {
                            accounts::estimate_api_cost_usd(&key, delta_in, delta_out, delta_cache)
                        });
                    let is_free = accounts::is_free_model_label(&key);
                    let latency_ms = self
                        .turn_started_at
                        .get(&agent_id)
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    let ev = accounts::UsageEvent {
                        ts_utc: chrono::Utc::now().timestamp(),
                        model_key: key.clone(),
                        input: delta_in,
                        output: delta_out,
                        cache: delta_cache,
                        thinking: delta_think,
                        api_cost_usd: api_est,
                        is_free,
                        project: project_name,
                        latency_ms,
                        succeeded: false,
                        undone: false,
                        steered: false,
                        task_category,
                    };
                    // A CLI can report many usage deltas. Only the terminal event
                    // knows the outcome. Keep a single record per run.
                    self.pending_usage.entry(agent_id)
                        .and_modify(|total| accumulate_usage(total, &ev)).or_insert(ev);
                    let u = self.usage_per_model.entry(key).or_default();
                    u.input += delta_in;
                    u.output += delta_out;
                    u.cache += delta_cache;
                    u.thinking += delta_think;
                    u.turns += 1;
                    if let Some(c) = cost_usd {
                        u.cost += c;
                        u.has_cost = true;
                    }
                    let snap: HashMap<String, accounts::PersistedModelUsage> = self
                        .usage_per_model
                        .iter()
                        .map(|(k, t)| {
                            (
                                k.clone(),
                                accounts::PersistedModelUsage {
                                    input: t.input,
                                    output: t.output,
                                    cache: t.cache,
                                    thinking: t.thinking,
                                    cost: t.cost,
                                    has_cost: t.has_cost,
                                    turns: t.turns,
                                },
                            )
                        })
                        .collect();
                    enqueue_usage_bg_write(UsageBgWrite::UsageStats(snap));
                }
                false
    }
}

#[test]
fn usage_deltas_are_not_completed_turns() {
    let mut ev: accounts::UsageEvent = serde_json::from_value(serde_json::json!({
        "ts_utc":1,"model_key":"demo","input":10,"output":3,"cache":4,
        "api_cost_usd":0.5,"succeeded":false,"latency_ms":200
    })).unwrap();
    let mut next = ev.clone();
    next.latency_ms = 350;
    accumulate_usage(&mut ev,&next);
    assert_eq!((ev.input,ev.output,ev.cache,ev.latency_ms),(20,6,8,350));
    assert!(!ev.succeeded);
    assert_eq!(ev.api_cost_usd,1.0);
}

#[test]
fn unwraps_codemode_cockpit_execute_flat_and_ops_payloads() {
    // Flat {tool, args} JSON payload
    assert_eq!(
        unwrap_codemode_tool_activity(
            "mcp__cockpit__cockpit_execute",
            r#"{"tool":"fs_read_range","args":{"path":"crates/ui/src/app/mod.rs","start_line":1}}"#,
        ),
        vec![("fs_read_range".into(), "crates/ui/src/app/mod.rs".into())]
    );

    // Multi-op `ops` array with Codex/AGY prefix
    assert_eq!(
        unwrap_codemode_tool_activity(
            "cockpit",
            r#"cockpit_execute: {"ops":[{"tool":"fs_patch","args":{"path":"crates/ui/src/app/dispatch_turns.rs"}},{"tool":"cockpit_tasks","args":{"action":"complete","id":"w1b"}}]}"#,
        ),
        vec![
            ("fs_patch".into(), "crates/ui/src/app/dispatch_turns.rs".into()),
            ("cockpit_tasks".into(), "complete · w1b".into()),
        ]
    );

    // Truncated JSON summary fallback
    assert_eq!(
        unwrap_codemode_tool_activity(
            "cockpit_execute",
            r#"{"tool":"fs_fast_context","args":{"query":"peak_input_tok","path":"crates/ui/src/app/dispatch_tur"#,
        ),
        vec![("fs_fast_context".into(), "crates/ui/src/app/dispatch_tur".into())]
    );

    // Pre-summarized text form
    assert_eq!(
        unwrap_codemode_tool_activity(
            "cockpit/cockpit_execute",
            "cockpit/cockpit_execute · fs_read_range(mod.rs), fs_patch(dispatch_turns.rs)",
        ),
        vec![
            ("fs_read_range".into(), "mod.rs".into()),
            ("fs_patch".into(), "dispatch_turns.rs".into()),
        ]
    );

    // Non-wrapper tools pass through untouched (empty vec)
    assert!(unwrap_codemode_tool_activity("Read", "crates/ui/src/app/mod.rs").is_empty());
}
