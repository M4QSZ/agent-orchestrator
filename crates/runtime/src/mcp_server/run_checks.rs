//! Parallel check runner MCP tool (`cockpit_run_checks`) with `CI=1` injection,
//! compact 1-line pass summaries, `cli_filter` + Head-Tail folding, and `@spill` tickets.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

use serde_json::{Value, json};

use super::{err_text, ok_text};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_COMMANDS: usize = 12;
const DEFAULT_CONCURRENCY: usize = 4;
const MAX_CONCURRENCY: usize = 8;
const DEFAULT_TIMEOUT_SECS: u64 = 60;
const MAX_TIMEOUT_SECS: u64 = 300;
const MAX_INLINE_BYTES: usize = 8_800;

#[derive(Debug, Clone)]
struct CheckSpec {
    id: String,
    cmd: String,
    cwd: PathBuf,
    timeout: Duration,
}

#[derive(Debug, Clone)]
struct CheckOutcome {
    id: String,
    exit_code: Option<i32>,
    timed_out: bool,
    duration_secs: f64,
    combined_output: String,
}

pub(super) fn handle_run_checks(args: &Value) -> Value {
    let Some(raw_cmds) = args.get("commands").and_then(Value::as_array) else {
        return err_text("Missing `commands` array (1..=12 items).".into());
    };
    if raw_cmds.is_empty() || raw_cmds.len() > MAX_COMMANDS {
        return err_text(format!(
            "`commands` must contain between 1 and {MAX_COMMANDS} entries (got {}).",
            raw_cmds.len()
        ));
    }

    let workspace_root = args
        .get("working_dir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let workspace_canon = std::fs::canonicalize(&workspace_root).unwrap_or(workspace_root.clone());

    let concurrency = args
        .get("concurrency")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_CONCURRENCY))
        .unwrap_or(DEFAULT_CONCURRENCY);
    let compact_mode = args
        .get("mode")
        .and_then(Value::as_str)
        .map(|s| !s.trim().eq_ignore_ascii_case("full"))
        .unwrap_or(true);

    let mut specs = Vec::with_capacity(raw_cmds.len());
    for (idx, item) in raw_cmds.iter().enumerate() {
        let (id, cmd, raw_cwd, timeout_secs) = if let Some(s) = item.as_str() {
            (
                format!("check-{}", idx + 1),
                s.trim().to_string(),
                None,
                DEFAULT_TIMEOUT_SECS,
            )
        } else if let Some(obj) = item.as_object() {
            let cmd = obj
                .get("cmd")
                .or_else(|| obj.get("command"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let id = obj
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("check-{}", idx + 1));
            let cwd = obj
                .get("cwd")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let timeout = obj
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_TIMEOUT_SECS)
                .clamp(1, MAX_TIMEOUT_SECS);
            (id, cmd, cwd, timeout)
        } else {
            return err_text(format!("Invalid command entry at commands[{idx}]."));
        };

        if cmd.is_empty() {
            return err_text(format!("Empty `cmd` at commands[{idx}] ({id})."));
        }

        let resolved_cwd = match resolve_workspace_cwd(&workspace_canon, raw_cwd) {
            Ok(p) => p,
            Err(e) => return err_text(format!("Invalid `cwd` for `{id}`: {e}")),
        };

        specs.push(CheckSpec {
            id,
            cmd,
            cwd: resolved_cwd,
            timeout: Duration::from_secs(timeout_secs),
        });
    }

    let outcomes = execute_checks_parallel(&specs, concurrency);
    let rendered = format_outcomes(&outcomes, compact_mode);
    ok_text(rendered)
}

fn resolve_workspace_cwd(workspace_canon: &Path, raw_cwd: Option<&str>) -> Result<PathBuf, String> {
    let candidate = match raw_cwd {
        None => workspace_canon.to_path_buf(),
        Some(raw) => {
            let p = Path::new(raw);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                workspace_canon.join(p)
            }
        }
    };
    let canon = std::fs::canonicalize(&candidate)
        .map_err(|_| format!("directory does not exist: {}", candidate.display()))?;
    if !canon.is_dir() {
        return Err(format!("not a directory: {}", canon.display()));
    }
    if !path_within(&canon, workspace_canon) {
        return Err(format!(
            "path `{}` escapes workspace root `{}`",
            canon.display(),
            workspace_canon.display()
        ));
    }
    Ok(canon)
}

fn path_within(child: &Path, parent: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.strip_prefix("//?/").unwrap_or(&s).trim_end_matches('/');
        if cfg!(target_os = "windows") {
            s.to_ascii_lowercase()
        } else {
            s.to_string()
        }
    };
    let c = norm(child);
    let p = norm(parent);
    c == p || c.starts_with(&format!("{p}/"))
}

fn execute_checks_parallel(specs: &[CheckSpec], concurrency: usize) -> Vec<CheckOutcome> {
    let worker_count = concurrency.min(specs.len()).max(1);
    let next_idx = Arc::new(AtomicUsize::new(0));
    let results: Arc<Mutex<Vec<Option<CheckOutcome>>>> =
        Arc::new(Mutex::new(vec![None; specs.len()]));
    let specs_arc = Arc::new(specs.to_vec());

    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let next = Arc::clone(&next_idx);
        let res = Arc::clone(&results);
        let list = Arc::clone(&specs_arc);
        handles.push(std::thread::spawn(move || loop {
            let idx = next.fetch_add(1, Ordering::Relaxed);
            if idx >= list.len() {
                break;
            }
            let outcome = run_single_check(&list[idx]);
            if let Ok(mut guard) = res.lock() {
                guard[idx] = Some(outcome);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }

    let mut guard = results.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .drain(..)
        .enumerate()
        .map(|(i, opt)| {
            opt.unwrap_or_else(|| CheckOutcome {
                id: specs[i].id.clone(),
                exit_code: None,
                timed_out: false,
                duration_secs: 0.0,
                combined_output: "worker thread failed".into(),
            })
        })
        .collect()
}

fn run_single_check(spec: &CheckSpec) -> CheckOutcome {
    let started = Instant::now();
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", &spec.cmd]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", &spec.cmd]);
        c
    };
    cmd.current_dir(&spec.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if std::env::var_os("CI").is_none() {
        cmd.env("CI", "1");
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CheckOutcome {
                id: spec.id.clone(),
                exit_code: None,
                timed_out: false,
                duration_secs: started.elapsed().as_secs_f64(),
                combined_output: format!("failed to spawn command: {e}"),
            };
        }
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_reader = std::thread::spawn(move || read_pipe_capped(stdout_pipe, 512 * 1024));
    let err_reader = std::thread::spawn(move || read_pipe_capped(stderr_pipe, 512 * 1024));

    let deadline = started + spec.timeout;
    let mut timed_out = false;
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    kill_child_tree(&mut child);
                    break None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                kill_child_tree(&mut child);
                break None;
            }
        }
    };

    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    let mut combined = String::new();
    if !stdout.trim().is_empty() {
        combined.push_str(stdout.trim_end());
    }
    if !stderr.trim().is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(stderr.trim_end());
    }

    CheckOutcome {
        id: spec.id.clone(),
        exit_code,
        timed_out,
        duration_secs: started.elapsed().as_secs_f64(),
        combined_output: combined,
    }
}

fn read_pipe_capped(pipe: Option<impl Read>, max_bytes: usize) -> String {
    let Some(pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let mut limited = pipe.take(max_bytes as u64);
    let _ = limited.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn kill_child_tree(child: &mut std::process::Child) {
    #[cfg(target_os = "windows")]
    {
        let pid = child.id().to_string();
        let mut tk = Command::new("taskkill");
        tk.args(["/PID", &pid, "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = tk.status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn format_outcomes(outcomes: &[CheckOutcome], compact_mode: bool) -> String {
    let passed = outcomes
        .iter()
        .filter(|o| !o.timed_out && o.exit_code == Some(0))
        .count();
    let failed = outcomes.len().saturating_sub(passed);
    let mut out = format!(
        "checks: {passed}/{} passed ({failed} failed)\n",
        outcomes.len()
    );

    let per_failure_budget = if failed > 0 {
        (MAX_INLINE_BYTES.saturating_sub(256) / failed).clamp(600, MAX_INLINE_BYTES)
    } else {
        MAX_INLINE_BYTES
    };

    for outcome in outcomes {
        let ok = !outcome.timed_out && outcome.exit_code == Some(0);
        if ok && compact_mode {
            out.push_str(&format!(
                "{}\tok · {:.1}s\n",
                outcome.id, outcome.duration_secs
            ));
            continue;
        }
        if ok {
            out.push_str(&format!(
                "=== {} (ok · {:.1}s) ===\n",
                outcome.id, outcome.duration_secs
            ));
            if !outcome.combined_output.is_empty() {
                out.push_str(&head_tail_fold_with_spill(
                    &outcome.combined_output,
                    MAX_INLINE_BYTES / outcomes.len().max(1),
                ));
                out.push('\n');
            }
            continue;
        }

        let status_label = if outcome.timed_out {
            format!(
                "TIMEOUT · {:.1}s (possible watch-mode hang; CI=1 was set — pass --run / --watchAll=false if needed)",
                outcome.duration_secs
            )
        } else {
            format!(
                "FAIL (exit {}) · {:.1}s",
                outcome
                    .exit_code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".into()),
                outcome.duration_secs
            )
        };
        out.push_str(&format!("=== {} · {} ===\n", outcome.id, status_label));
        if !outcome.combined_output.is_empty() {
            let filtered = if compact_mode {
                crate::cli_filter::filter_cli_output(None, &outcome.combined_output, None).text
            } else {
                outcome.combined_output.clone()
            };
            let folded = head_tail_fold_with_spill_raw(
                &filtered,
                &outcome.combined_output,
                per_failure_budget,
            );
            out.push_str(&folded);
            out.push('\n');
        }
    }

    if compact_mode && out.len() > MAX_INLINE_BYTES {
        head_tail_fold_with_spill(&out, MAX_INLINE_BYTES)
    } else {
        out.trim_end().to_string()
    }
}

fn head_tail_fold_with_spill(text: &str, max_bytes: usize) -> String {
    head_tail_fold_with_spill_raw(text, text, max_bytes)
}

fn head_tail_fold_with_spill_raw(display: &str, raw_for_spill: &str, max_bytes: usize) -> String {
    if display.len() <= max_bytes {
        return display.to_string();
    }
    let ticket = crate::cli_filter::save_spill_ticket(raw_for_spill);
    let marker = match ticket {
        Some(id) => format!(
            "\n... [folded; full output in @spill:{id} · use fs_read_range(path=\"@spill:{id}\")] ...\n"
        ),
        None => "\n... [folded output] ...\n".to_string(),
    };
    let avail = max_bytes.saturating_sub(marker.len());
    let head_budget = (avail * 55) / 100;
    let tail_budget = avail.saturating_sub(head_budget);
    let head = slice_utf8_prefix(display, head_budget);
    let tail = slice_utf8_suffix(display, tail_budget);
    format!("{head}{marker}{tail}")
}

fn slice_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn slice_utf8_suffix(s: &str, max_bytes: usize) -> &str {
    let mut start = s.len().saturating_sub(max_bytes);
    while start < s.len() && !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

pub(super) fn run_checks_high_risk_command(args: &Value) -> Option<String> {
    let arr = args.get("commands").and_then(Value::as_array)?;
    for item in arr {
        let cmd = item
            .as_str()
            .or_else(|| {
                item.get("cmd")
                    .or_else(|| item.get("command"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("");
        let (risk, _) = crate::approvals::classify_command_risk(cmd);
        if risk == crate::approvals::CommandRisk::High {
            return Some(cmd.to_string());
        }
    }
    None
}

pub(super) fn run_checks_schema() -> Value {
    json!({
        "name": "cockpit_run_checks",
        "description": "Run up to 12 independent workspace commands/tests in parallel with CI=1 injected by default, 1-line compact pass summaries, cli_filter + Head-Tail folding on failures, and @spill tickets for large outputs.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "working_dir": { "type": "string", "description": "Optional workspace root (defaults to current working dir)." },
                "concurrency": { "type": "integer", "minimum": 1, "maximum": 8, "description": "Max parallel commands (1..=8, default 4)." },
                "mode": { "type": "string", "enum": ["compact", "full"], "description": "'compact' (default) collapses passing commands to 1 line and head-tail folds failures; 'full' includes full outputs." },
                "commands": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 12,
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "string" },
                            "cmd": { "type": "string" },
                            "cwd": { "type": "string", "description": "Optional subdir inside workspace root." },
                            "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 300 }
                        },
                        "required": ["cmd"]
                    }
                }
            },
            "required": ["commands"]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_text(val: &Value) -> String {
        val["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    #[test]
    fn runs_multiple_commands_concurrently_collapses_ok_and_injects_ci() {
        let dir = std::env::temp_dir().join(format!("cockpit_run_checks_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let expected_ci = std::env::var("CI").unwrap_or_else(|_| "1".to_string());
        let ci_cmd = if cfg!(target_os = "windows") {
            format!("if \"%CI%\"==\"{expected_ci}\" (exit 0) else (echo NO_CI && exit 1)")
        } else {
            format!("[ \"$CI\" = \"{expected_ci}\" ]")
        };
        let args = json!({
            "working_dir": dir.to_string_lossy(),
            "concurrency": 3,
            "mode": "compact",
            "commands": [
                { "id": "a", "cmd": "echo alpha" },
                { "id": "b", "cmd": "echo beta" },
                { "id": "ci", "cmd": ci_cmd }
            ]
        });
        let res = handle_run_checks(&args);
        let text = extract_text(&res);
        assert!(text.contains("checks: 3/3 passed (0 failed)"), "got:\n{text}");
        assert!(text.contains("a\tok · "), "got:\n{text}");
        assert!(text.contains("b\tok · "), "got:\n{text}");
        assert!(text.contains("ci\tok · "), "got:\n{text}");
        assert!(!text.contains("alpha"), "compact pass should collapse stdout");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failure_uses_head_tail_folding_and_spill_ticket() {
        let mut long_log = String::from("ROOT_CAUSE_HEADER_LINE\n");
        for i in 0..450 {
            long_log.push_str(&format!("middle diagnostic noise line {i:04} padding_text_here\n"));
        }
        long_log.push_str("FINAL_SUMMARY_TAIL_LINE\n");

        let folded = head_tail_fold_with_spill(&long_log, 1200);
        assert!(folded.len() <= 1300, "len={}", folded.len());
        assert!(folded.contains("ROOT_CAUSE_HEADER_LINE"));
        assert!(folded.contains("FINAL_SUMMARY_TAIL_LINE"));
        assert!(folded.contains("@spill:"), "folded={folded}");
    }

    #[test]
    fn timeout_kills_process_and_reports_watch_mode_warning() {
        let dir = std::env::temp_dir().join(format!("cockpit_run_checks_to_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sleep_cmd = if cfg!(target_os = "windows") {
            "ping -n 6 127.0.0.1 >nul"
        } else {
            "sleep 5"
        };
        let args = json!({
            "working_dir": dir.to_string_lossy(),
            "commands": [
                { "id": "hang", "cmd": sleep_cmd, "timeout_secs": 1 }
            ]
        });
        let res = handle_run_checks(&args);
        let text = extract_text(&res);
        assert!(text.contains("checks: 0/1 passed (1 failed)"), "got:\n{text}");
        assert!(text.contains("TIMEOUT"), "got:\n{text}");
        assert!(text.contains("watch-mode"), "got:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_cwd_outside_workspace_root() {
        let dir = std::env::temp_dir().join(format!("cockpit_run_checks_esc_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let args = json!({
            "working_dir": dir.to_string_lossy(),
            "commands": [
                { "id": "esc", "cmd": "echo hi", "cwd": ".." }
            ]
        });
        let res = handle_run_checks(&args);
        assert_eq!(res.get("isError").and_then(Value::as_bool), Some(true));
        assert!(extract_text(&res).contains("escapes workspace root"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
