use super::*;

#[test]
fn codemode_tools_list_exposes_exactly_two_tools_and_cuts_schema_over_90_percent() {
    let full_tools = tool_definitions_for_depth_full(true, 0);
    let full_json = serde_json::to_string(&full_tools).unwrap();
    let full_bytes = full_json.len();
    let full_tokens_est = full_bytes.div_ceil(4);

    for alias in ["codemode", "2tool", "cloudflare"] {
        with_mcp_profile_for_test(alias, || {
            let list_resp = handle_request(json!(1), "tools/list", &json!({}), true);
            let tools = list_resp["result"]["tools"].as_array().unwrap();
            assert_eq!(tools.len(), 2, "alias `{alias}` must expose exactly 2 tools");
            let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
            assert_eq!(names, vec!["cockpit_search", "cockpit_execute"]);

            let cm_json = serde_json::to_string(tools).unwrap();
            let cm_bytes = cm_json.len();
            let cm_tokens_est = cm_bytes.div_ceil(4);
            let reduction_pct = (1.0 - (cm_bytes as f64 / full_bytes as f64)) * 100.0;

            if alias == "codemode" {
                eprintln!(
                    "[CODEMODE METRICS] full={} tools ({} bytes / ~{} tokens) -> codemode=2 tools ({} bytes / ~{} tokens) | reduction={:.2}%",
                    full_tools.len(),
                    full_bytes,
                    full_tokens_est,
                    cm_bytes,
                    cm_tokens_est,
                    reduction_pct
                );
            }

            assert!(
                cm_tokens_est <= 350,
                "codemode tools/list exceeded 350 token cap: ~{cm_tokens_est} tokens ({cm_bytes} bytes)"
            );
            assert!(
                reduction_pct >= 90.0,
                "expected >=90% schema reduction, got {reduction_pct:.2}% ({full_bytes} -> {cm_bytes})"
            );

            // initialize instructions should advertise Code Mode flow.
            let init = handle_request(json!(2), "initialize", &json!({}), true);
            let instr = init["result"]["instructions"].as_str().unwrap();
            assert!(instr.contains("cockpit_search") && instr.contains("cockpit_execute"));
        });
    }
}

#[test]
fn codemode_search_returns_compact_tsv_and_full_schema_only_on_detail() {
    let tsv_res = call_tool(
        "cockpit_search",
        &json!({ "query": "read range", "category": "fs", "limit": 5 }),
        false,
    );
    assert!(tsv_res["isError"].is_null());
    let tsv = tsv_res["content"][0]["text"].as_str().unwrap();
    assert!(tsv.starts_with("cat\tname\targs\tdesc\n"));
    assert!(tsv.contains("fs\tfs_read_range\t["));
    assert!(!tsv.contains("\"inputSchema\""), "TSV search must not dump JSON Schema");

    // Full schema returned ONLY when detail:true is passed.
    let detail_res = call_tool(
        "cockpit_search",
        &json!({ "query": "fs_read_range", "detail": true }),
        false,
    );
    assert!(detail_res["isError"].is_null());
    let detail_json: Value =
        serde_json::from_str(detail_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(detail_json["name"], "fs_read_range");
    assert!(detail_json["inputSchema"]["properties"].is_object());

    // Unmatched detail search returns an informative non-error result (not a tool failure).
    let miss_res = call_tool(
        "cockpit_search",
        &json!({ "query": "helium", "detail": true }),
        false,
    );
    assert!(miss_res["isError"].is_null());
    let miss_txt = miss_res["content"][0]["text"].as_str().unwrap();
    assert!(miss_txt.contains("No tool matched query `helium`"));

    // Through full JSON-RPC `tools/call`, `cockpit_search(detail:true)` must keep readable JSON text
    // (never collapsed into an opaque `[structuredContent: ...]` stub).
    let rpc = handle_request_with_depth(
        json!(99),
        "tools/call",
        &json!({
            "name": "cockpit_search",
            "arguments": { "query": "cockpit_chats", "detail": true }
        }),
        false,
        0,
    );
    let rpc_txt = rpc["result"]["content"][0]["text"].as_str().unwrap();
    assert!(!rpc_txt.starts_with("[structuredContent:"), "got opaque stub: {rpc_txt}");
    let parsed_rpc: Value = serde_json::from_str(rpc_txt).expect("detail schema must be readable JSON");
    assert_eq!(parsed_rpc["name"], "cockpit_chats");
    assert!(parsed_rpc["inputSchema"]["properties"]["action"].is_object());

    // `cockpit_execute(tool:"cockpit_tool_search")` must NOT truncate `inputSchema` to TSV cells.
    let exec_schema = call_tool(
        "cockpit_execute",
        &json!({ "tool": "cockpit_tool_search", "args": { "query": "cockpit_relay" } }),
        false,
    );
    let exec_txt = exec_schema["content"][0]["text"].as_str().unwrap();
    assert!(exec_txt.contains("\"inputSchema\""), "inputSchema missing: {exec_txt}");
    assert!(exec_txt.contains("\"extract_fenced_tag\""), "relay schema truncated: {exec_txt}");
}

#[test]
fn codemode_execute_chains_ops_with_refs_handles_errors_and_blocks_recursion() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("chain_demo.txt");
    std::fs::write(&file, "alpha\nbeta\ngamma\n").unwrap();
    let file_str = file.to_string_lossy().to_string();

    // Chain 3 real ops in 1 round-trip using `$0.theme_preset` (JSON field ref) and `$prev`.
    let chained = call_tool(
        "cockpit_execute",
        &json!({
            "format": "tsv",
            "ops": [
                { "id": "cfg", "tool": "cockpit_settings", "args": { "action": "get" } },
                { "id": "patch", "tool": "fs_patch", "args": { "path": file_str, "target": "beta", "replacement": "theme=$0.result.theme_preset" } },
                { "id": "read", "tool": "fs_read_range", "args": { "path": file_str, "start_line": 1, "end_line": 3, "force": true } }
            ]
        }),
        false,
    );
    assert!(chained["isError"].is_null(), "chained execute failed: {chained}");
    let out = chained["content"][0]["text"].as_str().unwrap();
    assert!(out.starts_with("idx\tid\ttool\tstatus\tchars\tpreview\n"));
    assert!(out.contains("0\tcfg\tcockpit_settings\tok\t"));
    assert!(out.contains("1\tpatch\tfs_patch\tok\t"));
    assert!(out.contains("2\tread\tfs_read_range\tok\t"));
    assert!(out.contains("theme="), "expected $0.result.theme_preset interpolation in:\n{out}");
    assert!(!out.contains("theme=$0.result.theme_preset"), "ref was not interpolated!");

    // Recursion MUST be rejected before any op runs.
    let marker = dir.path().join("should_not_exist.txt");
    let rec_exec = call_tool(
        "cockpit_execute",
        &json!({
            "ops": [
                { "tool": "fs_patch", "args": { "path": marker, "target": "", "replacement": "bad" } },
                { "tool": "cockpit_execute", "args": { "ops": [] } }
            ]
        }),
        false,
    );
    assert_eq!(rec_exec["isError"], true);
    assert!(rec_exec["content"][0]["text"].as_str().unwrap().contains("Recursion blocked"));
    assert!(!marker.exists(), "no ops should run when recursion is detected");

    let rec_batch = call_tool(
        "cockpit_execute",
        &json!({ "ops": [{ "tool": "cockpit_batch", "args": { "steps": [] } }] }),
        false,
    );
    assert_eq!(rec_batch["isError"], true);

    let rec_bg_hint = call_tool(
        "cockpit_execute",
        &json!({ "ops": [{ "tool": "cockpit_execute", "args": { "action": "get", "id": "bg-6734c21e" } }] }),
        false,
    );
    assert_eq!(rec_bg_hint["isError"], true);
    let rec_bg_txt = rec_bg_hint["content"][0]["text"].as_str().unwrap();
    assert!(rec_bg_txt.contains("Recursion blocked"));
    assert!(rec_bg_txt.contains("cockpit_tasks"));

    let rec_status_hint = call_tool(
        "cockpit_execute",
        &json!({ "tool": "cockpit_execute", "args": { "action": "status", "detail": true } }),
        false,
    );
    assert_eq!(rec_status_hint["isError"], true);
    let rec_status_txt = rec_status_hint["content"][0]["text"].as_str().unwrap();
    assert!(rec_status_txt.contains("Recursion blocked"));
    assert!(rec_status_txt.contains("cockpit_app_status"));

    // Error handling: default stops on first error; continue_on_error:true runs remaining ops.
    let missing = dir.path().join("nope.txt");
    let stop_res = call_tool(
        "cockpit_execute",
        &json!({
            "ops": [
                { "id": "bad", "tool": "fs_read_range", "args": { "path": missing, "force": true } },
                { "id": "after", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
            ]
        }),
        false,
    );
    assert_eq!(stop_res["isError"], true);
    assert!(!stop_res["content"][0]["text"].as_str().unwrap().contains("\tafter\t"));

    let cont_res = call_tool(
        "cockpit_execute",
        &json!({
            "format": "md",
            "continue_on_error": true,
            "ops": [
                { "id": "bad", "tool": "fs_read_range", "args": { "path": missing, "force": true } },
                { "id": "after", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
            ]
        }),
        false,
    );
    assert!(cont_res["isError"].is_null());
    let md = cont_res["content"][0]["text"].as_str().unwrap();
    assert!(md.contains("| 0 | bad | fs_read_range | err |"));
    assert!(md.contains("| 1 | after | cockpit_search | ok |"));

    // SafeReadOnly permission boundary is enforced inside cockpit_execute.
    with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
        let blocked = call_tool(
            "cockpit_execute",
            &json!({
                "ops": [{ "tool": "fs_patch", "args": { "path": file_str, "target": "alpha", "replacement": "x" } }]
            }),
            false,
        );
        assert_eq!(blocked["isError"], true);
    });
}

#[test]
fn agent_response_compression_shrinks_html_and_json_to_compact_tsv_md() {
    let html = "<!DOCTYPE html><html><head><style>.a{color:red}</style><script>console.log(1)</script></head><body><div class=\"wrap\"><h1>Title</h1><p>Hello   world</p><ul><li>Item 1</li><li>Item 2</li></ul></div></body></html>";
    let compact_html = compress_agent_response(html, "md", 2_000, None, 0);
    assert!(compact_html.contains("## Title"));
    assert!(compact_html.contains("Hello world"));
    assert!(!compact_html.contains("<script>") && !compact_html.contains("console.log"));
    assert!(compact_html.len() * 2 < html.len(), "expected >50% HTML compression");

    let json_rows = json!([
        {"id": 1, "name": "alpha", "status": "ok"},
        {"id": 2, "name": "beta", "status": "ok"}
    ])
    .to_string();
    let tsv = compress_agent_response(&json_rows, "tsv", 2_000, None, 0);
    assert!(tsv.contains("id\tname\tstatus"));
    assert!(tsv.contains("1\talpha\tok"));
    assert!(tsv.len() < json_rows.len());
}

#[test]
fn codemode_execute_handles_null_ops_and_resilient_input_forms() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("untouched.txt");

    // All-null ops (AGY call_mcp_tool truncation glitch) reports exact null count & recovery hint.
    let all_null = call_tool(
        "cockpit_execute",
        &json!({ "continue_on_error": true, "ops": [null, null, null, null] }),
        false,
    );
    assert_eq!(all_null["isError"], true);
    let msg = all_null["content"][0]["text"].as_str().unwrap();
    assert!(msg.contains("Op #0 is null (4/4 items"), "unexpected msg: {msg}");
    assert!(msg.contains("JSON string"), "missing recovery hint: {msg}");

    // Mixed [valid, null] must fail atomically before running op #0 (never silently drop work).
    let mixed_null = call_tool(
        "cockpit_execute",
        &json!({
            "ops": [
                { "tool": "fs_patch", "args": { "path": marker, "target": "", "replacement": "bad" } },
                null
            ]
        }),
        false,
    );
    assert_eq!(mixed_null["isError"], true);
    assert!(mixed_null["content"][0]["text"].as_str().unwrap().contains("Op #1 is null (1/2 items"));
    assert!(!marker.exists(), "op #0 must not execute when a sibling op is null");

    // JSON-stringified `ops` and `ops_json` survive nested-array stripping by host CLIs.
    let ops_str = serde_json::to_string(&json!([
        { "id": "s1", "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }
    ]))
    .unwrap();
    let str_res = call_tool("cockpit_execute", &json!({ "ops": ops_str }), false);
    assert!(str_res["isError"].is_null(), "stringified ops failed: {str_res}");
    assert!(str_res["content"][0]["text"].as_str().unwrap().contains("0\ts1\tcockpit_search\tok\t"));

    let ops_json_res = call_tool("cockpit_execute", &json!({ "ops_json": ops_str }), false);
    assert!(ops_json_res["isError"].is_null(), "ops_json failed: {ops_json_res}");
    assert!(ops_json_res["content"][0]["text"].as_str().unwrap().contains("0\ts1\tcockpit_search\tok\t"));

    // Single op object in `ops` + flat top-level `{tool, args}` + `name`/`arguments` aliases.
    let obj_res = call_tool(
        "cockpit_execute",
        &json!({ "ops": { "name": "cockpit_search", "arguments": "{\"query\":\"fs_tree\",\"limit\":1}" } }),
        false,
    );
    assert!(obj_res["isError"].is_null(), "single-object ops failed: {obj_res}");

    let flat_res = call_tool(
        "cockpit_execute",
        &json!({ "tool": "cockpit_search", "args": { "query": "fs_tree", "limit": 1 } }),
        false,
    );
    assert!(flat_res["isError"].is_null(), "flat top-level execute failed: {flat_res}");

    // Empty `ops: []` paired with flat top-level `tool` falls back to flat single-op execution.
    let empty_ops_with_tool = call_tool(
        "cockpit_execute",
        &json!({ "ops": [], "tool": "cockpit_search", "args": "" }),
        false,
    );
    assert!(
        empty_ops_with_tool["isError"].is_null(),
        "empty ops + top-level tool failed: {empty_ops_with_tool}"
    );

    // Wrapped JSON string inside `args` containing `{tool, args}` unwraps cleanly.
    let wrapped_args = call_tool(
        "cockpit_execute",
        &json!({ "args": "{\"tool\":\"cockpit_search\",\"args\":{\"query\":\"fs_tree\",\"limit\":1}}" }),
        false,
    );
    assert!(wrapped_args["isError"].is_null(), "wrapped args failed: {wrapped_args}");

    // Schema advertises flat {tool, args} and ops_json without requiring `ops`.
    let cm_defs = codemode_tool_definitions();
    let exec_schema = &cm_defs[1]["inputSchema"];
    assert!(exec_schema["properties"]["tool"].is_object());
    assert!(exec_schema["properties"]["args"].is_object());
    assert!(exec_schema["properties"]["ops_json"].is_object());
    assert!(exec_schema.get("required").is_none());
}

#[test]
fn codemode_execute_infers_readonly_flat_ops_and_preserves_unwrapped_args() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("sample.rs");
    std::fs::write(&sample, "fn alpha() {}\nfn auto_heal_check() {}\n").unwrap();
    let dir_str = dir.path().to_string_lossy().to_string();
    let sample_str = sample.to_string_lossy().to_string();

    // Exact reported bug: `{path, pattern}` sent directly without `tool` -> auto-infers `fs_search`
    // for both directory paths and single-file paths.
    let inferred_search = call_tool(
        "cockpit_execute",
        &json!({ "path": dir_str, "pattern": "auto_heal_check|missing_token" }),
        false,
    );
    assert!(
        inferred_search["isError"].is_null(),
        "inferred fs_search failed: {inferred_search}"
    );
    let search_txt = inferred_search["content"][0]["text"].as_str().unwrap();
    assert!(search_txt.contains("fs_search"), "expected fs_search: {search_txt}");
    assert!(search_txt.contains("auto_heal_check"), "missing hit: {search_txt}");

    let inferred_file_search = call_tool(
        "cockpit_execute",
        &json!({ "path": sample_str, "pattern": "auto_heal_check" }),
        false,
    );
    assert!(
        inferred_file_search["isError"].is_null(),
        "inferred single-file fs_search failed: {inferred_file_search}"
    );
    assert!(
        inferred_file_search["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("auto_heal_check")
    );

    // `{path, start_line, end_line}` without `tool` -> auto-infers `fs_read_range`.
    let inferred_read = call_tool(
        "cockpit_execute",
        &json!({ "path": sample_str, "start_line": 1, "end_line": 2 }),
        false,
    );
    assert!(
        inferred_read["isError"].is_null(),
        "inferred fs_read_range failed: {inferred_read}"
    );
    let read_txt = inferred_read["content"][0]["text"].as_str().unwrap();
    assert!(read_txt.contains("fs_read_range") && read_txt.contains("fn alpha()"));

    // `{tool: "fs_search", path, pattern}` without nested `args` wrapper -> preserves args.
    let unwrapped_with_tool = call_tool(
        "cockpit_execute",
        &json!({ "tool": "fs_search", "path": dir_str, "pattern": "fn alpha" }),
        false,
    );
    assert!(
        unwrapped_with_tool["isError"].is_null(),
        "unwrapped flat tool call failed: {unwrapped_with_tool}"
    );
    assert!(
        unwrapped_with_tool["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("fn alpha")
    );

    // Inside `ops`, `{tool: "fs_search", path, pattern}` without `args` also preserves args.
    let unwrapped_in_ops = call_tool(
        "cockpit_execute",
        &json!({ "ops": [{ "tool": "fs_search", "path": dir_str, "pattern": "fn alpha" }] }),
        false,
    );
    assert!(
        unwrapped_in_ops["isError"].is_null(),
        "unwrapped op inside ops failed: {unwrapped_in_ops}"
    );
    assert!(
        unwrapped_in_ops["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("fn alpha")
    );

    // Safety: mutating-looking payload without `tool` MUST NOT auto-execute; returns error with keys.
    let blocked_patch = call_tool(
        "cockpit_execute",
        &json!({ "path": sample_str, "target": "alpha", "replacement": "beta" }),
        false,
    );
    assert_eq!(blocked_patch["isError"], true);
    let err_msg = blocked_patch["content"][0]["text"].as_str().unwrap();
    assert!(err_msg.contains("Missing `tool` or `ops`"));
    assert!(err_msg.contains("Received keys: [path, replacement, target]"));
    assert!(std::fs::read_to_string(&sample).unwrap().contains("fn alpha()"));
}

#[test]
fn codemode_execute_preserves_rust_code_json_arrays_multi_op_bodies_and_compact_single_header() {
    let dir = tempfile::tempdir().unwrap();
    let rust_file = dir.path().join("sample_mod.rs");
    let mut src = String::from("use std::collections::HashMap;\nuse tokio::sync::Mutex;\n");
    for i in 0..45 {
        src.push_str(&format!(
            "pub fn helper_{i}(x: usize) -> usize {{ std::hint::black_box(core::cmp::max(x, {i})) }}\n"
        ));
    }
    assert!(src.len() > 2_600);
    std::fs::write(&rust_file, &src).unwrap();
    let file_a = dir.path().join("a.txt");
    let file_b = dir.path().join("b.txt");
    std::fs::write(&file_a, "ALPHA_UNIQUE_BODY_111\n").unwrap();
    std::fs::write(&file_b, "BETA_UNIQUE_BODY_222\n").unwrap();

    // 1) Single flat `fs_read_range` must NOT run `cli_filter` (never strips `std::`/`core::`/`tokio::`)
    //    and must use the compact single-op header instead of repeating the 6-column TSV table.
    let read_res = call_tool(
        "cockpit_execute",
        &json!({
            "tool": "fs_read_range",
            "args": { "path": rust_file.to_string_lossy(), "start_line": 1, "end_line": 50, "force": true }
        }),
        false,
    );
    assert!(read_res["isError"].is_null(), "read failed: {read_res}");
    let read_txt = read_res["content"][0]["text"].as_str().unwrap();
    assert!(read_txt.starts_with("# fs_read_range (ok"), "expected compact header: {read_txt}");
    assert!(!read_txt.contains("idx\tid\ttool\tstatus"), "single flat op should omit TSV header");
    assert!(read_txt.contains("std::collections::HashMap"), "std:: line stripped!");
    assert!(read_txt.contains("tokio::sync::Mutex"), "tokio:: line stripped!");
    assert!(read_txt.contains("helper_40"), "default 8000 cap should cover 45-line file!");
    assert!(!read_txt.contains("frames internos omitidos"), "stacktrace folder corrupted Rust code!");

    // 2) `json_to_compact` must NOT wipe arrays > 6 items into `[N items]`.
    let obj = json!({
        "items": ["i1", "i2", "i3", "i4", "i5", "i6", "i7", "i8", "i9"],
        "ok": true
    })
    .to_string();
    let compact = compress_agent_response(&obj, "tsv", 4_000, None, 0);
    assert!(compact.contains("i1") && compact.contains("i9"), "array items wiped: {compact}");
    assert!(!compact.contains("[9 items]"), "array collapsed destructively: {compact}");

    // 3) Multi-op batch must preserve bodies of non-final ops (not drop ops[0..n-1]).
    let batch_res = call_tool(
        "cockpit_execute",
        &json!({
            "ops": [
                { "tool": "fs_read_range", "args": { "path": file_a.to_string_lossy(), "start_line": 1, "end_line": 5, "force": true } },
                { "tool": "fs_read_range", "args": { "path": file_b.to_string_lossy(), "start_line": 1, "end_line": 5, "force": true } }
            ]
        }),
        false,
    );
    assert!(batch_res["isError"].is_null(), "batch failed: {batch_res}");
    let batch_txt = batch_res["content"][0]["text"].as_str().unwrap();
    assert!(batch_txt.contains("ALPHA_UNIQUE_BODY_111"), "op #0 body was dropped: {batch_txt}");
    assert!(batch_txt.contains("BETA_UNIQUE_BODY_222"), "op #1 body was dropped: {batch_txt}");
}
