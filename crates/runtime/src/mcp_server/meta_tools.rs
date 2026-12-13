//! Metaherramientas MCP (`cockpit_tool_search`, `cockpit_batch`) y mensajería entre sesiones.

use super::*;

pub(super) fn handle_tool_search(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let summary_only = args
        .get("summary_only")
        .and_then(Value::as_bool)
        .unwrap_or(query.is_empty());
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(if summary_only { 80 } else { 5 })
        .clamp(1, 100) as usize;
    let all = search_catalog(allow_pc_control, depth);
    // A named lookup should not include unrelated tools which happen to
    // mention the name in a description or share its prefix.
    if !summary_only && let Some(tool) = all.iter().find(|t| t["name"] == query.as_str()) {
        return ok_text(serde_json::to_string(&[tool]).unwrap_or_default());
    }
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let mut scored: Vec<(usize, &Value)> = all
        .iter()
        .filter_map(|tool| {
            if tokens.is_empty() {
                return Some((1, tool));
            }
            let name = tool["name"].as_str().unwrap_or("").to_ascii_lowercase();
            let desc = tool["description"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase();
            let score = tokens.iter().fold(0usize, |acc, tok| {
                acc + usize::from(name.contains(tok)) * 3 + usize::from(desc.contains(tok))
            });
            (score > 0).then_some((score, tool))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    if summary_only {
        let rows: Vec<Vec<String>> = scored
            .into_iter()
            .take(limit)
            .map(|(_, t)| {
                let name = t["name"].as_str().unwrap_or("").to_string();
                let short_desc: String = t["description"]
                    .as_str()
                    .unwrap_or("")
                    .split_whitespace()
                    .take(8)
                    .collect::<Vec<_>>()
                    .join(" ");
                vec![name, short_desc]
            })
            .collect();
        return ok_text(crate::toon::encode_table(
            "tools_l1",
            &["tool", "brief"],
            &rows,
        ));
    }
    let matches: Vec<&Value> = scored.into_iter().take(limit).map(|(_, t)| t).collect();
    ok_text(serde_json::to_string(&matches).unwrap_or_default())
}

pub(super) fn handle_batch(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let Some(steps) = args.get("steps").and_then(Value::as_array) else {
        return err_text("Missing `steps` array".into());
    };
    if steps.is_empty() {
        return err_text("`steps` cannot be empty".into());
    }
    const MAX_BATCH_STEPS: usize = 12;
    if steps.len() > MAX_BATCH_STEPS {
        return err_text(format!(
            "Batch exceeds the limit of {MAX_BATCH_STEPS} steps (received {}). No steps executed.",
            steps.len()
        ));
    }
    let stop_on_error = args.get("stop_on_error").and_then(Value::as_bool).unwrap_or(true);
    const MAX_TOTAL_CHARS: usize = 8_192;

    struct BatchStepIn {
        idx: usize,
        tool: String,
        step_id: String,
        step_args: Value,
        max_chars: usize,
        canon_path: Option<String>,
    }

    struct BatchStepOut {
        tool: String,
        canon_path: Option<String>,
        label: String,
        clipped: String,
        is_err: bool,
    }

    let mut parsed: Vec<BatchStepIn> = Vec::new();
    for (idx, step) in steps.iter().enumerate() {
        let tool = step.get("tool").and_then(Value::as_str).unwrap_or("");
        if tool.is_empty() || tool == "cockpit_batch" {
            return err_text(format!("Invalid batch step tool `{tool}`"));
        }
        let step_id = step.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let step_args = step.get("args").cloned().unwrap_or_else(|| json!({}));
        let max_chars = step.get("max_chars").and_then(Value::as_u64).unwrap_or(1_800) as usize;
        let canon_path = step_args.get("path").and_then(Value::as_str).map(|p| {
            std::fs::canonicalize(p)
                .map(|c| c.to_string_lossy().to_string())
                .unwrap_or_else(|_| p.to_string())
        });
        parsed.push(BatchStepIn {
            idx,
            tool: tool.to_string(),
            step_id,
            step_args,
            max_chars,
            canon_path,
        });
    }

    let format_step = |step: BatchStepIn, res: Value| -> BatchStepOut {
        let is_err = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let text = res["content"][0]["text"].as_str().unwrap_or("");
        let filtered_buf;
        let effective = if text.len() > 1_200
            && matches!(
                step.tool.as_str(),
                "cockpit_terminal_status" | "pc_run_command_queued" | "cockpit_self_rebuild"
            )
        {
            let f = crate::cli_filter::filter_cli_output(Some(&step.tool), text, Some(step.max_chars));
            crate::telemetry::record_token_saving("cli_filter", text.len(), f.text.len(), &step.tool);
            filtered_buf = f.text;
            filtered_buf.as_str()
        } else {
            text
        };
        let clipped: String = effective.chars().take(step.max_chars).collect();
        let label = if step.step_id.is_empty() {
            format!("#{} {}", step.idx + 1, step.tool)
        } else {
            format!("{} ({})", step.step_id, step.tool)
        };
        BatchStepOut {
            tool: step.tool,
            canon_path: step.canon_path,
            label,
            clipped,
            is_err,
        }
    };

    let mut results: Vec<BatchStepOut> = Vec::new();
    let mut aborted_err = false;
    let mut i = 0usize;
    let mut iter_steps = parsed.into_iter().peekable();
    while let Some(first) = iter_steps.next() {
        let _ = i;
        if first.tool == "cockpit_delegate_agent"
            && iter_steps.peek().is_some_and(|next| next.tool == "cockpit_delegate_agent")
        {
            // Run consecutive `cockpit_delegate_agent` steps in parallel (bounded by `resource_guard` slots)
            // while preserving original step order in the returned batch report.
            let mut group = vec![first];
            while iter_steps.peek().is_some_and(|next| next.tool == "cockpit_delegate_agent") {
                if let Some(next) = iter_steps.next() {
                    group.push(next);
                }
            }
            let handles: Vec<_> = group
                .into_iter()
                .map(|step| {
                    std::thread::spawn(move || {
                        let res = call_tool_with_depth(&step.tool, &step.step_args, allow_pc_control, depth);
                        (step, res)
                    })
                })
                .collect();
            let mut any_err = false;
            for h in handles {
                if let Ok((step, res)) = h.join() {
                    let out = format_step(step, res);
                    if out.is_err {
                        any_err = true;
                    }
                    results.push(out);
                }
            }
            if any_err && stop_on_error {
                aborted_err = true;
                break;
            }
            i += 1;
            continue;
        }
        let res = call_tool_with_depth(&first.tool, &first.step_args, allow_pc_control, depth);
        let out = format_step(first, res);
        let is_err = out.is_err;
        results.push(out);
        if is_err && stop_on_error {
            aborted_err = true;
            break;
        }
        i += 1;
    }

    // Observation pruning: if a later `fs_patch` succeeded on file X, collapse earlier read steps on X.
    for patch_idx in 0..results.len() {
        if results[patch_idx].tool == "fs_patch"
            && !results[patch_idx].is_err
            && let Some(patched_path) = results[patch_idx].canon_path.clone()
        {
            for prev in &mut results[..patch_idx] {
                if !prev.is_err
                    && matches!(prev.tool.as_str(), "fs_read_range" | "fs_skeleton")
                    && prev.canon_path.as_deref() == Some(patched_path.as_str())
                {
                    prev.clipped = format!(
                        "[Colapsado: lectura previa reemplazada por fs_patch exitoso en paso #{}]",
                        patch_idx + 1
                    );
                }
            }
        }
    }

    let mut out = String::new();
    for item in results {
        let entry = format!("== {} ==\n{}\n", item.label, item.clipped);
        if out.len() + entry.len() > MAX_TOTAL_CHARS {
            let rem = MAX_TOTAL_CHARS.saturating_sub(out.len());
            out.push_str(&entry.chars().take(rem).collect::<String>());
            out.push_str("\n...[batch output capped at 8KB]");
            break;
        }
        out.push_str(&entry);
    }
    if aborted_err {
        err_text(out)
    } else {
        ok_text(out)
    }
}


pub(super) fn current_thread_identity() -> String {
    std::env::var("COCKPIT_THREAD_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("pid:{}", std::process::id()))
}

pub(super) fn handle_list_peers() -> serde_json::Value {
    let own = current_thread_identity();
    let peers: Vec<serde_json::Value> = crate::coordination::active_sessions()
        .into_iter()
        .map(|s| {
            json!({
                "thread_id": s.thread_id,
                "run_id": s.run_id,
                "engine": s.engine,
                "model": s.model,
                "working_dir": s.working_dir,
                "modified_files": s.modified_files,
                "self": s.thread_id == own,
            })
        })
        .collect();
    let locks = crate::coordination::active_file_locks();
    let inbox = crate::coordination::read_peer_messages(&own, false);
    ok_text(
        serde_json::to_string_pretty(&json!({
            "self_thread": own,
            "peers": peers,
            "file_locks": locks,
            "inbox_pending": inbox,
        }))
        .unwrap_or_else(|_| "{}".into()),
    )
}

pub(super) fn handle_message_peer(args: &serde_json::Value) -> serde_json::Value {
    let own = current_thread_identity();
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("send");
    match action {
        "read" | "consume" => {
            let msgs = crate::coordination::read_peer_messages(&own, action == "consume");
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "thread": own,
                    "consumed": action == "consume",
                    "messages": msgs,
                }))
                .unwrap_or_else(|_| "[]".into()),
            )
        }
        _ => {
            let Some(to) = args.get("to_thread").and_then(|v| v.as_str()) else {
                return err_text("Missing `to_thread` for action=send".into());
            };
            let Some(body) = args.get("body").and_then(|v| v.as_str()) else {
                return err_text("Missing `body` for action=send".into());
            };
            let kind_raw = args.get("kind").and_then(|v| v.as_str()).unwrap_or("note").trim();
            let kind = match kind_raw.to_ascii_lowercase().as_str() {
                "note" => "note",
                "handoff" => "handoff",
                "lock_request" => "lock_request",
                "steer" => {
                    return err_text(
                        "Security policy: `kind: \"steer\"` is reserved for live user corrections and cannot be sent by peer agents."
                            .into(),
                    );
                }
                other => {
                    return err_text(format!(
                        "Invalid peer message `kind`: `{other}`. Allowed kinds: `note`, `handoff`, `lock_request`."
                    ));
                }
            };
            match crate::coordination::send_peer_message(&own, to, kind, body) {
                Ok(msg) => ok_text(format!(
                    "Peer message `{}` delivered to `{}` ({}).",
                    msg.id, msg.to_thread, msg.kind
                )),
                Err(e) => err_text(e),
            }
        }
    }
}

#[cfg(test)]
#[test]
fn batch_accepts_twelve_steps_and_rejects_thirteen_before_dispatch() {
    let step = json!({"tool":"cockpit_tool_search","args":{"query":"fs_tree"},"max_chars":32});
    let mut steps = vec![step; 12];
    let accepted = handle_batch(&json!({"steps": steps}), false, 0);
    assert!(accepted.get("isError").is_none());
    assert!(accepted["content"][0]["text"].as_str().unwrap().contains("#12 cockpit_tool_search"));

    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("unexpected.txt");
    steps.insert(0, json!({
        "tool": "fs_patch",
        "args": { "path": marker, "target": "", "replacement": "unexpected" }
    }));
    let rejected = handle_batch(&json!({"steps": steps, "stop_on_error": false}), false, 0);
    assert_eq!(rejected["isError"], true);
    assert!(rejected["content"][0]["text"].as_str().unwrap().contains("12"));
    assert!(!marker.exists());
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    fn search(query: &str, pc: bool, depth: u32) -> Vec<Value> {
        let result = handle_tool_search(&json!({"query":query}), pc, depth);
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn document_discovery_tracks_read_only_profile_and_cache() {
        let editable = search("cockpit_doc", false, 0);
        let props = &editable[0]["inputSchema"]["properties"];
        assert_eq!(props["action"]["enum"], json!(["index", "read_range", "export_xlsx"]));
        assert!(props["rows"].is_object());

        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            let full = tool_definitions_for_depth_full(false, 0);
            let doc = full.iter().find(|t| t["name"] == "cockpit_doc").unwrap();
            let cached = search("cockpit_doc", false, 0);
            for schema in [doc, &cached[0]] {
                let props = &schema["inputSchema"]["properties"];
                assert_eq!(props["action"]["enum"], json!(["index", "read_range"]));
                assert_eq!(schema["annotations"]["readOnlyHint"], true);
                assert!(!schema.to_string().contains("export_xlsx"));
                for key in ["sheet", "headers", "rows"] {
                    assert!(props.get(key).is_none());
                }
            }
        });
        assert_eq!(search("cockpit_doc", false, 0), editable);
    }

    #[test]
    fn exact_lookup_returns_only_one_intact_schema_and_keywords_still_rank() {
        let catalog = minify_tool_definitions(tool_definitions_for_depth_full(true, 0));
        for name in ["cockpit_doc", "pc_screenshot", "pc_ui_tree", "cluster"] {
            let expected = catalog.iter().find(|tool| tool["name"] == name).unwrap();
            let query = format!("  {} ", name.to_ascii_uppercase());
            assert_eq!(search(&query, true, 0), vec![expected.clone()]);
        }
        let related = search("cockpit_do", true, 0);
        assert!(related.iter().any(|t| t["name"] == "cockpit_doc"));
        assert!(related.iter().any(|t| t["name"] == "cockpit_docs_lookup"));
        let only_one = handle_tool_search(&json!({"query":"cockpit_do","limit":1}), true, 0);
        let schemas: Vec<Value> =
            serde_json::from_str(only_one["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(schemas.len(), 1);
        let briefs =
            handle_tool_search(&json!({"query":"cockpit_doc","summary_only":true}), true, 0);
        assert!(
            briefs["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("cockpit_docs_lookup")
        );
    }

    #[test]
    fn cached_discovery_respects_pc_read_only_remote_and_coordinator_boundaries() {
        assert_eq!(search("pc_ui_tree", true, 0).len(), 1);
        assert!(search("pc_ui_tree", false, 0).is_empty());
        assert_eq!(search("fs_patch", true, 0).len(), 1);
        with_permission_profile_for_test(
            orchestrator_core::PermissionProfile::SafeReadOnly,
            || {
                assert!(search("pc_ui_tree", true, 0).is_empty());
                assert!(search("fs_patch", true, 0).is_empty());
                let options = &search("cockpit_settings", true, 0)[0]["inputSchema"]["properties"];
                assert_eq!(options.as_object().unwrap().len(), 2);
                assert_eq!(
                    options["action"]["enum"],
                    json!(["get", "list_themes", "project_get", "rule_list"])
                );
                assert!(options.get("theme_preset").is_none());
            },
        );
        assert!(
            search("cockpit_settings", true, 0)[0]["inputSchema"]["properties"]
                .get("theme_preset")
                .is_some()
        );
        with_remote_run_for_test(true, || {
            let remote = search_catalog(true, 0);
            assert!(
                remote
                    .iter()
                    .all(|t| remote_tool_allowed(t["name"].as_str().unwrap()))
            );
            assert!(search("cluster", true, 0).is_empty());
            assert!(search("fs_patch", true, 0).is_empty());
            assert_eq!(search("fs_fast_context", true, 0).len(), 1);
        });
        TEST_COORDINATOR.with(|flag| {
            flag.set(true);
            let delegated = search("cockpit_delegate_agent", true, 0);
            flag.set(false);
            assert_eq!(delegated.len(), 1);
            assert_eq!(delegated[0]["name"], "cockpit_delegate_agent");
            assert!(search("cockpit_delegate_agent", true, 0).is_empty());
        });
    }

    #[test]
    fn delegates_discover_parallel_search_and_only_private_task_options() {
        let parent = search("cockpit_tasks", false, 0);
        assert!(
            parent[0]["inputSchema"]["properties"]
                .get("wait_secs")
                .is_some()
        );
        let nested = search("cockpit_tasks", false, 1);
        let props = &nested[0]["inputSchema"]["properties"];
        assert!(props.get("wait_secs").is_none() && props.get("ids").is_none());
        assert!(props.get("id").is_some() && props.get("tasks").is_some());
        assert!(
            nested[0]["description"]
                .as_str()
                .unwrap()
                .contains("in-memory")
        );
        assert!(
            serde_json::to_vec(&nested).unwrap().len() < serde_json::to_vec(&parent).unwrap().len()
        );
        assert_eq!(
            search("fs_fast_context", false, 1),
            search("fs_fast_context", false, 0)
        );
        assert_eq!(search("fs_fast_context", false, 1).len(), 1);
        assert!(search("cockpit_delegate_agent", false, 1).is_empty());
    }
}
