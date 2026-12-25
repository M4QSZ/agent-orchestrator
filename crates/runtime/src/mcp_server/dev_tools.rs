//! Herramientas MCP de desarrollo: LSP, pruebas selectivas, sondas, seguridad, docs y radar de diffs.

use super::*;

pub(super) fn handle_lsp(args: &Value) -> Value {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("status");
    match action {
        "status" => ok_text(crate::toon::encode_json_to_toon(&crate::lsp_client::status_report())),
        "shutdown" => {
            let n = crate::lsp_client::shutdown_all();
            ok_text(format!("Servidores LSP cerrados: {n}"))
        }
        _ => {
            let Some(raw_path) = args
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return err_text("Missing `path` for `cockpit_lsp`.".into());
            };
            let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
            let file_path = {
                let p = std::path::PathBuf::from(raw_path);
                if p.is_absolute() { p } else { root.join(p) }
            };
            let line = args.get("line").and_then(Value::as_u64).unwrap_or(1) as u32;
            let character = args.get("character").and_then(Value::as_u64).unwrap_or(1) as u32;
            match crate::lsp_client::query(action, &root, &file_path, line, character) {
                Ok(val) => ok_text(crate::toon::encode_json_to_toon(&val)),
                Err(e) => err_text(e),
            }
        }
    }
}

pub(super) fn handle_rts(args: &Value) -> Value {
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let run_id = std::env::var("COCKPIT_RUN_ID")
        .or_else(|_| std::env::var("COCKPIT_THREAD_ID"))
        .unwrap_or_else(|_| "default".into());
    if args.get("restore_green").and_then(Value::as_bool).unwrap_or(false) {
        return match crate::checkpoints::restore_green_snapshot(&root, &run_id) {
            Ok(msg) => ok_text(msg),
            Err(e) => err_text(e),
        };
    }
    let execute = args.get("run").and_then(Value::as_bool).unwrap_or(true);
    if !execute {
        return match crate::rts::select_tests_for_diff(&root) {
            Ok(plan) => ok_text(crate::toon::encode_json_to_toon(&json!({
                "changed_files": plan.changed_files,
                "commands": plan.commands,
                "lsp_targets": plan.lsp_targets,
            }))),
            Err(e) => err_text(e),
        };
    }
    match crate::rts::run_rts(&root) {
        Ok(report) => {
            let _ = crate::checkpoints::record_green_snapshot(&root, &run_id, "cockpit_rts");
            if let Some(first_cmd) = crate::rts::select_tests_for_diff(&root)
                .ok()
                .and_then(|p| p.commands.into_iter().next())
            {
                crate::telemetry::record_micro_skill(&root, "test", &first_cmd);
            }
            ok_text(report)
        }
        Err(report) => {
            if let Some(warn) = crate::checkpoints::check_regression_after_green(&root, &run_id, false) {
                err_text(format!("{report}\n\n[TerminationLagGuard] {warn}"))
            } else {
                err_text(report)
            }
        }
    }
}

pub(super) fn handle_retrace(args: &Value) -> Value {
    let Some(goal) = args
        .get("goal")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return err_text("Missing `goal` for `cockpit_retrace`.".into());
    };
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let proxy = router::detect_live_proxy_url();
    match crate::retrace::run_retrace(&root, goal, proxy.as_deref()) {
        Ok(report) => ok_text(report),
        Err(e) => err_text(e),
    }
}

/// SWE-grep / WarpGrep (#41): runs 1-16 search queries in parallel across Rust threads ($0),
/// deduplicates and ranks hits by file/line, warms PASTE speculative skeleton cache, and returns TOON.
pub(super) fn handle_compiled_flow(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    match action {
        "list" => {
            let flows = crate::compiled_ai::list_flows(&root);
            let rows: Vec<Vec<String>> = flows
                .iter()
                .map(|f| {
                    vec![
                        f.name.clone(),
                        f.hits.to_string(),
                        f.triggers.join("|"),
                        f.steps.len().to_string(),
                    ]
                })
                .collect();
            ok_text(crate::toon::encode_table(
                "compiled_flows",
                &["name", "hits", "triggers", "steps"],
                &rows,
            ))
        }
        "match" => {
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
            match crate::compiled_ai::match_flow(&root, prompt) {
                Some(f) => ok_text(serde_json::to_string_pretty(&f).unwrap_or_default()),
                None => ok_text("No compiled flow matched prompt.".into()),
            }
        }
        "run" => {
            let Some(name) = args.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `name` for `cockpit_compiled_flow(action:'run')`.".into());
            };
            match crate::compiled_ai::run_flow(&root, name) {
                Ok(report) => ok_text(report),
                Err(e) => err_text(e),
            }
        }
        "save" | "record" => {
            let Some(name) = args.get("name").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `name`.".into());
            };
            let triggers: Vec<String> = args
                .get("triggers")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let steps: Vec<crate::compiled_ai::CompiledStep> = args
                .get("steps")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            if action == "record" {
                match crate::compiled_ai::record_candidate_sequence(&root, name, triggers, steps) {
                    Ok(promoted) => ok_text(format!("Recorded candidate `{name}` (promoted={promoted}).")),
                    Err(e) => err_text(e),
                }
            } else {
                let flow = crate::compiled_ai::CompiledFlow {
                    name: name.to_string(),
                    description: args
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    triggers,
                    steps,
                    hits: 0,
                    last_ok_utc: 0,
                };
                match crate::compiled_ai::save_flow(&root, flow) {
                    Ok(()) => ok_text(format!("Saved compiled flow `{name}`.")),
                    Err(e) => err_text(e),
                }
            }
        }
        other => err_text(format!("Unknown action `{other}` for `cockpit_compiled_flow`.")),
    }
}

pub(super) fn handle_cartridge(args: &Value) -> Value {
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let max_bytes = args.get("max_bytes").and_then(Value::as_u64).unwrap_or(6_000) as usize;
    match crate::cartridge::build_or_load_cartridge(&root, max_bytes) {
        Ok(info) => ok_text(format!(
            "# Cartridge `{}` (fp={}, cache_hit={}, bytes={})\n{}",
            info.path.display(),
            info.fingerprint,
            info.cache_hit,
            info.bytes,
            info.content
        )),
        Err(e) => err_text(e),
    }
}


pub(super) fn handle_debug_probes(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    match action {
        "inject" => {
            let Some(path) = args.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `path` for `cockpit_debug_probes(inject)`.".into());
            };
            let Some(line) = args.get("line").and_then(Value::as_u64).map(|n| n as usize) else {
                return err_text("Missing `line` (1-based) for `cockpit_debug_probes(inject)`.".into());
            };
            let tag = args.get("tag").and_then(Value::as_str).unwrap_or("probe");
            let expr = args.get("expr").and_then(Value::as_str).unwrap_or("");
            let after = args.get("after").and_then(Value::as_bool).unwrap_or(true);
            match crate::debug_probes::inject_probe(std::path::Path::new(path), line, tag, expr, after) {
                Ok((inserted_at, code)) => {
                    crate::speculative_cache::invalidate_path(std::path::Path::new(path));
                    ok_text(format!("Injected probe at `{path}:{inserted_at}`:\n{code}"))
                }
                Err(e) => err_text(e),
            }
        }
        "list" => {
            let probes = crate::debug_probes::list_probes(&root);
            let rows: Vec<Vec<String>> = probes
                .iter()
                .map(|p| vec![p.file.clone(), p.line.to_string(), p.text.clone()])
                .collect();
            ok_text(crate::toon::encode_table(
                "debug_probes",
                &["file", "line", "code"],
                &rows,
            ))
        }
        "clean" => match crate::debug_probes::clean_probes(&root) {
            Ok(rep) => {
                for f in &rep.touched_files {
                    crate::speculative_cache::invalidate_path(&root.join(f));
                }
                ok_text(format!(
                    "Cleaned {} probe(s) across {} file(s): {}",
                    rep.probes_removed,
                    rep.files_cleaned,
                    if rep.touched_files.is_empty() {
                        "none".into()
                    } else {
                        rep.touched_files.join(", ")
                    }
                ))
            }
            Err(e) => err_text(e),
        },
        other => err_text(format!("Unknown action `{other}` for `cockpit_debug_probes`.")),
    }
}

pub(super) fn handle_skills_sync(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let sync_dir = crate::skills_sync::default_sync_dir();
    match action {
        "status" => ok_text(crate::skills_sync::sync_status(&sync_dir)),
        "init" => {
            let url = args.get("remote_url").and_then(Value::as_str);
            match crate::skills_sync::init_sync_repo(&sync_dir, url) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "push" => match crate::skills_sync::push_sync(&root, &sync_dir) {
            Ok(msg) => ok_text(msg),
            Err(e) => err_text(e),
        },
        "pull" => match crate::skills_sync::pull_sync(&root, &sync_dir) {
            Ok(msg) => ok_text(msg),
            Err(e) => err_text(e),
        },
        "spec" => {
            let feature = args.get("feature").and_then(Value::as_str).unwrap_or("");
            match crate::skills_sync::scaffold_spec(&root, feature) {
                Ok(dir) => ok_text(format!(
                    "Spec-Driven scaffold ready at `{}` (`requirements.md`, `design.md`, `tasks.md`). Fill & approve before coding.",
                    dir.display()
                )),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!("Unknown action `{other}` for `cockpit_skills_sync`.")),
    }
}

pub(super) fn handle_security_scan(args: &Value) -> Value {
    let cmd = args.get("command").and_then(Value::as_str);
    let text = args.get("text").and_then(Value::as_str);
    let mut out = serde_json::Map::new();
    if let Some(c) = cmd {
        out.insert("command_risk".into(), json!(crate::hooks::score_command_risk(c)));
    }
    if let Some(t) = text {
        let findings = crate::hooks::scan_tool_poisoning(t);
        out.insert("poisoning_detected".into(), json!(!findings.is_empty()));
        out.insert("poisoning_findings".into(), json!(findings));
    }
    if out.is_empty() {
        return err_text("Pass `command` and/or `text` to `cockpit_security_scan`.".into());
    }
    ok_text(serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default())
}


pub(super) fn handle_docs_lookup(args: &Value) -> Value {
    let Some(pkg) = args.get("package").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
        return err_text("Missing `package` for `cockpit_docs_lookup`.".into());
    };
    let Some(sym) = args.get("symbol").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
        return err_text("Missing `symbol` for `cockpit_docs_lookup`.".into());
    };
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let max_hits = args.get("max_hits").and_then(Value::as_u64).unwrap_or(8) as usize;
    match crate::docs_lookup::lookup_installed_docs(&root, pkg, sym, max_hits) {
        Ok(res) => {
            let mut out = format!(
                "# Docs `{}` v{} ({}, {} hit(s))\n",
                res.package,
                res.version.as_deref().unwrap_or("installed"),
                res.source_root,
                res.hits.len()
            );
            for h in res.hits {
                out.push_str(&format!("\n## {}:{}\n```text\n{}\n```\n", h.file, h.line, h.snippet));
            }
            ok_text(out)
        }
        Err(e) => err_text(e),
    }
}

pub(super) fn handle_diff_radar(args: &Value) -> Value {
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let hunks_res = if let Some(diff) = args.get("diff").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        Ok(crate::diff_radar::score_unified_diff(diff, &std::collections::HashMap::new()))
    } else {
        crate::diff_radar::analyze_repo_diff(&root)
    };
    match hunks_res {
        Ok(hunks) => {
            let rows: Vec<Vec<String>> = hunks
                .iter()
                .map(|h| {
                    vec![
                        h.score.to_string(),
                        h.level.clone(),
                        h.file.clone(),
                        h.header.clone(),
                        format!("+{}/-{}", h.added_lines, h.removed_lines),
                        h.reasons.join("; "),
                    ]
                })
                .collect();
            ok_text(crate::toon::encode_table(
                "diff_radar",
                &["score", "level", "file", "hunk", "delta", "reasons"],
                &rows,
            ))
        }
        Err(e) => err_text(e),
    }
}


pub(super) fn handle_style_profile(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("distill");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    if action == "read" {
        let p = root.join(".cockpit").join("rules").join("style.md");
        return match std::fs::read_to_string(&p) {
            Ok(txt) => ok_text(txt),
            Err(_) => ok_text("No style profile generated yet; call action='distill'.".into()),
        };
    }
    match crate::telemetry::distill_style_profile_from_disk(&root) {
        Ok(md) => ok_text(md),
        Err(e) => err_text(e),
    }
}

