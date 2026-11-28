//! Compiled AI (#32): 0-token deterministic workflow compiler & executor.
//!
//! Stores promoted deterministic workflows in `<project_root>/.cockpit/compiled_flows.json`
//! and auto-promotes repeated candidate sequences once they reach 2 occurrences.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::workspace_state::atomic_write_bytes;

const PROMOTION_THRESHOLD: u32 = 2;
const MAX_STEP_OUTPUT_CHARS: usize = 1_200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompiledStep {
    Shell { cmd: String },
    Rts,
    LspDiagnostics { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledFlow {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub steps: Vec<CompiledStep>,
    #[serde(default)]
    pub hits: u32,
    #[serde(default)]
    pub last_ok_utc: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledFlowsStore {
    #[serde(default)]
    pub flows: Vec<CompiledFlow>,
    #[serde(default)]
    pub candidates: HashMap<String, u32>,
}

fn store_path(project_root: &Path) -> PathBuf {
    project_root.join(".cockpit").join("compiled_flows.json")
}

fn load_store(project_root: &Path) -> CompiledFlowsStore {
    let path = store_path(project_root);
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_store(project_root: &Path, store: &CompiledFlowsStore) -> Result<(), String> {
    let path = store_path(project_root);
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|e| format!("failed to serialize compiled_flows.json: {e}"))?;
    atomic_write_bytes(&path, &bytes)
}

fn normalize_triggers(triggers: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for t in triggers {
        let trimmed = t.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn truncate_output(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    format!("{prefix}…")
}

/// Lists all compiled deterministic workflows stored for `project_root`.
pub fn list_flows(project_root: &Path) -> Vec<CompiledFlow> {
    load_store(project_root).flows
}

/// Saves or updates a compiled workflow atomically in `<project_root>/.cockpit/compiled_flows.json`.
pub fn save_flow(project_root: &Path, mut flow: CompiledFlow) -> Result<(), String> {
    flow.name = flow.name.trim().to_string();
    if flow.name.is_empty() {
        return Err("compiled flow name cannot be empty".to_string());
    }
    flow.triggers = normalize_triggers(flow.triggers);

    let mut store = load_store(project_root);
    if let Some(existing) = store
        .flows
        .iter_mut()
        .find(|f| f.name.eq_ignore_ascii_case(&flow.name))
    {
        *existing = flow;
    } else {
        store.flows.push(flow);
    }
    save_store(project_root, &store)
}

/// Records an occurrence of a candidate workflow sequence.
/// Once its count reaches 2, auto-promotes it into `flows` and returns `Ok(true)`.
pub fn record_candidate_sequence(
    project_root: &Path,
    name: &str,
    triggers: Vec<String>,
    steps: Vec<CompiledStep>,
) -> Result<bool, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("candidate workflow name cannot be empty".to_string());
    }
    if steps.is_empty() {
        return Err("candidate workflow must contain at least one step".to_string());
    }

    let mut store = load_store(project_root);
    let count = store
        .candidates
        .entry(clean_name.to_string())
        .and_modify(|c| *c = c.saturating_add(1))
        .or_insert(1);
    let promoted = *count >= PROMOTION_THRESHOLD;

    if promoted {
        let clean_triggers = normalize_triggers(triggers);
        if let Some(existing) = store
            .flows
            .iter_mut()
            .find(|f| f.name.eq_ignore_ascii_case(clean_name))
        {
            existing.triggers = clean_triggers;
            existing.steps = steps;
        } else {
            store.flows.push(CompiledFlow {
                name: clean_name.to_string(),
                description: format!("Auto-promoted deterministic flow `{clean_name}`"),
                triggers: clean_triggers,
                steps,
                hits: 0,
                last_ok_utc: 0,
            });
        }
    }

    save_store(project_root, &store)?;
    Ok(promoted)
}

/// Finds the best compiled flow whose trigger matches `prompt` (case-insensitive).
pub fn match_flow(project_root: &Path, prompt: &str) -> Option<CompiledFlow> {
    let needle = prompt.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }

    let store = load_store(project_root);
    store
        .flows
        .into_iter()
        .filter_map(|flow| {
            let best_trigger_len = flow
                .triggers
                .iter()
                .map(|t| t.trim().to_ascii_lowercase())
                .filter(|t| !t.is_empty() && needle.contains(t.as_str()))
                .map(|t| t.len())
                .max()?;
            Some((best_trigger_len, flow.hits, flow))
        })
        .max_by_key(|(trigger_len, hits, _)| (*trigger_len, *hits))
        .map(|(_, _, flow)| flow)
}

fn run_shell_step(project_root: &Path, cmd_str: &str) -> (bool, String) {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd_str]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", cmd_str]);
        c
    };
    cmd.current_dir(project_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    match cmd.output() {
        Ok(out) => {
            let ok = out.status.success();
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = match (stdout.trim().is_empty(), stderr.trim().is_empty()) {
                (true, true) => String::new(),
                (false, true) => stdout.into_owned(),
                (true, false) => stderr.into_owned(),
                (false, false) => format!("{}\n{}", stdout.trim(), stderr.trim()),
            };
            let snippet = truncate_output(&combined, MAX_STEP_OUTPUT_CHARS);
            let status_tag = if ok { "OK" } else { "FAIL" };
            let detail = if snippet.is_empty() {
                format!("[{status_tag}] shell `{cmd_str}`")
            } else {
                format!("[{status_tag}] shell `{cmd_str}`\n{snippet}")
            };
            (ok, detail)
        }
        Err(e) => (false, format!("[FAIL] shell `{cmd_str}`: {e}")),
    }
}

/// Runs a compiled workflow deterministically (0 LLM tokens), increments `hits`,
/// updates `last_ok_utc` on full success, persists the store, and returns a compact report.
pub fn run_flow(project_root: &Path, name: &str) -> Result<String, String> {
    let clean_name = name.trim();
    let mut store = load_store(project_root);
    let Some(idx) = store
        .flows
        .iter()
        .position(|f| f.name == clean_name)
        .or_else(|| {
            store
                .flows
                .iter()
                .position(|f| f.name.eq_ignore_ascii_case(clean_name))
        })
    else {
        return Err(format!("compiled flow `{clean_name}` not found"));
    };

    let steps = store.flows[idx].steps.clone();
    let flow_name = store.flows[idx].name.clone();
    let mut report_lines = Vec::with_capacity(steps.len() + 1);
    let mut all_ok = true;

    for (i, step) in steps.iter().enumerate() {
        let step_num = i + 1;
        match step {
            CompiledStep::Shell { cmd } => {
                let (ok, detail) = run_shell_step(project_root, cmd);
                if !ok {
                    all_ok = false;
                }
                report_lines.push(format!("{step_num}. {detail}"));
            }
            CompiledStep::Rts => match crate::rts::run_rts(project_root) {
                Ok(out) => {
                    let snippet = truncate_output(&out, MAX_STEP_OUTPUT_CHARS);
                    report_lines.push(format!("{step_num}. [OK] rts\n{snippet}"));
                }
                Err(err) => {
                    all_ok = false;
                    let snippet = truncate_output(&err, MAX_STEP_OUTPUT_CHARS);
                    report_lines.push(format!("{step_num}. [FAIL] rts: {snippet}"));
                }
            },
            CompiledStep::LspDiagnostics { path } => {
                let target = project_root.join(path);
                match crate::lsp_client::query("diagnostics", project_root, &target, 1, 1) {
                    Ok(val) => {
                        let rendered = serde_json::to_string(&val).unwrap_or_default();
                        let snippet = truncate_output(&rendered, MAX_STEP_OUTPUT_CHARS);
                        report_lines.push(format!(
                            "{step_num}. [OK] lsp_diagnostics `{path}`\n{snippet}"
                        ));
                    }
                    Err(err) => {
                        all_ok = false;
                        let snippet = truncate_output(&err, MAX_STEP_OUTPUT_CHARS);
                        report_lines.push(format!(
                            "{step_num}. [FAIL] lsp_diagnostics `{path}`: {snippet}"
                        ));
                    }
                }
            }
        }
    }

    let flow = &mut store.flows[idx];
    flow.hits = flow.hits.saturating_add(1);
    if all_ok {
        flow.last_ok_utc = chrono::Utc::now().timestamp();
    }
    let hits = flow.hits;
    save_store(project_root, &store)?;

    let status = if all_ok { "OK" } else { "FAILED" };
    let mut header = format!("CompiledFlow `{flow_name}` [{status}] (hits: {hits})");
    if !report_lines.is_empty() {
        header.push('\n');
        header.push_str(&report_lines.join("\n"));
    }
    Ok(header)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_promotion_at_two_hits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let steps = vec![CompiledStep::Rts];
        let triggers = vec!["quick verify".to_string(), "check diff".to_string()];

        let first = record_candidate_sequence(
            dir.path(),
            "quick-verify",
            triggers.clone(),
            steps.clone(),
        )
        .expect("first record");
        assert!(!first, "first occurrence must not promote yet");
        assert!(list_flows(dir.path()).is_empty());

        let second =
            record_candidate_sequence(dir.path(), "quick-verify", triggers, steps.clone())
                .expect("second record");
        assert!(second, "second occurrence must auto-promote");

        let flows = list_flows(dir.path());
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].name, "quick-verify");
        assert_eq!(flows[0].steps, steps);
    }

    #[test]
    fn trigger_matching_is_case_insensitive_and_prefers_specific() {
        let dir = tempfile::tempdir().expect("tempdir");
        save_flow(
            dir.path(),
            CompiledFlow {
                name: "general".to_string(),
                description: "General check".to_string(),
                triggers: vec!["check".to_string()],
                steps: vec![CompiledStep::Rts],
                hits: 5,
                last_ok_utc: 0,
            },
        )
        .expect("save general");
        save_flow(
            dir.path(),
            CompiledFlow {
                name: "lsp-check".to_string(),
                description: "LSP check".to_string(),
                triggers: vec!["check diagnostics".to_string()],
                steps: vec![CompiledStep::LspDiagnostics {
                    path: "src/lib.rs".to_string(),
                }],
                hits: 1,
                last_ok_utc: 0,
            },
        )
        .expect("save lsp-check");

        let matched =
            match_flow(dir.path(), "Please CHECK DIAGNOSTICS on the repo").expect("should match");
        assert_eq!(matched.name, "lsp-check");

        assert!(match_flow(dir.path(), "unrelated request").is_none());
    }

    #[test]
    fn flow_persistence_and_run_flow_updates_hits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let flow = CompiledFlow {
            name: "echo-ok".to_string(),
            description: "Deterministic echo".to_string(),
            triggers: vec!["ping flow".to_string()],
            steps: vec![CompiledStep::Shell {
                cmd: "echo compiled_ok".to_string(),
            }],
            hits: 0,
            last_ok_utc: 0,
        };
        save_flow(dir.path(), flow).expect("save_flow");

        let loaded = list_flows(dir.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "echo-ok");

        let report = run_flow(dir.path(), "echo-ok").expect("run_flow");
        assert!(report.contains("compiled_ok"));
        assert!(report.contains("[OK]"));

        let after = list_flows(dir.path());
        assert_eq!(after[0].hits, 1);
        assert!(after[0].last_ok_utc > 0);
    }
}
