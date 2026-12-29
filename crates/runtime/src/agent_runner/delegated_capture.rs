//! Hilos de captura de stdout/stderr y síntesis de archivos tocados para subagentes delegados.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use orchestrator_core::{
    AgentEvent, AgentId, AgentKind, AgentLaunchSpec,
    agent::{StreamParseState, parse_stream_json_line_with_state},
};

use super::delegated::{RESULT_ERR, RESULT_OK};
use super::proxy::DelegatedResult;
use super::stream_meta::{
    extract_media_paths_from_stream_value, extract_media_paths_from_text,
    is_internal_mcp_schema_path, line_may_be_terminal_result, line_may_have_media,
    terminal_headless_result_ok_value,
};
use super::worktree_diff::{
    FileFingerprint, changed_files_between, extract_non_json_subagent_lines,
    git_diff_stat_for_files, normalize_rel_path, snapshot_worktree,
};

const MAX_CAPTURE_MD_BYTES: usize = 256 * 1024;
const MAX_CAPTURE_FILES: usize = 256;

fn push_read_file_capped(read_files: &mut Vec<String>, path: String) {
    if read_files.len() >= MAX_CAPTURE_FILES {
        return;
    }
    if !read_files
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&path))
    {
        read_files.push(path);
    }
}

#[derive(Default, Clone)]
pub(super) struct OutCapture {
    pub md: String,
    pub raw: Vec<String>,
    pub in_tok: u64,
    pub out_tok: u64,
    pub cost: Option<f64>,
    pub err_msg: Option<String>,
    pub mod_files: Vec<String>,
    pub read_files: Vec<String>,
    pub tool_steps: Vec<String>,
    pub tool_names: Vec<String>,
    pub tool_failures: u32,
    pub thinking_chars: usize,
    pub thinking_aborted: bool,
    pub loop_aborted: bool,
    pub last_thought: String,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_stdout_capture(
    agent_id: AgentId,
    kind: AgentKind,
    stdout: Option<std::process::ChildStdout>,
    out_shared: Arc<Mutex<OutCapture>>,
    degenerate_abort: Arc<AtomicBool>,
    terminal_result: Arc<AtomicU8>,
    started_at: std::time::Instant,
    last_activity_ms: Arc<AtomicU64>,
) -> std::sync::mpsc::Receiver<()> {
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
    std::thread::spawn(move || {
        use std::io::BufRead as _;
        let mut parse_state = StreamParseState::default();
        let mut ansi = orchestrator_core::AnsiParser::new();
        let mut md_guard = crate::loop_guard::MidStreamGuard::new();
        let mut think_rep_guard = crate::loop_guard::StreamRepetitionGuard::new();
        let mut think_guard = crate::loop_guard::ThinkingLoopGuard::new();
        let mut fail_guard = crate::loop_guard::ConsecutiveFailGuard::new();
        let mut fatal_err = false;
        if let Some(s) = stdout {
            for line in std::io::BufReader::new(s).lines().map_while(Result::ok) {
                last_activity_ms.store(started_at.elapsed().as_millis() as u64, Ordering::Relaxed);
                let mut aborted = false;
                let trimmed = line.trim();
                let need_media = line_may_have_media(trimmed);
                let need_term = line_may_be_terminal_result(kind, trimmed);
                let meta_value = if need_media || need_term {
                    serde_json::from_str::<serde_json::Value>(trimmed).ok()
                } else {
                    None
                };
                let line_media = if need_media {
                    meta_value
                        .as_ref()
                        .map(extract_media_paths_from_stream_value)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let parsed = parse_stream_json_line_with_state(
                    agent_id,
                    kind,
                    &line,
                    Utc::now(),
                    &mut parse_state,
                );
                if let Ok(mut cap) = out_shared.lock() {
                    for media_path in line_media {
                        push_read_file_capped(&mut cap.read_files, media_path);
                    }
                    if let Some(evs) = parsed {
                        for ev in evs {
                            crate::coordination::observe(&ev);
                            match ev {
                                AgentEvent::MarkdownDelta { markdown, .. } => {
                                    if md_guard.push_and_check(&markdown) {
                                        cap.loop_aborted = true;
                                        degenerate_abort.store(true, Ordering::Relaxed);
                                        aborted = true;
                                        break;
                                    }
                                    if cap.md.len() < MAX_CAPTURE_MD_BYTES {
                                        let remaining = MAX_CAPTURE_MD_BYTES.saturating_sub(cap.md.len());
                                        if markdown.len() <= remaining {
                                            cap.md.push_str(&markdown);
                                        } else {
                                            let mut cut = remaining;
                                            while cut > 0 && !markdown.is_char_boundary(cut) {
                                                cut -= 1;
                                            }
                                            cap.md.push_str(&markdown[..cut]);
                                            cap.md.push_str("\n[... output truncated for RAM efficiency ...]");
                                        }
                                    }
                                }
                                AgentEvent::ThinkingDelta { thought, .. } => {
                                    let t_trim = thought.trim();
                                    if !t_trim.is_empty() {
                                        cap.last_thought = t_trim.chars().take(240).collect();
                                    }
                                    // Run fence inspection only on markdown, not thinking;
                                    // thinking still guards against 3x degenerate repetition.
                                    if think_rep_guard.push_and_check(&thought) {
                                        cap.loop_aborted = true;
                                        degenerate_abort.store(true, Ordering::Relaxed);
                                        aborted = true;
                                        break;
                                    }
                                    if let Some(reason) = think_guard.push_and_check(&thought) {
                                        cap.thinking_aborted = true;
                                        cap.err_msg = Some(reason.to_string());
                                        fatal_err = true;
                                        degenerate_abort.store(true, Ordering::Relaxed);
                                        aborted = true;
                                        break;
                                    }
                                    cap.thinking_chars = think_guard.total_chars();
                                }
                                AgentEvent::FileTouched { path, modified, .. } => {
                                    if modified {
                                        if cap.mod_files.len() < MAX_CAPTURE_FILES {
                                            cap.mod_files.push(path);
                                        }
                                    } else if cap.read_files.len() < MAX_CAPTURE_FILES {
                                        cap.read_files.push(path);
                                    }
                                }
                                AgentEvent::ToolActivity {
                                    tool_name, summary, ..
                                } => {
                                    think_guard.record_tool_call();
                                    fail_guard.record_success();
                                    if cap.tool_names.len() < 40 {
                                        cap.tool_names.push(tool_name.clone());
                                    }
                                    if cap.tool_steps.len() < 25 {
                                        cap.tool_steps.push(
                                            orchestrator_core::agent::friendly_activity(
                                                &tool_name, &summary,
                                            ),
                                        );
                                    }
                                }
                                AgentEvent::ToolFailed {
                                    server,
                                    tool,
                                    message,
                                    ..
                                } => {
                                    cap.tool_failures = cap.tool_failures.saturating_add(1);
                                    let full_tool = format!("{server}/{tool}");
                                    if cap.tool_names.len() < 40 {
                                        cap.tool_names.push(format!("!{full_tool}"));
                                    }
                                    if cap.tool_steps.len() < 25 {
                                        let short_msg: String = message.chars().take(120).collect();
                                        cap.tool_steps
                                            .push(format!("⚠ {server}/{tool}: {short_msg}"));
                                    }
                                    if let Some(fast_msg) =
                                        fail_guard.record_failure(&full_tool, &message)
                                    {
                                        cap.loop_aborted = true;
                                        cap.err_msg = Some(fast_msg);
                                        fatal_err = true;
                                        degenerate_abort.store(true, Ordering::Relaxed);
                                        aborted = true;
                                        break;
                                    }
                                    if cap.err_msg.is_none() {
                                        cap.err_msg = Some(message);
                                    }
                                }
                                AgentEvent::Usage {
                                    input_tokens,
                                    output_tokens,
                                    cost_usd,
                                    ..
                                } => {
                                    cap.in_tok += input_tokens;
                                    cap.out_tok += output_tokens;
                                    if let Some(c) = cost_usd {
                                        cap.cost = Some(cap.cost.unwrap_or(0.0) + c);
                                    }
                                }
                                AgentEvent::Error { message, .. } => {
                                    cap.err_msg = Some(message);
                                    fatal_err = true;
                                }
                                _ => {}
                            }
                        }
                    } else {
                        let clean: String =
                            ansi.parse_chunk(&line).into_iter().map(|s| s.text).collect();
                        if !clean.trim().is_empty() && cap.raw.len() < 80 {
                            cap.raw.push(clean);
                        }
                    }
                    if !aborted
                        && let Some(res_ok) = meta_value
                            .as_ref()
                            .and_then(|v| terminal_headless_result_ok_value(kind, v))
                    {
                        if res_ok && !fatal_err && !cap.md.trim().is_empty() {
                            cap.err_msg = None;
                        }
                        let state = if res_ok && !fatal_err {
                            RESULT_OK
                        } else {
                            RESULT_ERR
                        };
                        terminal_result.store(state, Ordering::Release);
                        aborted = true;
                    }
                }
                if aborted {
                    break;
                }
            }
        }
        if let Ok(mut cap) = out_shared.lock() {
            cap.thinking_chars = think_guard.total_chars();
            let extra_media = extract_media_paths_from_text(&cap.md);
            for media_path in extra_media {
                push_read_file_capped(&mut cap.read_files, media_path);
            }
        }
        let _ = done_tx.send(());
    });
    done_rx
}

pub(super) fn spawn_stderr_capture(
    stderr: Option<std::process::ChildStderr>,
    err_shared: Arc<Mutex<Vec<String>>>,
) -> std::sync::mpsc::Receiver<()> {
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
    std::thread::spawn(move || {
        use std::io::BufRead as _;
        let mut ansi = orchestrator_core::AnsiParser::new();
        if let Some(s) = stderr {
            for line in std::io::BufReader::new(s).lines().map_while(Result::ok) {
                let clean: String = ansi.parse_chunk(&line).into_iter().map(|s| s.text).collect();
                if !clean.trim().is_empty()
                    && let Ok(mut guard) = err_shared.lock()
                    && guard.len() < 40
                {
                    guard.push(clean);
                }
            }
        }
        let _ = done_tx.send(());
    });
    done_rx
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finalize_delegated_result(
    spec: &AgentLaunchSpec,
    cap: OutCapture,
    err_lines: Vec<String>,
    exit_code: Option<i32>,
    timed_out: bool,
    degenerate_aborted: bool,
    track_git: bool,
    before_snap: &std::collections::BTreeMap<String, Option<FileFingerprint>>,
    runtime_warnings: Vec<String>,
) -> DelegatedResult {
    let agent_id = spec.id;
    let OutCapture {
        md,
        raw,
        in_tok,
        out_tok,
        cost,
        err_msg,
        mod_files: out_mod,
        read_files: out_read,
        tool_steps,
        tool_names,
        tool_failures,
        thinking_chars,
        thinking_aborted,
        loop_aborted,
        last_thought,
    } = cap;

    let mut output = if !md.trim().is_empty() {
        md.trim().to_string()
    } else if let Some(raw_summary) = extract_non_json_subagent_lines(&raw) {
        raw_summary
    } else if let Some(err_summary) = extract_non_json_subagent_lines(&err_lines) {
        err_summary
    } else if err_msg.is_some() || !tool_steps.is_empty() {
        String::new()
    } else if !raw.is_empty() || !err_lines.is_empty() {
        "(Subagente finalizó sin respuesta textual; salida JSON cruda omitida.)".to_string()
    } else {
        String::new()
    };
    if let Some(e) = err_msg {
        if output.is_empty() {
            output = format!("Error: {e}");
        } else {
            output.push_str(&format!("\n[Error: {e}]"));
        }
    }
    let user_cancelled = crate::coordination::is_cancel_requested(&agent_id.to_string());
    if user_cancelled {
        if output.trim().is_empty() {
            output = "[Subagente detenido por el usuario]".to_string();
        } else {
            output.push_str("\n[Subagente detenido por el usuario]");
        }
    } else if degenerate_aborted {
        output.push_str("\n[Subagente detenido por bucle repetitivo de salida]");
    } else if timed_out {
        if output.trim().is_empty() {
            let mut partial = Vec::new();
            if let Some(last_step) = tool_steps.last() {
                partial.push(format!("[Último paso antes de timeout: {last_step}]"));
            }
            if !last_thought.trim().is_empty() {
                partial.push(format!("[Último avance: {}]", last_thought.trim()));
            }
            if !partial.is_empty() {
                output = partial.join("\n");
            }
        }
        if output.is_empty() {
            output = "[Subagente detenido por límite de tiempo]".to_string();
        } else {
            output.push_str("\n[Subagente detenido por límite de tiempo]");
        }
    }

    let coord_session = crate::coordination::session(&agent_id.to_string());
    let mut seen_mod = std::collections::HashSet::<String>::new();
    let mut modified_files = Vec::<String>::new();
    let push_mod = |raw_path: &str,
                    seen: &mut std::collections::HashSet<String>,
                    list: &mut Vec<String>| {
        let rel = normalize_rel_path(&spec.working_dir, raw_path);
        if rel.is_empty() {
            return;
        }
        let key = if cfg!(windows) {
            rel.to_ascii_lowercase()
        } else {
            rel.clone()
        };
        if seen.insert(key) {
            list.push(rel);
        }
    };
    if track_git {
        let after_snap = snapshot_worktree(&spec.working_dir);
        for git_file in changed_files_between(before_snap, &after_snap) {
            push_mod(&git_file, &mut seen_mod, &mut modified_files);
        }
    }
    for f in &out_mod {
        push_mod(f, &mut seen_mod, &mut modified_files);
    }
    if let Some(sess) = &coord_session {
        for f in &sess.modified_files {
            push_mod(f, &mut seen_mod, &mut modified_files);
        }
    }

    let mut seen_read = std::collections::HashSet::<String>::new();
    let mut analyzed_files = Vec::<String>::new();
    let mut push_read = |raw_path: &str| {
        let rel = normalize_rel_path(&spec.working_dir, raw_path);
        if rel.is_empty() || is_internal_mcp_schema_path(&rel) {
            return;
        }
        let key = if cfg!(windows) {
            rel.to_ascii_lowercase()
        } else {
            rel.clone()
        };
        if !seen_mod.contains(&key) && seen_read.insert(key) {
            analyzed_files.push(rel);
        }
    };
    for f in &out_read {
        push_read(f);
    }
    if let Some(sess) = &coord_session {
        for f in &sess.active_files {
            push_read(f);
        }
    }

    for f in &modified_files {
        crate::coordination::record_file_touch(&agent_id.to_string(), Path::new(f), true);
    }
    let diff_summary = if modified_files.is_empty() {
        None
    } else {
        git_diff_stat_for_files(&spec.working_dir, &modified_files)
    };

    let output = match crate::hooks::source_size::check_files(
        &spec.working_dir, modified_files.iter().map(String::as_str),
    ) {
        Err(reason) if !user_cancelled && !timed_out => {
            format!("[Source size warning] {reason}\n{output}")
        }
        _ => output,
    };
    crate::coordination::finish_with_preview(
        &agent_id.to_string(),
        exit_code == Some(0) && !timed_out && !user_cancelled,
        (!output.trim().is_empty()).then(|| output.clone()),
    );
    DelegatedResult {
        output,
        input_tokens: in_tok,
        output_tokens: out_tok,
        cost_usd: cost,
        exit_code,
        modified_files,
        analyzed_files,
        tool_steps,
        diff_summary,
        tool_names,
        tool_failures,
        thinking_chars,
        thinking_aborted,
        loop_aborted,
        timed_out,
        runtime_warnings,
    }
}
