//! Lanzador PTY interactivo (`ConPTY` en Windows / `pty` POSIX en Linux y macOS) y emisor de líneas.

use std::io::{Read, Write};
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Utc;
use flume::Sender;
use orchestrator_core::{
    AgentEvent, AgentId, AgentKind, AgentLaunchSpec, AgentStatus, AnsiParser, RuntimeEvent,
    StreamChannel,
    agent::{StreamParseState, parse_stream_json_line_with_state},
};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

use super::invocation::build_headless_invocation;
use super::proxy::{AgentInputCommand, RunningAgent, inherited_proxy_value, proxy_changes};
use super::resolve_cli::ensure_cli_installed;

/// Lanza un agente interactivo dentro de una pseudoterminal nativa (ConPTY en Windows,
/// PTY POSIX en Linux y macOS) cuando se necesita stdin interactivo o redimensionado ANSI.
pub fn spawn_agent_pty(
    spec: AgentLaunchSpec,
    event_tx: Sender<RuntimeEvent>,
) -> Result<RunningAgent> {
    ensure_cli_installed(spec.kind)?;

    let agent_id = spec.id;
    let kind = spec.kind;
    let (input_tx, mut input_rx) = mpsc::channel::<AgentInputCommand>(32);

    let (program, args, display_cmd) = build_headless_invocation(&spec)?;
    info!(%agent_id, ?kind, cmd = %display_cmd, "Launching agent via PTY");

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 48,
            cols: 140,
            pixel_width: 0,
            pixel_height: 0,
        })
        .context("Failed to open native PTY")?;

    let mut cmd = CommandBuilder::new(&program);
    cmd.args(&args);
    if spec.working_dir.exists() {
        cmd.cwd(&spec.working_dir);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("NO_COLOR", "");
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    for &key in crate::bridges::mcp_gate::GATE_ENV_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in super::invocation::mcp_gate_env(&spec) {
        cmd.env(key, value);
    }
    for &key in super::COORD_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in super::coordinator_env(&spec) {
        cmd.env(key, value);
    }
    if kind == AgentKind::ClaudeCode && super::scoped_turn(&spec) && !super::coordinator_enabled(&spec) {
        cmd.env("CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS", "0");
    }
    if kind == AgentKind::OpenCode && super::scoped_turn(&spec) && !super::coordinator_enabled(&spec) {
        let mut cfg = spec.env.iter().rev().find(|(key, _)| key == "OPENCODE_CONFIG_CONTENT")
            .and_then(|(_, value)| serde_json::from_str(value).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        super::apply_opencode_policy(&mut cfg, &spec);
        cmd.env("OPENCODE_CONFIG_CONTENT", cfg.to_string());
    }
    let base_path = spec
        .env
        .iter()
        .rev()
        .find(|(k, _)| {
            if cfg!(windows) {
                k.eq_ignore_ascii_case("PATH")
            } else {
                k == "PATH"
            }
        })
        .map(|(_, v)| std::ffi::OsString::from(v))
        .or_else(|| std::env::var_os("PATH"));
    let augmented_path = super::resolve_cli::augment_child_path(base_path.as_deref(), &program);
    if let Some(shimmed_path) = crate::cli_filter::prepend_cli_shims_to_path(augmented_path.as_deref()) {
        cmd.env("PATH", shimmed_path);
    } else if let Some(p) = augmented_path {
        cmd.env("PATH", p);
    }
    for (key, value) in proxy_changes(&spec, |key| inherited_proxy_value(&spec, key)) {
        if let Some(value) = value {
            cmd.env(key, value);
        } else {
            cmd.env_remove(key);
        }
    }
    if std::env::var_os("RUSTC_WRAPPER").is_none()
        && let Some(sccache) = crate::offload::detect_sccache_path()
    {
        cmd.env("RUSTC_WRAPPER", sccache);
    }

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .with_context(|| format!("Failed to spawn CLI `{display_cmd}`"))?;
    #[cfg(windows)]
    let job_guard = child
        .as_raw_handle()
        .and_then(crate::bridges::run_exec_hidden::attach_kill_on_close_job_raw_handle);
    drop(pair.slave);

    let reader = pair
        .master
        .try_clone_reader()
        .context("Failed to clone PTY master reader")?;
    let mut writer = pair
        .master
        .take_writer()
        .context("Failed to take PTY master writer")?;
    let master = Arc::new(std::sync::Mutex::new(pair.master));

    let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::Spawned {
        agent_id,
        name: spec.name.clone(),
        kind,
        working_dir: spec.working_dir.clone(),
        command_line: display_cmd,
        timestamp: Utc::now(),
    }));
    let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::StatusChanged {
        agent_id,
        status: AgentStatus::Thinking,
        reason: Some("Subprocess started".into()),
        timestamp: Utc::now(),
    }));

    let reader_tx = event_tx.clone();
    tokio::task::spawn_blocking(move || {
        read_pty_stream(agent_id, kind, reader, &reader_tx);
    });

    let child_pid = child.process_id();
    let killer = child.clone_killer();
    let (exited_tx, mut exited_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        loop {
            let cmd = tokio::select! {
                biased;
                _ = &mut exited_rx => break,
                cmd = input_rx.recv() => cmd,
            };
            let Some(cmd) = cmd else { break };
            match cmd {
                AgentInputCommand::SendLine(line) => {
                    let payload = format!("{line}\r\n");
                    if let Err(err) = writer
                        .write_all(payload.as_bytes())
                        .and_then(|_| writer.flush())
                    {
                        warn!(%agent_id, %err, "Failed writing to agent PTY stdin");
                    }
                }
                AgentInputCommand::Resize { rows, cols } => {
                    if let Ok(guard) = master.lock() {
                        let _ = guard.resize(PtySize {
                            rows,
                            cols,
                            pixel_width: 0,
                            pixel_height: 0,
                        });
                    }
                }
                AgentInputCommand::Kill | AgentInputCommand::Interrupt => {
                    let mut killer = killer;
                    let killed_tree = child_pid
                        .is_some_and(|pid| crate::resource_guard::kill_pid_tree(pid).is_ok());
                    if !killed_tree && let Err(err) = killer.kill() {
                        warn!(%agent_id, %err, "Failed to kill agent process");
                    }
                    break;
                }
            }
        }
    });

    let wait_tx = event_tx;
    tokio::task::spawn_blocking(move || {
        let status = child.wait();
        let _ = exited_tx.send(());
        #[cfg(windows)]
        drop(job_guard);
        match status {
            Ok(status) => {
                let code = Some(status.exit_code() as i32);
                let final_status = if status.success() {
                    AgentStatus::Completed
                } else {
                    AgentStatus::Error
                };
                let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::StatusChanged {
                    agent_id,
                    status: final_status,
                    reason: Some(format!("Exited with status {}", status.exit_code())),
                    timestamp: Utc::now(),
                }));
                let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Completed {
                    agent_id,
                    exit_code: code,
                    timestamp: Utc::now(),
                }));
            }
            Err(err) => {
                error!(%agent_id, %err, "Failed waiting on agent child process");
                let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                    agent_id,
                    message: format!("Process wait error: {err}"),
                    timestamp: Utc::now(),
                }));
            }
        }
    });

    Ok(RunningAgent {
        id: agent_id,
        kind,
        input_tx,
    })
}

fn read_pty_stream(
    agent_id: AgentId,
    kind: AgentKind,
    mut reader: Box<dyn Read + Send>,
    tx: &Sender<RuntimeEvent>,
) {
    let mut raw_buf = [0u8; 4096];
    let mut utf8_carry = Vec::<u8>::new();
    let mut line_buf = String::new();
    let mut parse_state = StreamParseState::default();

    loop {
        match reader.read(&mut raw_buf) {
            Ok(0) => {
                if !utf8_carry.is_empty() {
                    line_buf.push_str(&String::from_utf8_lossy(&utf8_carry));
                    utf8_carry.clear();
                }
                if !line_buf.trim().is_empty() {
                    emit_normalized_line(
                        agent_id,
                        kind,
                        StreamChannel::Stdout,
                        &line_buf,
                        &mut parse_state,
                        tx,
                    );
                }
                break;
            }
            Ok(n) => {
                utf8_carry.extend_from_slice(&raw_buf[..n]);
                let mut appended = false;
                loop {
                    match std::str::from_utf8(&utf8_carry) {
                        Ok(valid) => {
                            if !valid.is_empty() {
                                line_buf.push_str(valid);
                                appended = true;
                            }
                            utf8_carry.clear();
                            break;
                        }
                        Err(e) => {
                            let valid_up_to = e.valid_up_to();
                            if valid_up_to > 0 {
                                let prefix = std::str::from_utf8(&utf8_carry[..valid_up_to])
                                    .expect("valid UTF-8 prefix");
                                line_buf.push_str(prefix);
                                appended = true;
                            }
                            if let Some(err_len) = e.error_len() {
                                line_buf.push('\u{FFFD}');
                                appended = true;
                                utf8_carry.drain(..valid_up_to + err_len);
                            } else {
                                // Incomplete multi-byte UTF-8 sequence at buffer tail; wait for more bytes.
                                if valid_up_to > 0 {
                                    utf8_carry.drain(..valid_up_to);
                                }
                                break;
                            }
                        }
                    }
                }

                if appended {
                    let mut cursor = 0usize;
                    while let Some(rel_pos) = line_buf[cursor..].find('\n') {
                        let end = cursor + rel_pos + 1;
                        let line = &line_buf[cursor..end];
                        emit_normalized_line(
                            agent_id,
                            kind,
                            StreamChannel::Stdout,
                            line,
                            &mut parse_state,
                            tx,
                        );
                        cursor = end;
                    }
                    if cursor > 0 {
                        line_buf.drain(..cursor);
                    }
                }
            }
            Err(err) => {
                debug!(%agent_id, %err, "PTY reader ended");
                break;
            }
        }
    }
}

pub(super) fn emit_normalized_line(
    agent_id: AgentId,
    kind: AgentKind,
    channel: StreamChannel,
    raw_line: &str,
    parse_state: &mut StreamParseState,
    tx: &Sender<RuntimeEvent>,
) {
    let cleaned = if AnsiParser::contains_ansi_or_cr(raw_line) {
        std::borrow::Cow::Owned(AnsiParser::strip_ansi(raw_line))
    } else {
        std::borrow::Cow::Borrowed(raw_line)
    };
    emit_normalized_line_with_cleaned(agent_id, kind, channel, raw_line, &cleaned, parse_state, tx);
}

pub(super) struct StreamLoopGuards {
    md: crate::loop_guard::MidStreamGuard,
    think_rep: crate::loop_guard::StreamRepetitionGuard,
    think: crate::loop_guard::ThinkingLoopGuard,
}

impl StreamLoopGuards {
    pub(super) fn new() -> Self {
        Self {
            md: crate::loop_guard::MidStreamGuard::new(),
            think_rep: crate::loop_guard::StreamRepetitionGuard::new(),
            think: crate::loop_guard::ThinkingLoopGuard::new(),
        }
    }

    pub(super) fn check_event(&mut self, ev: &AgentEvent) -> Option<String> {
        match ev {
            AgentEvent::MarkdownDelta { markdown, .. } => self
                .md
                .push_and_check(markdown)
                .then(|| "Stream degeneration detected in output (repeated loop)".to_string()),
            AgentEvent::ThinkingDelta { thought, .. } => {
                if self.think_rep.push_and_check(thought) {
                    Some("Thinking loop detected (repeated reasoning without progress)".to_string())
                } else {
                    self.think.push_and_check(thought).map(str::to_owned)
                }
            }
            _ => None,
        }
    }
}

pub(super) fn emit_normalized_line_with_cleaned(
    agent_id: AgentId,
    kind: AgentKind,
    channel: StreamChannel,
    raw_line: &str,
    cleaned: &str,
    parse_state: &mut StreamParseState,
    tx: &Sender<RuntimeEvent>,
) {
    let _ = emit_normalized_line_with_guards(
        agent_id,
        kind,
        channel,
        raw_line,
        cleaned,
        parse_state,
        tx,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_normalized_line_with_guards(
    agent_id: AgentId,
    kind: AgentKind,
    channel: StreamChannel,
    raw_line: &str,
    cleaned: &str,
    parse_state: &mut StreamParseState,
    tx: &Sender<RuntimeEvent>,
    mut guards: Option<&mut StreamLoopGuards>,
) -> Option<String> {
    let now = Utc::now();

    if let Some(parsed_events) =
        parse_stream_json_line_with_state(agent_id, kind, cleaned, now, parse_state)
    {
        if channel == StreamChannel::Stderr {
            let _ = tx.send(RuntimeEvent::Agent(AgentEvent::AnsiOutput {
                agent_id,
                channel,
                raw_ansi: raw_line.to_string(),
                timestamp: now,
            }));
        }
        for ev in parsed_events {
            crate::coordination::observe(&ev);
            let tripped = guards.as_deref_mut().and_then(|g| g.check_event(&ev));
            let _ = tx.send(RuntimeEvent::Agent(ev));
            if let Some(reason) = tripped {
                return Some(reason);
            }
        }
        return None;
    }

    let trimmed = cleaned.trim();
    let is_json_obj = trimmed.starts_with('{')
        && serde_json::from_str::<serde::de::IgnoredAny>(trimmed).is_ok();
    if channel == StreamChannel::Stdout && is_json_obj {
        // Valid stdout NDJSON frame that produced no UI events (metadata/keepalive):
        // omit AnsiOutput so GPUI never parses 50KB NDJSON blobs via AnsiParser.
        return None;
    }

    let _ = tx.send(RuntimeEvent::Agent(AgentEvent::AnsiOutput {
        agent_id,
        channel,
        raw_ansi: raw_line.to_string(),
        timestamp: now,
    }));

    if !trimmed.is_empty() {
        if trimmed.starts_with('{') {
            if is_json_obj {
                return None;
            }
            if channel == StreamChannel::Stdout {
                static LAST_NDJSON_LOG_SEC: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let now_sec = now.timestamp().max(0) as u64;
                let prev = LAST_NDJSON_LOG_SEC.load(std::sync::atomic::Ordering::Relaxed);
                if now_sec.saturating_sub(prev) >= 10
                    && LAST_NDJSON_LOG_SEC
                        .compare_exchange(
                            prev,
                            now_sec,
                            std::sync::atomic::Ordering::Relaxed,
                            std::sync::atomic::Ordering::Relaxed,
                        )
                        .is_ok()
                {
                    let eng = format!("{kind:?}");
                    let len = trimmed.len();
                    crate::telemetry::record_silent_failure(
                        "ndjson_parse_fail",
                        &eng,
                        &format!("malformed json line ({len}B)"),
                    );
                }
            }
        }
        if channel == StreamChannel::Stderr {
            if kind == AgentKind::OpenCode {
                if let Some(msg) = extract_opencode_stderr_error(trimmed) {
                    let _ = tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                        agent_id,
                        message: msg,
                        timestamp: now,
                    }));
                }
            }
            // Keep raw CLI stderr (MCP startup warnings, tracing logs, etc.) out of the
            // assistant's Markdown output; it is already delivered via AnsiOutput(Stderr)
            // for the collapsible process/logs dropdown.
            return None;
        }
        let md_ev = AgentEvent::MarkdownDelta {
            agent_id,
            markdown: format!("{cleaned}\n"),
            timestamp: now,
        };
        let tripped = guards.as_deref_mut().and_then(|g| g.check_event(&md_ev));
        let _ = tx.send(RuntimeEvent::Agent(md_ev));
        return tripped;
    }
    None
}

pub(super) fn extract_opencode_stderr_error(line: &str) -> Option<String> {
    let has_drain_err = line.to_ascii_lowercase().contains("failed to drain session");
    if !line.contains("level=ERROR") && !has_drain_err {
        return None;
    }
    let raw_err = if let Some(idx) = line.find("error.error=\"") {
        let rest = &line[idx + "error.error=\"".len()..];
        rest.rsplit_once('"').map(|(a, _)| a).unwrap_or(rest)
    } else if let Some(idx) = line.find("message=\"") {
        let rest = &line[idx + "message=\"".len()..];
        rest.split('"').next().unwrap_or(rest)
    } else if has_drain_err {
        "Failed to drain Session"
    } else {
        line
    };
    let clean = raw_err.replace("\\\"", "\"").trim().to_string();
    (!clean.is_empty()).then_some(clean)
}

#[cfg(test)]
mod pty_utf8_tests {
    use super::*;

    #[test]
    fn extract_opencode_stderr_error_detects_failed_to_drain_session() {
        assert_eq!(
            extract_opencode_stderr_error(
                "timestamp=2026-12-14T06:14:01Z level=ERROR message=\"Failed to drain Session\""
            )
            .as_deref(),
            Some("Failed to drain Session")
        );
        assert_eq!(
            extract_opencode_stderr_error("Error: Failed to drain Session").as_deref(),
            Some("Failed to drain Session")
        );
        assert_eq!(
            extract_opencode_stderr_error("timestamp=2026-12-14T06:14:01Z level=INFO message=\"ok\""),
            None
        );
    }

    #[test]
    fn read_pty_stream_recovers_from_invalid_utf8_without_stalling() {
        let (tx, rx) = flume::unbounded();
        let data: Vec<u8> = b"ok \xff\xfe after\ncaf\xc3\xa9\n".to_vec();
        read_pty_stream(
            AgentId::new(),
            AgentKind::CodexCli,
            Box::new(std::io::Cursor::new(data)),
            &tx,
        );
        drop(tx);
        let mut lines = Vec::new();
        while let Ok(ev) = rx.recv() {
            if let RuntimeEvent::Agent(AgentEvent::AnsiOutput { raw_ansi, .. }) = ev {
                lines.push(raw_ansi);
            }
        }
        assert_eq!(lines.len(), 2, "lines={lines:?}");
        assert!(lines[0].contains("ok \u{FFFD}\u{FFFD} after"), "line0={}", lines[0]);
        assert!(lines[1].contains("café"), "line1={}", lines[1]);
    }

    #[test]
    fn parsed_stdout_ndjson_skips_ansi_output_while_stderr_and_plain_stdout_keep_it() {
        let (tx, rx) = flume::unbounded();
        let mut parse_state = StreamParseState::default();
        let agent_id = AgentId::new();

        for i in 0..2_000 {
            let line = format!(
                r#"{{"type":"stream_event","event":{{"delta":{{"text":"chunk-{i} "}}}}}}"#
            );
            emit_normalized_line_with_cleaned(
                agent_id,
                AgentKind::ClaudeCode,
                StreamChannel::Stdout,
                &line,
                &line,
                &mut parse_state,
                &tx,
            );
        }
        // Valid ignored stdout JSON frame must also skip AnsiOutput.
        let ignored = r#"{"type":"ping","payload":"ok"}"#;
        emit_normalized_line_with_cleaned(
            agent_id,
            AgentKind::ClaudeCode,
            StreamChannel::Stdout,
            ignored,
            ignored,
            &mut parse_state,
            &tx,
        );
        // Plain stderr and plain stdout lines must still emit AnsiOutput.
        emit_normalized_line_with_cleaned(
            agent_id,
            AgentKind::ClaudeCode,
            StreamChannel::Stderr,
            "stderr warning line",
            "stderr warning line",
            &mut parse_state,
            &tx,
        );
        emit_normalized_line_with_cleaned(
            agent_id,
            AgentKind::ClaudeCode,
            StreamChannel::Stdout,
            "plain non-json stdout",
            "plain non-json stdout",
            &mut parse_state,
            &tx,
        );

        let mut ansi_stdout = 0usize;
        let mut ansi_stderr = 0usize;
        let mut md_deltas = 0usize;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                RuntimeEvent::Agent(AgentEvent::AnsiOutput {
                    channel: StreamChannel::Stdout,
                    ..
                }) => ansi_stdout += 1,
                RuntimeEvent::Agent(AgentEvent::AnsiOutput {
                    channel: StreamChannel::Stderr,
                    ..
                }) => ansi_stderr += 1,
                RuntimeEvent::Agent(AgentEvent::MarkdownDelta { .. }) => md_deltas += 1,
                _ => {}
            }
        }
        assert_eq!(ansi_stdout, 1, "only plain non-JSON stdout should emit AnsiOutput");
        assert_eq!(ansi_stderr, 1, "stderr lines must still emit AnsiOutput");
        assert_eq!(md_deltas, 2_001, "2000 NDJSON deltas + 1 plain stdout delta");
    }
}
