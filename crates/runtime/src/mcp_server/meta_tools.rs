//! Metaherramientas MCP (`cockpit_tool_search`, `cockpit_batch`) y mensajería entre sesiones.

use super::*;

// Match everyday desktop/file requests even when the engine searches in Spanish.
pub(super) fn discovery_terms(name: &str) -> &'static str {
    match name {
        "pc_screenshot" => "captura capturas pantalla screenshot screen grab image imagen",
        "pc_ui_tree" => "accesibilidad inspeccionar controles botones interfaz ui tree accessibility",
        "pc_act" => "clic click control pulsar escribir interactuar",
        "pc_launch_app" => "abrir iniciar lanzar programa apps aplicaciones open launch",
        "pc_list_windows" => "listar ventanas abiertas apps windows running",
        "pc_focus_window" => "enfocar activar ventana focus",
        "pc_mouse" => "ratón raton mouse scroll arrastrar",
        "pc_keyboard" => "teclado teclas atajos keyboard",
        "fs_read_range" => "leer archivo archivos contenido líneas lineas read files",
        "fs_tree" => "listar carpeta directorio carpetas árbol directory",
        "fs_search" => "buscar texto archivos find grep",
        "fs_patch" => "editar modificar guardar archivo crear parche write edit",
        "fs_graph" => "grafo graph graphify hubs path neighbors imports dependencias arquitectura dependencies",
        "pc_run_command_queued" => "terminal ejecutar comando compilar cola build shell",
        "cockpit_list_connections" => "conexiones puentes integraciones conectores bridges",
        "cockpit_chats" => "chats hilos conversaciones leer enviar listar threads messages",
        "cockpit_relay" => "relay bucle ping-pong encadenar loop orquestar chats",
        _ => "",
    }
}

// Screenshots return an image first, followed by dimensions and origin. Keep the
// original media blocks outside text truncation and out of the reference parser.
pub(super) fn operation_content(mut result: Value) -> (String, Vec<Value>) {
    let mut media = Vec::new();
    let mut text = Vec::new();
    if let Some(blocks) = result["content"].as_array_mut() {
        for block in blocks.drain(..) {
            match block["type"].as_str() {
                Some("image" | "audio") => media.push(block),
                _ => if let Some(s) = block["text"].as_str() { text.push(s.to_owned()); }
            }
        }
    }
    (text.join("\n"), media)
}

pub(super) fn with_media(mut result: Value, media: Vec<Value>) -> Value {
    if let Some(content) = result["content"].as_array_mut() {
        content.extend(media);
    }
    result
}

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
                    + usize::from(discovery_terms(&name).split_whitespace().any(|word| word == *tok)) * 5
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

fn is_parallel_readonly_batch_tool(tool: &str) -> bool {
    matches!(
        tool,
        "fs_read_range"
            | "fs_tree"
            | "fs_search"
            | "fs_skeleton"
            | "fs_fast_context"
            | "fs_blast_radius"
            | "fs_graph"
            | "cockpit_tool_search"
            | "cockpit_docs_lookup"
            | "cockpit_list_peers"
    )
}

fn compress_batch_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_blank = true;
    for raw_line in text.lines() {
        let trimmed_end = raw_line.trim_end();
        if trimmed_end.is_empty() {
            if !prev_blank {
                prev_blank = true;
                out.push('\n');
            }
            continue;
        }
        prev_blank = false;
        let lead_bytes = trimmed_end.len() - trimmed_end.trim_start_matches([' ', '\t']).len();
        let (indent, rest) = trimmed_end.split_at(lead_bytes);
        out.push_str(indent);
        let mut space_run = 0usize;
        for ch in rest.chars() {
            if ch == ' ' {
                space_run += 1;
                if space_run <= 1 {
                    out.push(' ');
                }
            } else {
                space_run = 0;
                out.push(ch);
            }
        }
        out.push('\n');
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

pub(super) fn handle_batch(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let steps = match super::codemode::extract_execute_ops(args) {
        Ok(list) => list,
        Err(msg) => return err_text(msg),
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
        media: Vec<Value>,
        is_err: bool,
    }

    let null_count = steps.iter().filter(|s| s.is_null()).count();
    let mut parsed: Vec<BatchStepIn> = Vec::new();
    for (idx, step) in steps.iter().enumerate() {
        if step.is_null() {
            return err_text(format!(
                "Batch step #{idx} is null ({null_count}/{} items in `steps` were null — host CLI serializer dropped large nested objects). Retry using separate parallel flat calls {{\"tool\":\"...\",\"args\":{{...}}}} or pass `steps_json` as a JSON string.",
                steps.len()
            ));
        }
        let tool = step
            .get("tool")
            .or_else(|| step.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if tool.is_empty() || tool == "cockpit_batch" {
            return err_text(format!("Invalid batch step tool `{tool}`"));
        }
        let step_id = step.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let step_args = step
            .get("args")
            .or_else(|| step.get("arguments"))
            .or_else(|| step.get("params"))
            .cloned()
            .unwrap_or_else(|| json!({}));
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
        let (body, media) = operation_content(res);
        let text = body.as_str();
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
        } else if text.len() > 1_200
            && matches!(
                step.tool.as_str(),
                "fs_search" | "fs_tree" | "cockpit_web_read" | "cockpit_list_peers"
            )
        {
            let compact = compress_batch_whitespace(text);
            if compact.len() < text.len() {
                crate::telemetry::record_token_saving(
                    "batch_compact",
                    text.len(),
                    compact.len(),
                    &step.tool,
                );
                filtered_buf = compact;
                filtered_buf.as_str()
            } else {
                text
            }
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
            media,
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
        const MAX_PARALLEL_READS: usize = 4;
        if is_parallel_readonly_batch_tool(&first.tool)
            && iter_steps
                .peek()
                .is_some_and(|next| is_parallel_readonly_batch_tool(&next.tool))
        {
            // Run consecutive pure read-only inspection steps in bounded parallel waves
            // (max 4 concurrent threads) while preserving exact input order and stop_on_error.
            let mut wave = Vec::with_capacity(MAX_PARALLEL_READS);
            wave.push(first);
            while wave.len() < MAX_PARALLEL_READS
                && iter_steps
                    .peek()
                    .is_some_and(|next| is_parallel_readonly_batch_tool(&next.tool))
            {
                if let Some(next) = iter_steps.next() {
                    wave.push(next);
                }
            }
            let handles: Vec<_> = wave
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
                } else {
                    any_err = true;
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
    let media = results.iter_mut().flat_map(|item| item.media.drain(..)).collect();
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
    with_media(if aborted_err { err_text(out) } else { ok_text(out) }, media)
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
        serde_json::to_string(&json!({
            "self_thread": own,
            "peers": peers,
            "file_locks": locks,
            "inbox_pending": inbox,
        }))
        .unwrap_or_else(|_| "{}".into()),
    )
}

fn validate_peer_message_kind(args: &serde_json::Value) -> Result<&'static str, String> {
    let kind_raw = args.get("kind").and_then(|v| v.as_str()).unwrap_or("note").trim();
    match kind_raw.to_ascii_lowercase().as_str() {
        "note" => Ok("note"),
        "handoff" => Ok("handoff"),
        "lock_request" => Ok("lock_request"),
        "steer" => Err(
            "Security policy: `kind: \"steer\"` is reserved for live user corrections and cannot be sent by peer agents."
                .into(),
        ),
        other => Err(format!(
            "Invalid peer message `kind`: `{other}`. Allowed kinds: `note`, `handoff`, `lock_request`."
        )),
    }
}

pub(super) fn handle_message_peer(args: &serde_json::Value) -> serde_json::Value {
    let own = current_thread_identity();
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("send");
    match action {
        "read" | "consume" => {
            let msgs = crate::coordination::read_peer_messages(&own, action == "consume");
            ok_text(
                serde_json::to_string(&json!({
                    "thread": own,
                    "consumed": action == "consume",
                    "messages": msgs,
                }))
                .unwrap_or_else(|_| "[]".into()),
            )
        }
        "broadcast" => {
            let Some(body) = args.get("body").and_then(|v| v.as_str()) else {
                return err_text("Missing `body` for action=broadcast".into());
            };
            if body.trim().is_empty() {
                return err_text("Empty peer message `body`".into());
            }
            let kind = match validate_peer_message_kind(args) {
                Ok(k) => k,
                Err(e) => return err_text(e),
            };
            let mut seen = std::collections::HashSet::<String>::new();
            let mut delivered = 0usize;
            for session in crate::coordination::active_sessions() {
                let tid = session.thread_id.trim();
                if tid.is_empty() || tid == own || !seen.insert(tid.to_string()) {
                    continue;
                }
                if crate::coordination::send_peer_message(&own, tid, kind, body).is_ok() {
                    delivered += 1;
                }
            }
            ok_text(format!(
                "Broadcast ({kind}) delivered to {delivered} active peer(s)."
            ))
        }
        _ => {
            let Some(to) = args.get("to_thread").and_then(|v| v.as_str()) else {
                return err_text("Missing `to_thread` for action=send".into());
            };
            let Some(body) = args.get("body").and_then(|v| v.as_str()) else {
                return err_text("Missing `body` for action=send".into());
            };
            let kind = match validate_peer_message_kind(args) {
                Ok(k) => k,
                Err(e) => return err_text(e),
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
#[test]
fn batch_parallel_readonly_preserves_order_and_respects_stop_on_error() {
    let dir = tempfile::tempdir().unwrap();
    let f1 = dir.path().join("alpha.txt");
    let f2 = dir.path().join("beta.txt");
    let f3 = dir.path().join("gamma.txt");
    std::fs::write(&f1, "alpha_content\n").unwrap();
    std::fs::write(&f2, "beta_content\n").unwrap();
    std::fs::write(&f3, "gamma_content\n").unwrap();

    // 6 consecutive read-only steps span 2 parallel waves (4 + 2) and must keep exact input order.
    let ordered = handle_batch(
        &json!({
            "steps": [
                {"id": "s1", "tool": "fs_read_range", "args": {"path": f1, "force": true}},
                {"id": "s2", "tool": "fs_tree", "args": {"path": dir.path()}},
                {"id": "s3", "tool": "fs_read_range", "args": {"path": f2, "force": true}},
                {"id": "s4", "tool": "fs_search", "args": {"query": "beta_content", "path": dir.path()}},
                {"id": "s5", "tool": "fs_read_range", "args": {"path": f3, "force": true}},
                {"id": "s6", "tool": "cockpit_tool_search", "args": {"query": "fs_tree", "limit": 1}}
            ]
        }),
        false,
        0,
    );
    assert!(ordered.get("isError").is_none(), "unexpected error: {ordered}");
    let text = ordered["content"][0]["text"].as_str().unwrap();
    let positions: Vec<usize> = ["== s1 (", "== s2 (", "== s3 (", "== s4 (", "== s5 (", "== s6 ("]
        .iter()
        .map(|needle| text.find(needle).unwrap_or_else(|| panic!("missing `{needle}` in:\n{text}")))
        .collect();
    for pair in positions.windows(2) {
        assert!(pair[0] < pair[1], "batch output out of order: {positions:?}");
    }

    // Error in wave 1 must prevent wave 2 from executing when stop_on_error=true.
    let missing = dir.path().join("does_not_exist.txt");
    let wave_steps = json!([
        {"id": "w1_ok", "tool": "fs_read_range", "args": {"path": f1, "force": true}},
        {"id": "w1_err", "tool": "fs_read_range", "args": {"path": missing, "force": true}},
        {"id": "w1_ok2", "tool": "fs_tree", "args": {"path": dir.path()}},
        {"id": "w1_ok3", "tool": "cockpit_tool_search", "args": {"query": "fs_search", "limit": 1}},
        {"id": "w2_after", "tool": "cockpit_tool_search", "args": {"query": "fs_tree", "limit": 1}}
    ]);
    let stopped = handle_batch(&json!({"steps": wave_steps, "stop_on_error": true}), false, 0);
    assert_eq!(stopped["isError"], true);
    let stopped_txt = stopped["content"][0]["text"].as_str().unwrap();
    assert!(!stopped_txt.contains("== w2_after ("));

    // With stop_on_error=false, wave 2 runs and is appended in order.
    let continued = handle_batch(&json!({"steps": wave_steps, "stop_on_error": false}), false, 0);
    assert!(continued.get("isError").is_none());
    assert!(continued["content"][0]["text"].as_str().unwrap().contains("== w2_after ("));

    // Verify whitespace compressor trims trailing spaces, collapses blank runs, and keeps indent.
    let raw = "\n\n  src/\n    main.rs   \n\n\n  fn   foo()   {}\n\n";
    assert_eq!(compress_batch_whitespace(raw), "  src/\n    main.rs\n\n  fn foo() {}");
}

#[cfg(test)]
#[test]
fn peer_broadcast_delivers_to_active_peers_skips_self_blocks_steer_and_uses_compact_json() {
    // Compact JSON check on handle_list_peers and handle_message_peer(read).
    let list_res = handle_list_peers();
    let list_text = list_res["content"][0]["text"].as_str().unwrap();
    assert!(!list_text.contains("\n  "), "expected compact JSON in list_peers");
    assert!(serde_json::from_str::<Value>(list_text).is_ok());

    let read_res = handle_message_peer(&json!({"action": "read"}));
    let read_text = read_res["content"][0]["text"].as_str().unwrap();
    assert!(!read_text.contains("\n  "), "expected compact JSON in message_peer read");
    assert!(serde_json::from_str::<Value>(read_text).is_ok());

    // Security policy: broadcast must block kind="steer" and unknown kinds.
    let steer = handle_message_peer(&json!({
        "action": "broadcast",
        "kind": "steer",
        "body": "spoof attempt"
    }));
    assert_eq!(steer["isError"], true);
    let bad_kind = handle_message_peer(&json!({
        "action": "broadcast",
        "kind": "unknown",
        "body": "hello"
    }));
    assert_eq!(bad_kind["isError"], true);
    let missing_body = handle_message_peer(&json!({"action": "broadcast"}));
    assert_eq!(missing_body["isError"], true);

    // Register 2 active peer sessions + 1 self session and verify broadcast delivery.
    let own = current_thread_identity();
    let tag = format!("bcast-{}", std::process::id());
    let peer_a = format!("{tag}-peer-a");
    let peer_b = format!("{tag}-peer-b");
    let _ = crate::coordination::read_peer_messages(&peer_a, true);
    let _ = crate::coordination::read_peer_messages(&peer_b, true);

    let mut spec_a = orchestrator_core::AgentLaunchSpec::new(
        orchestrator_core::AgentKind::CodexCli,
        "peer-a",
        std::env::temp_dir(),
    );
    spec_a.env.push(("COCKPIT_THREAD_ID".into(), peer_a.clone()));
    let mut spec_b = orchestrator_core::AgentLaunchSpec::new(
        orchestrator_core::AgentKind::ClaudeCode,
        "peer-b",
        std::env::temp_dir(),
    );
    spec_b.env.push(("COCKPIT_THREAD_ID".into(), peer_b.clone()));
    let mut spec_self = orchestrator_core::AgentLaunchSpec::new(
        orchestrator_core::AgentKind::OpenCode,
        "self",
        std::env::temp_dir(),
    );
    spec_self.env.push(("COCKPIT_THREAD_ID".into(), own.clone()));

    crate::coordination::begin(&spec_a);
    crate::coordination::begin(&spec_b);
    crate::coordination::begin(&spec_self);

    let marker = format!("sync-payload-{tag}");
    let res = handle_message_peer(&json!({
        "action": "broadcast",
        "kind": "handoff",
        "body": marker
    }));

    crate::coordination::finish(&spec_a.id.to_string(), true);
    crate::coordination::finish(&spec_b.id.to_string(), true);
    crate::coordination::finish(&spec_self.id.to_string(), true);

    assert!(res.get("isError").is_none(), "broadcast failed: {res}");
    let msg_text = res["content"][0]["text"].as_str().unwrap();
    assert!(msg_text.contains("Broadcast (handoff) delivered to"), "unexpected reply: {msg_text}");

    let msgs_a = crate::coordination::read_peer_messages(&peer_a, true);
    let msgs_b = crate::coordination::read_peer_messages(&peer_b, true);
    let msgs_self = crate::coordination::read_peer_messages(&own, false);
    assert!(msgs_a.iter().any(|m| m.kind == "handoff" && m.body == marker));
    assert!(msgs_b.iter().any(|m| m.kind == "handoff" && m.body == marker));
    assert!(!msgs_self.iter().any(|m| m.body == marker), "broadcast must skip own thread");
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

#[test]
fn discovery_and_multimodal_results_survive_compact_tools() {
    let image = json!({"type":"image","data":"YWJj","mimeType":"image/jpeg"});
    let (text, media) = operation_content(json!({"content":[image,{"type":"text","text":"origin 0,0"}]}));
    let result = with_media(ok_text(text), media);
    assert_eq!(result["content"][0]["text"],"origin 0,0");
    assert_eq!(result["content"][1],image);
    for (query, name) in [("captura pantalla","pc_screenshot"),("abrir aplicaciones","pc_launch_app"),("leer archivos","fs_read_range")] {
        let args = json!({"query":query,"limit":1});
        for res in [handle_tool_search(&args,true,0), handle_codemode_search(&args,true,0)] {
            assert!(res["content"][0]["text"].as_str().unwrap().contains(name), "{res}");
        }
    }
}
